//! Thêm việc AI trên tài liệu: giải thích chỗ khác nhau giữa hai bản, hỏi đáp trên cả thư mục tài liệu
//! (tìm đoạn liên quan theo từ khoá rồi trả lời kèm tên tệp), phân loại một cột Excel theo nhóm.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use workbee_office::compare::{self, CompareArgs, MatchOptions};
use workbee_office::error::{OfficeError, Result};
use workbee_office::excel_tools::model::{cell_style, col_letters, col_number, normalize_refs, refresh_dimension, set_cell, Book, Value};
use workbee_office::pdf::doc::sibling;
use workbee_office::tools::ToolContext;

use crate::engine::{self, Ask};
use crate::text::{split_parts, SYSTEM};

fn stopped() -> OfficeError {
    OfficeError::Invalid("Đã dừng.".into())
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

// ------------------------------------------------------------------ giải thích chỗ khác nhau

#[derive(Debug, Clone, Deserialize)]
pub struct DiffArgs {
    pub a: PathBuf,
    pub b: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffReply {
    pub text: String,
    pub changes: usize,
}

/// Danh sách thay đổi gọn cho AI: "[SỬA] cũ: … / mới: …", "[THÊM] …", "[BỎ] …".
pub fn change_list(reply: &compare::CompareReply) -> Vec<String> {
    reply
        .blocks
        .iter()
        .filter_map(|b| match b.kind.as_str() {
            "changed" => Some(format!("[SỬA] cũ: {} / mới: {}", clip(b.a.as_deref().unwrap_or(""), 700), clip(b.b.as_deref().unwrap_or(""), 700))),
            "added" => Some(format!("[THÊM] {}", clip(b.b.as_deref().unwrap_or(""), 700))),
            "removed" => Some(format!("[BỎ] {}", clip(b.a.as_deref().unwrap_or(""), 700))),
            _ => None,
        })
        .collect()
}

pub fn explain_diff(args: DiffArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<DiffReply> {
    ctx.log_line("Đang so hai bản…");
    let reply = compare::run(CompareArgs { a: args.a.clone(), b: args.b.clone(), options: MatchOptions::default() }, ctx)?;
    let changes = change_list(&reply);
    if changes.is_empty() {
        let text = "Hai bản giống nhau về chữ, không có chỗ nào khác.".to_string();
        token(&text);
        return Ok(DiffReply { text, changes: 0 });
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    let all = changes.join("\n");
    let source = if all.chars().count() > 30_000 {
        let mut notes = String::new();
        for part in split_parts(&all, 15_000) {
            if (ctx.cancelled)() {
                return Err(stopped());
            }
            ctx.log_line("Nhiều thay đổi, đang ghi ý từng phần…");
            let ask = Ask {
                system: Some(SYSTEM),
                prompt: &format!("{part}\n\nTóm tắt các thay đổi trên (bản cũ → bản mới), giữ đúng số liệu, thời hạn, tên đơn vị, gạch đầu dòng ngắn."),
                images: &[],
                max_tokens: 1500,
                json: false,
            };
            notes.push_str(&engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?);
            notes.push('\n');
        }
        notes
    } else {
        all
    };
    ctx.log_line("Đang giải thích các thay đổi…");
    let a = args.a.file_name().unwrap_or_default().to_string_lossy();
    let b = args.b.file_name().unwrap_or_default().to_string_lossy();
    let prompt = format!(
        "Các chỗ khác nhau giữa bản cũ \"{a}\" và bản mới \"{b}\":\n{source}\n\n\
Giải thích cho người đọc văn phòng bằng Markdown:\n## Thay đổi về nội dung\n(số liệu, thời hạn, trách nhiệm, điều khoản, đối tượng — ghi rõ cũ → mới, mỗi ý một dòng)\n\
## Thay đổi câu chữ\n(gộp gọn các chỗ chỉ sửa chính tả, diễn đạt)\n## Cần chú ý\n(thay đổi nào ảnh hưởng tới người thực hiện)\n\
Bỏ mục nào không có. Chỉ dựa trên danh sách thay đổi, không bịa."
    );
    let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 3000, json: false };
    let text = engine::ask(&lease, &ask, ctx.cancelled, token)?;
    Ok(DiffReply { text: text.trim().to_string(), changes: changes.len() })
}

// ------------------------------------------------------------------ hỏi đáp trên thư mục

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryArgs {
    /// Thư mục hoặc tệp (thư mục đọc cả thư mục con).
    pub paths: Vec<PathBuf>,
    pub question: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryReply {
    pub text: String,
    pub files: usize,
    pub skipped: usize,
    pub sources: Vec<String>,
}

const DOC_EXT: &[&str] = &["docx", "pdf", "txt", "md", "xlsx", "csv"];
const MAX_FILES: usize = 800;
const PASSAGE: usize = 900;
const CONTEXT_CHARS: usize = 14_000;

fn collect(paths: &[PathBuf], out: &mut Vec<PathBuf>, depth: usize) {
    for p in paths {
        if out.len() >= MAX_FILES {
            return;
        }
        if p.is_dir() && depth < 6 {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            inside.sort();
            inside.retain(|f| !f.file_name().is_some_and(|n| n.to_string_lossy().starts_with(['.', '~'])));
            collect(&inside, out, depth + 1);
        } else if p.extension().and_then(|e| e.to_str()).is_some_and(|e| DOC_EXT.contains(&e.to_ascii_lowercase().as_str())) {
            out.push(p.clone());
        }
    }
}

/// Từ khoá: chữ thường, bỏ dấu câu; giữ dấu thanh (tiếng Việt khác nghĩa theo dấu).
pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '/').filter(|w| !w.is_empty()).map(str::to_string).collect()
}

const STOP: &[&str] = &["và", "của", "là", "các", "những", "có", "cho", "trong", "được", "với", "không", "này", "đó", "thì", "để", "một", "về", "theo", "ở", "nào", "gì", "bao", "nhiêu", "ai", "đâu", "khi", "hay", "hoặc", "đã", "sẽ", "bị", "nhé", "ạ"];

/// Chấm điểm đoạn theo từ khoá câu hỏi (IDF) + thưởng khi trùng cặp từ liền nhau (tiếng Việt ghép 2 âm tiết).
pub fn rank(passages: &[(String, String)], question: &str, top: usize) -> Vec<usize> {
    let q: Vec<String> = words(question).into_iter().filter(|w| !STOP.contains(&w.as_str())).collect();
    if q.is_empty() {
        return (0..passages.len().min(top)).collect();
    }
    let q_pairs: HashSet<(String, String)> = q.windows(2).map(|w| (w[0].clone(), w[1].clone())).collect();
    let n = passages.len() as f64;
    let toks: Vec<Vec<String>> = passages.iter().map(|(_, t)| words(t)).collect();
    let mut df: HashMap<&str, usize> = HashMap::new();
    for t in &toks {
        let uniq: HashSet<&str> = t.iter().map(String::as_str).collect();
        for w in uniq {
            *df.entry(w).or_default() += 1;
        }
    }
    let mut scored: Vec<(f64, usize)> = toks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let set: HashSet<&str> = t.iter().map(String::as_str).collect();
            let mut s = 0.0;
            for w in &q {
                if set.contains(w.as_str()) {
                    let d = *df.get(w.as_str()).unwrap_or(&1) as f64;
                    s += ((n + 1.0) / d).ln();
                }
            }
            let pairs = t.windows(2).filter(|w| q_pairs.contains(&(w[0].clone(), w[1].clone()))).count();
            s += 2.0 * pairs as f64;
            (s, i)
        })
        .filter(|(s, _)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(top).map(|(_, i)| i).collect()
}

pub fn library(args: LibraryArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<LibraryReply> {
    if args.question.trim().is_empty() {
        return Err(OfficeError::Invalid("Gõ câu hỏi trước.".into()));
    }
    let mut files = Vec::new();
    collect(&args.paths, &mut files, 0);
    if files.is_empty() {
        return Err(OfficeError::Invalid("Không thấy tài liệu Word, PDF, Excel, TXT nào trong chỗ đã chọn.".into()));
    }
    let mut passages: Vec<(String, String)> = Vec::new();
    let mut skipped = 0usize;
    for (i, f) in files.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(stopped());
        }
        if i % 10 == 0 {
            ctx.log_line(&format!("Đang đọc tài liệu {}/{}…", i + 1, files.len()));
        }
        (ctx.progress)(i + 1, files.len());
        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // PDF scan, tệp hỏng: bỏ qua (đọc bằng mắt AI từng trang thì quá chậm cho cả thư mục).
        match crate::media::document_text(f) {
            Ok(Some(text)) if !text.trim().is_empty() => {
                for part in split_parts(&text, PASSAGE) {
                    if !part.trim().is_empty() {
                        passages.push((name.clone(), part));
                    }
                }
            }
            _ => skipped += 1,
        }
    }
    if passages.is_empty() {
        return Err(OfficeError::Invalid("Các tài liệu đã chọn không có chữ đọc được (có thể là bản scan).".into()));
    }
    let picked = rank(&passages, &args.question, 24);
    if picked.is_empty() {
        let text = "Không tìm thấy đoạn nào trong tài liệu liên quan tới câu hỏi. Thử hỏi bằng từ khác có trong văn bản.".to_string();
        token(&text);
        return Ok(LibraryReply { text, files: files.len(), skipped, sources: Vec::new() });
    }
    let mut context = String::new();
    let mut sources: Vec<String> = Vec::new();
    for i in picked {
        let (name, text) = &passages[i];
        if context.chars().count() + text.chars().count() > CONTEXT_CHARS {
            break;
        }
        context.push_str(&format!("<doan tep=\"{name}\">\n{}\n</doan>\n", text.trim()));
        if !sources.contains(name) {
            sources.push(name.clone());
        }
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    ctx.log_line("Đang trả lời…");
    let prompt = format!(
        "Các đoạn trích từ kho tài liệu của người dùng:\n{context}\n\nCâu hỏi: {}\n\n\
Trả lời chỉ dựa trên các đoạn trên. Sau mỗi ý ghi nguồn trong ngoặc vuông, ví dụ [ten-tep.docx]. \
Nếu các đoạn không đủ thông tin, nói rõ \"Kho tài liệu không nêu thông tin này\". Không bịa.",
        args.question.trim()
    );
    let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 2000, json: false };
    let text = engine::ask(&lease, &ask, ctx.cancelled, token)?;
    Ok(LibraryReply { text: text.trim().to_string(), files: files.len(), skipped, sources })
}

