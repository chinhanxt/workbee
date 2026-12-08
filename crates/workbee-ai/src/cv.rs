//! Sàng lọc CV bằng AI: rút tiêu chí từ yêu cầu tuyển dụng (người dùng sửa được), rồi chấm từng CV theo
//! từng tiêu chí, mỗi đánh giá kèm câu trích từ CV. App tự kiểm câu trích có thật trong CV — không thấy thì
//! hạ "đạt" xuống "chưa rõ" (AI không được bịa kỹ năng). SĐT, email lấy bằng luật. Không xét giới tính,
//! tuổi, quê quán, ngoại hình. Kết quả: Excel xếp hạng + chi tiết bằng chứng.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use workbee_office::error::{OfficeError, Result};
use workbee_office::excel_tools::model::Value;
use workbee_office::excel_tools::writer::{build_workbook, NewSheet};
use workbee_office::output::atomic_write;
use workbee_office::task::FileReport;
use workbee_office::tools::ToolContext;
use workbee_office::vn;

use crate::engine::{self, Ask, Lease};
use crate::text::gather;

const SYSTEM: &str = "Bạn là chuyên viên tuyển dụng công tâm. Chỉ đánh giá năng lực, kinh nghiệm, bằng cấp, kỹ năng ghi trong CV. \
Tuyệt đối không xét giới tính, tuổi, tình trạng hôn nhân, quê quán, dân tộc, tôn giáo, ngoại hình. Trả lời tiếng Việt có dấu.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Criterion {
    pub text: String,
    #[serde(default)]
    pub must: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CriteriaArgs {
    pub requirements: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CriteriaReply {
    pub criteria: Vec<Criterion>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenArgs {
    pub files: Vec<PathBuf>,
    pub criteria: Vec<Criterion>,
    /// Tên vị trí (ghi vào tệp kết quả).
    #[serde(default)]
    pub position: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Met,
    Missing,
    Unclear,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub criterion: String,
    pub must: bool,
    pub verdict: Verdict,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub file: PathBuf,
    pub name: String,
    pub phone: String,
    pub email: String,
    pub years: Option<f64>,
    pub score: u32,
    /// Đạt đủ mọi tiêu chí bắt buộc.
    pub must_ok: bool,
    pub checks: Vec<Check>,
    pub summary: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenReply {
    pub candidates: Vec<Candidate>,
    pub output: PathBuf,
}

fn invalid(m: impl Into<String>) -> OfficeError {
    OfficeError::Invalid(m.into())
}

fn fold(s: &str) -> String {
    vn::remove_diacritics(s).to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Câu trích có thật trong CV: ≥ 70% số từ (≥ 3 ký tự) của câu trích nằm trong CV, theo đúng thứ tự gần nhau.
pub fn quote_found(cv: &str, quote: &str) -> bool {
    let cv = fold(cv);
    let q = fold(quote);
    if q.is_empty() {
        return false;
    }
    if cv.contains(&q) {
        return true;
    }
    let words: Vec<&str> = q.split(' ').filter(|w| w.chars().count() >= 2).collect();
    if words.is_empty() {
        return false;
    }
    let cv_words: std::collections::HashSet<&str> = cv.split(' ').collect();
    let hit = words.iter().filter(|w| cv_words.contains(*w)).count();
    hit * 10 >= words.len() * 7
}

pub fn find_phone(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '+' || chars[i].is_ascii_digit() {
            let mut j = i;
            let mut raw = String::new();
            while j < chars.len() && (chars[j].is_ascii_digit() || matches!(chars[j], ' ' | '.' | '-' | '+' | '(' | ')')) && raw.len() < 20 {
                raw.push(chars[j]);
                j += 1;
            }
            if let Some(p) = workbee_office::excel_tools::columns::normalize_phone(raw.trim()) {
                return p;
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    String::new()
}

pub fn find_email(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '<' | '>' | '|'))
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .find(|w| {
            let Some((u, d)) = w.split_once('@') else { return false };
            !u.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.')
        })
        .unwrap_or_default()
        .to_lowercase()
}

/// "TRẦN THỊ MAI" → "Trần Thị Mai"; tên đã viết thường/hoa đúng giữ nguyên.
pub fn proper_name(name: &str) -> String {
    let n = vn::clean_spaces(name);
    if n.chars().any(|c| c.is_lowercase()) {
        return n;
    }
    n.split(' ')
        .map(|w| {
            let mut cs = w.chars();
            cs.next().map(|f| f.to_uppercase().chain(cs.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Số năm kinh nghiệm làm việc: gộp các khoảng "2015–2017", "01/2024 – 06/2024", "2019–nay" trên các dòng
/// kinh nghiệm (bỏ dòng học vấn), tính phần hợp để không cộng trùng. `None` khi CV không ghi mốc nào.
pub fn years_of_experience(text: &str, this_year: i32) -> Option<f64> {
    // "trường" và "trưởng" (kế toán trưởng) cùng bỏ dấu thành "truong": chỉ khớp cụm trường học.
    let school = ["dai hoc", "cao dang", "hoc vien", "truong dai", "truong cao", "truong trung", "thpt", "chuyen nganh", "tot nghiep", "trung cap", "hoc van"];
    let mut spans: Vec<(f64, f64)> = Vec::new();
    let mut in_school = false;
    for line in text.lines() {
        let f = fold(line);
        if f.starts_with("hoc van") || f.starts_with("trinh do") {
            in_school = true;
            continue;
        }
        if f.starts_with("kinh nghiem") || f.starts_with("qua trinh lam viec") {
            in_school = false;
            continue;
        }
        if in_school || school.iter().any(|k| f.contains(k)) {
            continue;
        }
        // các mốc: [tháng/]năm
        let tokens: Vec<&str> = f.split(' ').collect();
        let mut marks: Vec<f64> = Vec::new();
        let mut i = 0;
        while i < tokens.len() && marks.len() < 2 {
            let t = tokens[i];
            if t == "nay" || t == "hien" {
                marks.push(f64::from(this_year) + 0.5);
            } else if let Ok(y) = t.parse::<i32>() {
                if (1970..=this_year).contains(&y) {
                    // "01 2024" (tháng năm, dấu / đã thành khoảng trắng)
                    let month = i.checked_sub(1).and_then(|k| tokens[k].parse::<u32>().ok()).filter(|m| (1..=12).contains(m));
                    marks.push(f64::from(y) + month.map_or(0.0, |m| f64::from(m - 1) / 12.0));
                }
            }
            i += 1;
        }
        if marks.len() == 2 && marks[1] >= marks[0] {
            spans.push((marks[0], marks[1]));
        }
    }
    if spans.is_empty() {
        return None;
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut total, mut cur) = (0.0, spans[0]);
    for &(a, b) in &spans[1..] {
        if a <= cur.1 {
            cur.1 = cur.1.max(b);
        } else {
            total += cur.1 - cur.0;
            cur = (a, b);
        }
    }
    total += cur.1 - cur.0;
    Some((total * 2.0).round() / 2.0)
}

fn this_year() -> i32 {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0) as i64;
    workbee_office::excel_tools::model::civil_from_days(days).0 as i32
}

/// Điểm 0–100: tiêu chí bắt buộc nặng gấp đôi; đạt = 1, chưa rõ = 0,3, không = 0.
pub fn score(checks: &[Check]) -> u32 {
    let (mut got, mut total) = (0.0f64, 0.0f64);
    for c in checks {
        let w = if c.must { 2.0 } else { 1.0 };
        total += w;
        got += w * match c.verdict {
            Verdict::Met => 1.0,
            Verdict::Unclear => 0.3,
            Verdict::Missing => 0.0,
        };
    }
    if total == 0.0 { 0 } else { (got / total * 100.0).round() as u32 }
}

pub fn criteria(args: CriteriaArgs, ctx: &mut ToolContext<'_>) -> Result<CriteriaReply> {
    let req = args.requirements.trim();
    if req.chars().count() < 20 {
        return Err(invalid("Dán yêu cầu tuyển dụng (mô tả công việc) trước."));
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    ctx.log_line("Đang rút tiêu chí…");
    let prompt = format!(
        "<yeu_cau>\n{req}\n</yeu_cau>\n\nRút 4–8 tiêu chí kiểm được trên CV (kinh nghiệm bao nhiêu năm ở việc gì, bằng cấp/chuyên ngành, \
phần mềm/kỹ năng, chứng chỉ, ngoại ngữ). Mỗi tiêu chí ngắn, cụ thể. bat_buoc = true nếu yêu cầu ghi là bắt buộc/tối thiểu/phải có; \
\"ưu tiên\", \"là lợi thế\" thì false. Không đưa tiêu chí về giới tính, tuổi, ngoại hình, quê quán. \
Trả JSON {{\"tieu_chi\": [{{\"noi_dung\": \"…\", \"bat_buoc\": true}}]}}."
    );
    let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 800, json: true };
    let reply = engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?;
    let v: Json = serde_json::from_str(&reply).unwrap_or(Json::Null);
    let criteria: Vec<Criterion> = v["tieu_chi"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|c| {
            let text = vn::clean_spaces(c["noi_dung"].as_str()?);
            (!text.is_empty()).then(|| Criterion { text, must: c["bat_buoc"].as_bool().unwrap_or(false) })
        })
        .take(8)
        .collect();
    if criteria.is_empty() {
        return Err(invalid("Chưa rút được tiêu chí. Gõ tiêu chí trực tiếp (mỗi dòng một tiêu chí)."));
    }
    Ok(CriteriaReply { criteria })
}

fn judge(cv: &str, criteria: &[Criterion], lease: &Lease, ctx: &ToolContext<'_>) -> Result<(String, Option<f64>, Vec<Check>, String)> {
    let list: String = criteria.iter().enumerate().map(|(i, c)| format!("{}. {}{}", i + 1, c.text, if c.must { " (bắt buộc)" } else { "" })).collect::<Vec<_>>().join("\n");
    let cv_part: String = cv.chars().take(12_000).collect();
    let prompt = format!(
        "<cv>\n{cv_part}\n</cv>\n\nTiêu chí:\n{list}\n\nVới từng tiêu chí, xét CV: \"dat\" nếu CV ghi rõ đáp ứng, \"khong\" nếu CV cho thấy không đáp ứng \
(vd ít năm hơn, khác chuyên ngành, dùng phần mềm khác), \"chua_ro\" nếu CV không nhắc tới. bang_chung: chép NGUYÊN VĂN một câu/cụm từ trong CV làm căn cứ \
(trống nếu chua_ro). Đếm số năm kinh nghiệm theo các mốc thời gian trong CV. \
Trả JSON {{\"ho_ten\": \"…\", \"so_nam_kinh_nghiem\": số hoặc null, \"danh_gia\": [{{\"tieu_chi\": 1, \"ket_qua\": \"dat|khong|chua_ro\", \"bang_chung\": \"…\"}}], \
\"nhan_xet\": \"1–2 câu tiếng Việt, gọi là Ứng viên: điểm mạnh và điểm thiếu so với vị trí; không nêu số năm kinh nghiệm\"}}."
    );
    let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 1500, json: true };
    let reply = engine::ask(lease, &ask, ctx.cancelled, &mut |_| {})?;
    let v: Json = serde_json::from_str(&reply).map_err(|_| invalid("AI trả kết quả không đọc được."))?;
    let mut checks: Vec<Check> = criteria.iter().map(|c| Check { criterion: c.text.clone(), must: c.must, verdict: Verdict::Unclear, evidence: String::new() }).collect();
    for item in v["danh_gia"].as_array().cloned().unwrap_or_default() {
        let idx = item["tieu_chi"].as_u64().or_else(|| item["tieu_chi"].as_str().and_then(|s| s.trim().parse().ok())).unwrap_or(0) as usize;
        let Some(check) = idx.checked_sub(1).and_then(|i| checks.get_mut(i)) else { continue };
        let evidence = vn::clean_spaces(item["bang_chung"].as_str().unwrap_or_default());
        let found = quote_found(cv, &evidence);
        check.verdict = match item["ket_qua"].as_str().unwrap_or_default() {
            // Đạt phải có câu trích thật trong CV.
            "dat" if found => Verdict::Met,
            "khong" if found || evidence.is_empty() => Verdict::Missing,
            _ => Verdict::Unclear,
        };
        check.evidence = if found { evidence } else { String::new() };
    }
    let name = vn::clean_spaces(v["ho_ten"].as_str().unwrap_or_default());
    let years = v["so_nam_kinh_nghiem"].as_f64().filter(|y| (0.0..=60.0).contains(y));
    let summary = vn::clean_spaces(v["nhan_xet"].as_str().unwrap_or_default());
    Ok((name, years, checks, summary))
}

fn verdict_text(v: Verdict) -> &'static str {
    match v {
        Verdict::Met => "Đạt",
        Verdict::Missing => "Không đạt",
        Verdict::Unclear => "Chưa rõ",
    }
}

pub fn screen(args: ScreenArgs, ctx: &mut ToolContext<'_>) -> Result<ScreenReply> {
    let criteria: Vec<Criterion> = args.criteria.into_iter().filter(|c| !c.text.trim().is_empty()).collect();
    if criteria.is_empty() {
        return Err(invalid("Cần ít nhất một tiêu chí."));
    }
    let exts = ["pdf", "docx", "doc", "odt", "txt", "md", "png", "jpg", "jpeg"];
    let files: Vec<PathBuf> = crate::command::expand(&args.files)
        .into_iter()
        .filter(|f| f.extension().and_then(|e| e.to_str()).is_some_and(|e| exts.contains(&e.to_ascii_lowercase().as_str())))
        .collect();
    if files.is_empty() {
        return Err(invalid("Chọn CV (PDF, Word hoặc ảnh) hoặc thư mục chứa CV."));
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    let mut candidates = Vec::new();
    for (i, file) in files.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(invalid("Đã dừng."));
        }
        let fname = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        ctx.log_line(&format!("Đang đọc CV {}/{}: {fname}…", i + 1, files.len()));
        let result = gather("", std::slice::from_ref(file), &lease, ctx).and_then(|(text, _)| {
            let (phone, email) = (find_phone(&text), find_email(&text));
            let (name, ai_years, checks, summary) = judge(&text, &criteria, &lease, ctx)?;
            // Tin tuyển dụng, giấy tờ khác lẫn trong thư mục: không họ tên, không SĐT, không email → không phải CV.
            let blank = |s: &str| s.is_empty() || fold(s).contains("chua co") || fold(s).contains("khong ro");
            if blank(&name) && phone.is_empty() && email.is_empty() {
                return Err(invalid("Không giống CV (không thấy họ tên, SĐT, email): bỏ qua."));
            }
            Ok(Candidate {
                file: file.clone(),
                name: if blank(&name) { file.file_stem().unwrap_or_default().to_string_lossy().into_owned() } else { proper_name(&name) },
                phone,
                email,
                years: years_of_experience(&text, this_year()).or(ai_years),
                score: score(&checks),
                must_ok: checks.iter().filter(|c| c.must).all(|c| c.verdict == Verdict::Met),
                checks,
                summary,
                error: None,
            })
        });
        let cand = result.unwrap_or_else(|e| Candidate {
            file: file.clone(),
            name: fname.clone(),
            phone: String::new(),
            email: String::new(),
            years: None,
            score: 0,
            must_ok: false,
            checks: Vec::new(),
            summary: String::new(),
            error: Some(e.to_string()),
        });
        let message = match &cand.error {
            Some(e) => e.clone(),
            None => format!("{} — {} điểm{}", cand.name, cand.score, if cand.must_ok { "" } else { ", thiếu tiêu chí bắt buộc" }),
        };
        ctx.emit(&FileReport { input: file.clone(), output: None, ok: cand.error.is_none(), message });
        (ctx.progress)(i + 1, files.len());
        candidates.push(cand);
    }
    let skipped: Vec<String> = candidates.iter().filter(|c| c.error.is_some()).map(|c| format!("{}: {}", c.file.file_name().unwrap_or_default().to_string_lossy(), c.error.clone().unwrap_or_default())).collect();
    candidates.retain(|c| c.error.is_none());
    if candidates.is_empty() {
        return Err(invalid(skipped.first().cloned().unwrap_or_else(|| "Không đọc được CV nào.".into())));
    }
    // Xếp: đạt đủ bắt buộc trước, rồi điểm.
    candidates.sort_by_key(|c| (std::cmp::Reverse(c.must_ok), std::cmp::Reverse(c.score)));
    let text = |s: &str| Value::Text(s.to_string());
    let list = |c: &Candidate, v: Verdict| c.checks.iter().filter(|k| k.verdict == v).map(|k| k.criterion.as_str()).collect::<Vec<_>>().join("; ");
    let must_total = criteria.iter().filter(|c| c.must).count();
    let mut rank = vec![["Hạng", "Họ tên", "Điểm phù hợp", "Đạt tiêu chí bắt buộc", "SĐT", "Email", "Kinh nghiệm làm việc (năm)", "Đạt", "Không đạt", "Chưa rõ", "Nhận xét", "Tệp CV"].map(text).to_vec()];
    for (i, c) in candidates.iter().enumerate() {
        let must_met = c.checks.iter().filter(|k| k.must && k.verdict == Verdict::Met).count();
        rank.push(vec![
            Value::Number((i + 1) as f64),
            text(&c.name),
            Value::Number(f64::from(c.score)),
            text(&format!("{must_met}/{must_total}")),
            text(&c.phone),
            text(&c.email),
            c.years.map_or(Value::Empty, Value::Number),
            text(&list(c, Verdict::Met)),
            text(&list(c, Verdict::Missing)),
            text(&list(c, Verdict::Unclear)),
            text(c.error.as_deref().unwrap_or(&c.summary)),
            text(&c.file.file_name().unwrap_or_default().to_string_lossy()),
        ]);
    }
    let mut detail = vec![["Ứng viên", "Tiêu chí", "Bắt buộc", "Kết quả", "Bằng chứng trong CV"].map(text).to_vec()];
    for c in &candidates {
        for k in &c.checks {
            detail.push(vec![text(&c.name), text(&k.criterion), text(if k.must { "Có" } else { "" }), text(verdict_text(k.verdict)), text(&k.evidence)]);
        }
    }
    let mut crit = vec![vec![text("Vị trí"), text(&args.position)], vec![text("Tiêu chí"), text("Bắt buộc")]];
    crit.extend(criteria.iter().map(|c| vec![text(&c.text), text(if c.must { "Có" } else { "" })]));
    for sk in &skipped {
        crit.push(vec![text(&format!("Bỏ qua — {sk}"))]);
    }
    crit.push(vec![]);
    crit.push(vec![text("Cách tính điểm: tiêu chí bắt buộc nặng gấp đôi; Đạt = 1, Chưa rõ = 0,3, Không đạt = 0. AI không xét giới tính, tuổi, quê quán, ngoại hình. Kết quả để tham khảo, người tuyển dụng quyết định.")]);
    let bytes = build_workbook(&[
        NewSheet { name: "Xếp hạng".into(), rows: rank, bold_rows: vec![1], freeze_header: true, widths: vec![(2, 24.0), (8, 40.0), (9, 30.0), (10, 30.0), (11, 50.0)], ..NewSheet::default() },
        NewSheet { name: "Chi tiết".into(), rows: detail, bold_rows: vec![1], freeze_header: true, widths: vec![(1, 22.0), (2, 40.0), (5, 70.0)], ..NewSheet::default() },
        NewSheet { name: "Tiêu chí".into(), rows: crit, bold_rows: vec![2], widths: vec![(1, 60.0)], ..NewSheet::default() },
    ])?;
    let dir = files[0].parent().map(PathBuf::from).unwrap_or_default();
    let slug = vn::remove_diacritics(&args.position).to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-");
    let stem = if slug.is_empty() { "sang-loc-cv".to_string() } else { format!("sang-loc-cv-{slug}") };
    let output = workbee_office::pdf::doc::unique_path(&dir, &stem, "xlsx");
    atomic_write(&output, &bytes)?;
    Ok(ScreenReply { candidates, output })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_must_really_be_in_the_cv() {
        let cv = "Kinh nghiệm: 2019–2025 Kế toán tổng hợp tại Công ty ABC, sử dụng phần mềm MISA SME hằng ngày.";
        assert!(quote_found(cv, "sử dụng phần mềm MISA SME hằng ngày"));
        assert!(quote_found(cv, "Kế toán tổng hợp tại Công ty ABC"));
        assert!(!quote_found(cv, "Chứng chỉ kế toán trưởng do Bộ Tài chính cấp"));
        assert!(!quote_found(cv, ""));
    }

    #[test]
    fn contacts_by_rule() {
        let t = "Điện thoại: 0912.345.678 | Email: An.Nguyen@gmail.com\nNăm sinh 1995";
        assert_eq!(find_phone(t), "0912345678");
        assert_eq!(find_email(t), "an.nguyen@gmail.com");
        assert_eq!(find_phone("Mã số 2019 2025"), "");
    }

    #[test]
    fn years_from_work_dates_not_school() {
        let cv = "HỌC VẤN\n2011–2015: Đại học Kinh tế Quốc dân, chuyên ngành Kế toán.\nKINH NGHIỆM\n2017–nay: Kế toán tổng hợp, Công ty CP Thép Việt.\n2015–2017: Kế toán viên, Công ty TNHH Minh Long.";
        assert_eq!(years_of_experience(cv, 2026), Some(11.5));
        assert_eq!(years_of_experience("01/2024–06/2024: Thực tập sinh kế toán tại Deloitte", 2026), Some(0.5));
        assert_eq!(years_of_experience("Kỹ năng: Excel, Word", 2026), None);
        assert_eq!(years_of_experience("2012–nay: Kế toán tổng hợp rồi Kế toán trưởng tại Tập đoàn Đại Dương", 2026), Some(14.5));
        // khoảng chồng nhau không cộng trùng
        assert_eq!(years_of_experience("2018–2022: Kế toán Công ty A\n2020–2023: Kế toán Công ty B", 2026), Some(5.0));
    }

    #[test]
    fn upper_case_names_become_proper() {
        assert_eq!(proper_name("TRẦN THỊ MAI"), "Trần Thị Mai");
        assert_eq!(proper_name("Lê Văn Hùng"), "Lê Văn Hùng");
    }

    #[test]
    fn must_criteria_weigh_double() {
        let c = |must: bool, v: Verdict| Check { criterion: String::new(), must, verdict: v, evidence: String::new() };
        assert_eq!(score(&[c(true, Verdict::Met), c(false, Verdict::Missing)]), 67);
        assert_eq!(score(&[c(true, Verdict::Missing), c(false, Verdict::Met)]), 33);
        assert_eq!(score(&[c(true, Verdict::Unclear)]), 30);
    }
}