// ------------------------------------------------------------------ phân loại cột Excel

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassifyArgs {
    pub path: PathBuf,
    #[serde(default)]
    pub sheet: String,
    pub column: String,
    /// Các nhóm, mỗi dòng/dấu phẩy một nhóm. Trống = AI tự đặt nhóm.
    #[serde(default)]
    pub categories: String,
    /// Mô tả cách chia (không bắt buộc), ví dụ "theo phòng ban".
    #[serde(default)]
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassifyReply {
    pub output: PathBuf,
    pub column: String,
    pub rows: usize,
    pub counts: BTreeMap<String, usize>,
}

pub fn parse_categories(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in raw.split(['\n', ',', ';']).map(|c| c.trim().to_string()).filter(|c| !c.is_empty()) {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

pub fn classify(args: ClassifyArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<ClassifyReply> {
    let book = Book::open(&args.path)?;
    let sheet = book.sheet(&args.sheet)?;
    let column = col_number(args.column.trim()).ok_or_else(|| OfficeError::Invalid(format!("\"{}\" không phải tên cột (A, B, AB...).", args.column)))?;
    let mut doc = book.pkg.xml(&sheet.part)?;
    normalize_refs(&mut doc.root);
    let grid = book.grid_of(&doc.root);
    let header = grid.get(1, column).display(book.date1904);
    let rows: Vec<(u32, String)> = (2..=grid.max_row)
        .map(|r| (r, grid.get(r, column).display(book.date1904).trim().to_string()))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    if rows.is_empty() {
        return Err(OfficeError::Invalid(format!("Cột {} không có dữ liệu từ dòng 2.", args.column.to_uppercase())));
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    let mut unique: Vec<String> = Vec::new();
    for (_, v) in &rows {
        if !unique.contains(v) {
            unique.push(v.clone());
        }
    }
    let mut cats = parse_categories(&args.categories);
    if cats.is_empty() {
        ctx.log_line("Đang đặt nhóm…");
        let sample: Vec<&str> = unique.iter().take(120).map(String::as_str).collect();
        let hint = if args.hint.trim().is_empty() { String::new() } else { format!(" Cách chia: {}.", args.hint.trim()) };
        let prompt = format!(
            "Cột \"{header}\" có các giá trị: {}\n\nĐề xuất 3–8 nhóm ngắn gọn (tiếng Việt) để phân loại các giá trị này.{hint} Trả JSON {{\"nhom\": [\"...\"]}}.",
            serde_json::to_string(&sample).unwrap_or_default()
        );
        let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 400, json: true };
        let reply = engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?;
        cats = serde_json::from_str::<Json>(&reply)
            .ok()
            .and_then(|v| v["nhom"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect()))
            .unwrap_or_default();
        if cats.is_empty() {
            return Err(OfficeError::Invalid("Trợ lý chưa đặt được nhóm, hãy gõ các nhóm muốn chia.".into()));
        }
        token(&format!("**Nhóm:** {}\n\n", cats.join(", ")));
    }
    let other = "Khác".to_string();
    let mut map: HashMap<String, String> = HashMap::new();
    let total = unique.len();
    // WHY trả cặp giá trị → nhóm và khớp theo giá trị: trả mảng theo vị trí thì lệch một ô là sai dây chuyền
    // (QA 02/12: "phòng kế toán" → Hành chính, "Hành chính tổng hợp" → Kỹ thuật).
    const BATCH: usize = 20;
    for (b, chunk) in unique.chunks(BATCH).enumerate() {
        if (ctx.cancelled)() {
            return Err(stopped());
        }
        let done = (b * BATCH + chunk.len()).min(total);
        ctx.log_line(&format!("Đang phân loại {done}/{total}…"));
        let hint = if args.hint.trim().is_empty() { String::new() } else { format!("Cách chia: {}.\n", args.hint.trim()) };
        let prompt = format!(
            "{hint}Xếp mỗi giá trị vào đúng MỘT nhóm trong: {}. Đọc kỹ từng giá trị (viết tắt như HC-TH, KT-TV, P.KT là tên đơn vị). \
Không hợp nhóm nào thì ghi \"Khác\".\nGiá trị: {}\n\n\
Trả JSON {{\"ket_qua\": [{{\"gia_tri\": \"chép nguyên giá trị\", \"nhom\": \"tên nhóm\"}}]}}, mỗi giá trị một phần tử.",
            serde_json::to_string(&cats).unwrap_or_default(),
            serde_json::to_string(chunk).unwrap_or_default()
        );
        let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: (chunk.len() as u32) * 60 + 200, json: true };
        let reply = engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?;
        let pairs: Vec<(String, String)> = serde_json::from_str::<Json>(&reply)
            .ok()
            .and_then(|v| v["ket_qua"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|x| Some((x["gia_tri"].as_str()?.trim().to_string(), x["nhom"].as_str()?.trim().to_string())))
            .collect();
        for value in chunk {
            let label = pairs
                .iter()
                .find(|(v, _)| v == value)
                .or_else(|| pairs.iter().find(|(v, _)| v.to_lowercase() == value.to_lowercase()))
                .and_then(|(_, g)| cats.iter().find(|c| c.to_lowercase() == g.to_lowercase()).cloned())
                .unwrap_or_else(|| other.clone());
            map.insert(value.clone(), label);
        }
        (ctx.progress)(done, total);
    }
    // Ghi vào cột trống đầu tiên sau dữ liệu, tiêu đề "<tên cột> – nhóm (AI)".
    let target = grid.max_col + 1;
    let header_style = cell_style(&doc.root, column, 1);
    set_cell(&mut doc.root, target, 1, &Value::Text(format!("{} – nhóm (AI)", if header.is_empty() { "Cột".into() } else { header.clone() })), header_style);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (r, v) in &rows {
        let label = map.get(v).cloned().unwrap_or_else(|| other.clone());
        *counts.entry(label.clone()).or_default() += 1;
        set_cell(&mut doc.root, target, *r, &Value::Text(label), None);
    }
    refresh_dimension(&mut doc.root);
    let Book { mut pkg, .. } = book;
    pkg.set_xml(&sheet.part, &doc);
    let out = sibling(&args.path, "-phan-loai", "xlsx");
    pkg.save_to(&out)?;
    for (k, v) in &counts {
        token(&format!("- {k}: {v} dòng\n"));
    }
    Ok(ClassifyReply { output: out, column: col_letters(target), rows: rows.len(), counts })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranking_prefers_passages_with_question_words() {
        let p = vec![
            ("a.docx".to_string(), "Lịch họp giao ban tuần sau vào thứ hai.".to_string()),
            ("b.docx".to_string(), "Hạn nộp dự toán ngân sách năm 2027 là ngày 10/12/2026.".to_string()),
            ("c.docx".to_string(), "Quy chế chi tiêu nội bộ áp dụng từ năm 2026.".to_string()),
        ];
        let top = rank(&p, "Hạn nộp dự toán ngân sách là ngày nào?", 2);
        assert_eq!(top[0], 1);
        assert!(rank(&p, "xe máy điện", 3).is_empty());
    }

    #[test]
    fn categories_split_on_lines_and_commas() {
        assert_eq!(parse_categories("Hành chính, Kế toán\nKỹ thuật; Kế toán"), vec!["Hành chính", "Kế toán", "Kỹ thuật"]);
        assert!(parse_categories("  \n ").is_empty());
    }

    #[test]
    fn folders_collect_documents_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("con")).unwrap();
        std::fs::write(dir.path().join("a.docx"), b"").unwrap();
        std::fs::write(dir.path().join("con/b.pdf"), b"").unwrap();
        std::fs::write(dir.path().join("anh.png"), b"").unwrap();
        std::fs::write(dir.path().join("~$tam.docx"), b"").unwrap();
        let mut out = Vec::new();
        collect(&[dir.path().to_path_buf()], &mut out, 0);
        assert_eq!(out, vec![dir.path().join("a.docx"), dir.path().join("con/b.pdf")]);
    }
}
