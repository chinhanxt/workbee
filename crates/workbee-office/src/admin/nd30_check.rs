//! Kiểm tra thể thức văn bản hành chính theo Nghị định 30/2020/NĐ-CP (Phụ lục I) và sửa tự động
//! những lỗi sửa được: khổ giấy, lề, phông chữ, cỡ chữ nội dung, giãn dòng, cách đoạn, Quốc hiệu,
//! Tiêu ngữ, địa danh ngày tháng, tên cơ quan ban hành, số trang, Nơi nhận.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{
    EncodingOptions, FileReport, OutputMode, PagePosition, VnEncoding, WordPageFormat, WordPageNumberOptions,
};
use crate::tools::ToolContext;
use crate::xml::{Document, Element};

use super::wx::{self, fold, Effective, StyleSheet};

/// Mức độ của một vấn đề.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    #[serde(rename = "lỗi")]
    Error,
    #[serde(rename = "cảnh báo")]
    Warning,
    #[serde(rename = "gợi ý")]
    Hint,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub code: &'static str,
    pub level: Level,
    /// "Toàn văn bản", "Đoạn 12: “...”"...
    pub location: String,
    pub message: String,
    pub fixable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub hints: usize,
    pub fixable: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub path: PathBuf,
    pub issues: Vec<Issue>,
    pub summary: Summary,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckArgs {
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixArgs {
    pub paths: Vec<PathBuf>,
    /// Chỉ sửa các mã này; rỗng/vắng = mọi lỗi sửa được.
    #[serde(default)]
    pub codes: Option<Vec<String>>,
    #[serde(default)]
    pub output: OutputMode,
}

// ---------------------------------------------------------------- chuẩn NĐ30

const A4: (i64, i64) = (11906, 16838);
const TWIPS_PER_CM: f64 = 566.93;
/// Lề trang dọc (cm): (tên, phần tử pgMar, min, max, giá trị chuẩn khi sửa).
const MARGINS: [(&str, &str, f64, f64, i64); 4] = [
    ("trên", "w:top", 2.0, 2.5, 1134),
    ("dưới", "w:bottom", 2.0, 2.5, 1134),
    ("trái", "w:left", 3.0, 3.5, 1701),
    ("phải", "w:right", 1.5, 2.0, 1134),
];
const QUOC_HIEU: &str = "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM";
const TIEU_NGU: &str = "Độc lập - Tự do - Hạnh phúc";
/// Đoạn đầu văn bản được coi là phần thể thức (Quốc hiệu, số ký hiệu, địa danh...).
const HEAD_ZONE: usize = 25;

/// Thứ tự con của `w:sectPr`.
const SECT_ORDER: &[&str] = &[
    "headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar",
    "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote",
    "titlePg", "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange",
];

// ---------------------------------------------------------------- đọc đoạn

/// Một đoạn kèm vị trí của nó trong văn bản.
struct ParaRef<'a> {
    p: &'a Element,
    in_table: bool,
    /// Ô (bảng cấp đầu, hàng, cột) chứa đoạn.
    cell: Option<(usize, usize, usize)>,
}

fn collect_paras<'a>(body: &'a Element) -> Vec<ParaRef<'a>> {
    fn walk<'a>(e: &'a Element, cell: Option<(usize, usize, usize)>, depth: usize, tables: &mut usize, out: &mut Vec<ParaRef<'a>>) {
        for child in e.elements() {
            match child.local() {
                "p" => out.push(ParaRef { p: child, in_table: depth > 0, cell }),
                "tbl" => {
                    let index = if depth == 0 {
                        *tables += 1;
                        *tables - 1
                    } else {
                        cell.map_or(0, |c| c.0)
                    };
                    for (r, tr) in child.children_named("tr").enumerate() {
                        for (c, tc) in tr.children_named("tc").enumerate() {
                            let here = if depth == 0 { Some((index, r, c)) } else { cell };
                            walk(tc, here, depth + 1, tables, out);
                        }
                    }
                }
                "drawing" | "pict" | "AlternateContent" | "object" => {}
                _ => walk(child, cell, depth, tables, out),
            }
        }
    }
    let mut out = Vec::new();
    let mut tables = 0;
    walk(body, None, 0, &mut tables, &mut out);
    out
}

fn snippet(text: &str) -> String {
    let t: String = text.trim().chars().take(45).collect();
    if text.trim().chars().count() > 45 {
        format!("{t}…")
    } else {
        t
    }
}

fn location(index: usize, text: &str) -> String {
    format!("Đoạn {}: “{}”", index + 1, snippet(text))
}

/// Định dạng thật của các run có chữ trong đoạn.
fn text_runs<'a>(styles: &StyleSheet, p: &'a Element) -> Vec<(&'a Element, Effective, String)> {
    wx::runs(p)
        .into_iter()
        .filter_map(|r| {
            let text = wx::run_text(r);
            (!text.trim().is_empty()).then(|| (r, styles.run(p, r), text))
        })
        .collect()
}

fn is_heading_style(id: Option<&str>) -> bool {
    id.is_some_and(|s| {
        let s = s.to_ascii_lowercase();
        s.starts_with("heading") || s.starts_with("title") || s.starts_with("toc") || s.starts_with("caption")
    })
}

/// Đoạn nội dung: ngoài bảng, ngoài vùng thể thức, đủ dài, không phải tiêu đề.
fn is_body_paragraph(styles: &StyleSheet, r: &ParaRef<'_>, index: usize, text: &str) -> bool {
    let t = text.trim();
    !r.in_table
        && index >= 3
        && t.chars().count() >= 30
        && !is_heading_style(styles.paragraph_style(r.p))
        && t != t.to_uppercase()
}

/// Chữ ngày tháng: (vị trí byte của ngày, của tháng) trong đoạn kiểu "..., ngày 5 tháng 2 năm 2026".
fn parse_date_line(text: &str) -> Option<(u32, u32, String)> {
    let lower = text.to_lowercase();
    let ngay = lower.find("ngày")?;
    let thang = lower[ngay..].find("tháng")? + ngay;
    let nam = lower[thang..].find("năm")? + thang;
    let day = lower[ngay + "ngày".len()..thang].trim();
    let month = lower[thang + "tháng".len()..nam].trim();
    if day.is_empty() || month.is_empty() || !day.chars().all(|c| c.is_ascii_digit()) || !month.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((day.parse().ok()?, month.parse().ok()?, format!("{day}|{month}")))
}

/// Viết lại ngày/tháng theo NĐ30: ngày dưới 10 và tháng 1, 2 có số 0 phía trước.
fn pad_date_text(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let ngay = lower.find("ngày")?;
    let thang = lower[ngay..].find("tháng")? + ngay;
    let nam = lower[thang..].find("năm")? + thang;
    let (day, month, _) = parse_date_line(text)?;
    let day_txt = if day < 10 { format!("0{day}") } else { day.to_string() };
    let month_txt = if month < 3 { format!("0{month}") } else { month.to_string() };
    Some(format!(
        "{}ngày {day_txt} tháng {month_txt} {}",
        &text[..ngay],
        &text[nam..]
    ))
}

fn date_needs_padding(text: &str) -> bool {
    let Some((day, month, raw)) = parse_date_line(text) else {
        return false;
    };
    let (d, m) = raw.split_once('|').unwrap_or(("", ""));
    let want_day = if day < 10 { format!("0{day}") } else { day.to_string() };
    let want_month = if month < 3 { format!("0{month}") } else { month.to_string() };
    d != want_day || m != want_month
}

fn has_page_field(e: &Element) -> bool {
    let mut found = false;
    e.walk(&mut |x| {
        let instr = match x.local() {
            "fldSimple" => x.attr("w:instr").map(str::to_string),
            "instrText" => Some(x.text()),
            _ => None,
        };
        if let Some(i) = instr {
            let upper = i.trim().to_uppercase();
            if upper.starts_with("PAGE") && !upper.starts_with("PAGEREF") {
                found = true;
            }
        }
    });
    found
}

fn header_parts(pkg: &Package, main: &str, rel: &str) -> Result<Vec<String>> {
    Ok(pkg
        .relationships(main)?
        .into_iter()
        .filter(|r| r.rel_type == rel)
        .map(|r| r.target)
        .collect())
}

// ---------------------------------------------------------------- phân tích

/// Kết quả phân tích: danh sách vấn đề và đoạn cần sửa theo từng mã.
struct Analysis {
    issues: Vec<Issue>,
    targets: BTreeMap<&'static str, BTreeSet<usize>>,
    legacy: Option<VnEncoding>,
}

impl Analysis {
    fn push(&mut self, code: &'static str, level: Level, location: String, message: String, fixable: bool) {
        self.issues.push(Issue {
            code,
            level,
            location,
            message,
            fixable,
        });
    }

    fn target(&mut self, code: &'static str, index: usize) {
        self.targets.entry(code).or_default().insert(index);
    }
}

fn in_range(v: f64, lo: f64, hi: f64) -> bool {
    v >= lo - 0.001 && v <= hi + 0.001
}

fn fmt_cm(twips: i64) -> String {
    format!("{:.2}", twips as f64 / TWIPS_PER_CM).replace('.', ",")
}

fn analyze(pkg: &Package) -> Result<Analysis> {
    let main = pkg.main_part()?;
    let doc = pkg.xml(&main)?;
    let styles = StyleSheet::load(pkg, &main)?;
    let body = doc
        .root
        .child("body")
        .ok_or_else(|| OfficeError::Invalid("Văn bản không có phần thân (w:body).".into()))?;
    let mut a = Analysis {
        issues: Vec::new(),
        targets: BTreeMap::new(),
        legacy: None,
    };

    // Khổ giấy và lề.
    for (i, sect) in body.descendants("sectPr").iter().enumerate() {
        let where_ = if i == 0 { "Toàn văn bản".to_string() } else { format!("Section {}", i + 1) };
        let size = sect.child("pgSz");
        let w: i64 = size.and_then(|s| s.attr("w:w")).and_then(|v| v.parse().ok()).unwrap_or(A4.0);
        let h: i64 = size.and_then(|s| s.attr("w:h")).and_then(|v| v.parse().ok()).unwrap_or(A4.1);
        let a4 = ((w - A4.0).abs() <= 40 && (h - A4.1).abs() <= 40) || ((w - A4.1).abs() <= 40 && (h - A4.0).abs() <= 40);
        if !a4 {
            a.push("PAGE_SIZE", Level::Error, where_.clone(), format!("Khổ giấy {} × {} cm, phải là A4 (21 × 29,7 cm).", fmt_cm(w), fmt_cm(h)), true);
        }
        if w < h {
            if let Some(mar) = sect.child("pgMar") {
                let mut wrong = Vec::new();
                for (name, attr, lo, hi, _) in MARGINS {
                    let v: i64 = mar.attr(attr).and_then(|v| v.parse::<f64>().ok()).map_or(0, |v| v.abs() as i64);
                    let cm = v as f64 / TWIPS_PER_CM;
                    if !in_range(cm, lo, hi) {
                        wrong.push(format!("{name} {} cm (chuẩn {}–{} cm)", fmt_cm(v), fmt_num(lo), fmt_num(hi)));
                    }
                }
                if !wrong.is_empty() {
                    a.push("MARGIN", Level::Error, where_, format!("Lề chưa đúng: {}.", wrong.join("; ")), true);
                }
            }
        }
    }

    let paras = collect_paras(body);
    let texts: Vec<String> = paras.iter().map(|r| wx::para_text(r.p)).collect();

    // Phông chữ, bộ mã.
    let mut other_fonts: BTreeMap<String, usize> = BTreeMap::new();
    let mut legacy: std::collections::HashMap<VnEncoding, usize> = std::collections::HashMap::new();
    let mut legacy_first: Option<usize> = None;
    for (i, r) in paras.iter().enumerate() {
        for (_, eff, text) in text_runs(&styles, r.p) {
            if let Some(enc) = crate::vn::encoding_for_font(&eff.font) {
                *legacy.entry(enc).or_default() += 1;
                legacy_first.get_or_insert(i);
            } else if !eff.font.eq_ignore_ascii_case("Times New Roman") {
                *other_fonts.entry(eff.font.clone()).or_default() += 1;
                a.target("FONT", i);
            }
            if eff.font.eq_ignore_ascii_case("Times New Roman") && text.chars().count() >= 8 {
                if let Some(enc @ (VnEncoding::Tcvn3 | VnEncoding::Vni)) = crate::vn::detect(&text) {
                    if !text.chars().any(|c| c as u32 > 0x2000) {
                        *legacy.entry(enc).or_default() += 1;
                        legacy_first.get_or_insert(i);
                    }
                }
            }
        }
    }
    if let Some((enc, _)) = legacy.iter().max_by_key(|(e, n)| (**n, e.label())) {
        a.legacy = Some(*enc);
        let i = legacy_first.unwrap_or(0);
        a.push(
            "LEGACY_ENCODING",
            Level::Error,
            location(i, &texts[i]),
            format!("Văn bản dùng bảng mã {} (phông cũ), NĐ30 yêu cầu phông Unicode (TCVN 6909:2001).", enc.label()),
            true,
        );
    }
    if !other_fonts.is_empty() {
        let list: Vec<String> = other_fonts.keys().take(4).cloned().collect();
        a.push(
            "FONT",
            Level::Error,
            "Toàn văn bản".into(),
            format!("Có chữ dùng phông {}; phải dùng Times New Roman.", list.join(", ")),
            true,
        );
    }

    // Cỡ chữ, giãn dòng, cách đoạn của phần nội dung.
    let mut size_first = None;
    let mut line_first = None;
    let mut spacing_count = 0;
    for (i, r) in paras.iter().enumerate() {
        if !is_body_paragraph(&styles, r, i, &texts[i]) {
            continue;
        }
        if text_runs(&styles, r.p).iter().any(|(_, e, _)| !in_range(e.size, 13.0, 14.0)) {
            size_first.get_or_insert(i);
            a.target("BODY_SIZE", i);
        }
        let pp = styles.paragraph(r.p);
        if let Some((line, rule)) = &pp.line {
            if rule == "auto" && !in_range(*line as f64 / 240.0, 1.0, 1.5) {
                line_first.get_or_insert(i);
                a.target("LINE_SPACING", i);
            }
        }
        let next_before = paras.get(i + 1).and_then(|n| styles.paragraph(n.p).before).unwrap_or(0);
        if pp.after.unwrap_or(0).max(next_before) < 120 {
            spacing_count += 1;
            a.target("PARA_SPACING", i);
        }
    }
    if let Some(i) = size_first {
        let n = a.targets["BODY_SIZE"].len();
        a.push("BODY_SIZE", Level::Error, location(i, &texts[i]), format!("{n} đoạn nội dung có cỡ chữ ngoài 13–14."), true);
    }
    if let Some(i) = line_first {
        let n = a.targets["LINE_SPACING"].len();
        a.push("LINE_SPACING", Level::Warning, location(i, &texts[i]), format!("{n} đoạn giãn dòng ngoài khoảng từ dòng đơn đến 1,5 dòng."), true);
    }
    if spacing_count > 0 {
        a.push("PARA_SPACING", Level::Hint, "Toàn văn bản".into(), format!("{spacing_count} đoạn cách đoạn dưới 6pt."), true);
    }

    // Quốc hiệu.
    let head = paras.len().min(HEAD_ZONE);
    let qh_fold = fold(QUOC_HIEU);
    match (0..head).find(|&i| fold(&texts[i]).contains(&qh_fold)) {
        None => a.push("QUOC_HIEU_MISSING", Level::Error, "Đầu văn bản".into(), format!("Không thấy Quốc hiệu “{QUOC_HIEU}”."), false),
        Some(i) => {
            let runs = text_runs(&styles, paras[i].p);
            let mut problems = Vec::new();
            let upper = texts[i].trim() == texts[i].trim().to_uppercase() || runs.iter().all(|(_, e, _)| e.caps);
            if !upper {
                problems.push("chưa in hoa");
            }
            if !runs.iter().all(|(_, e, _)| e.bold) {
                problems.push("chưa in đậm");
            }
            if !runs.iter().all(|(_, e, _)| in_range(e.size, 12.0, 13.0)) {
                problems.push("cỡ chữ phải 12–13");
            }
            if !problems.is_empty() {
                a.target("QUOC_HIEU_FORMAT", i);
                a.push("QUOC_HIEU_FORMAT", Level::Error, location(i, &texts[i]), format!("Quốc hiệu {}.", problems.join(", ")), true);
            }
        }
    }

    // Tiêu ngữ.
    let tn_key: String = fold(TIEU_NGU).replace(' ', "");
    match (0..head).find(|&i| fold(&texts[i]).replace(' ', "").contains(&tn_key)) {
        None => a.push("TIEU_NGU_MISSING", Level::Error, "Đầu văn bản".into(), format!("Không thấy Tiêu ngữ “{TIEU_NGU}”."), false),
        Some(i) => {
            let runs = text_runs(&styles, paras[i].p);
            let mut problems = Vec::new();
            if texts[i].trim() != TIEU_NGU {
                problems.push("viết đúng “Độc lập - Tự do - Hạnh phúc” (hoa chữ đầu mỗi cụm, gạch nối có cách)");
            }
            if !runs.iter().all(|(_, e, _)| e.bold) {
                problems.push("chưa in đậm");
            }
            if !runs.iter().all(|(_, e, _)| in_range(e.size, 13.0, 14.0)) {
                problems.push("cỡ chữ phải 13–14");
            }
            if !problems.is_empty() {
                a.target("TIEU_NGU_FORMAT", i);
                a.push("TIEU_NGU_FORMAT", Level::Error, location(i, &texts[i]), format!("Tiêu ngữ {}.", problems.join(", ")), true);
            }
            let underlined = runs.iter().all(|(_, e, _)| e.underline);
            let border = styles.paragraph(paras[i].p).border_bottom.unwrap_or(false);
            let has_shape = |p: &Element| !p.descendants("drawing").is_empty() || !p.descendants("pict").is_empty() || !p.descendants("line").is_empty();
            let shape = has_shape(paras[i].p) || paras.get(i + 1).is_some_and(|n| has_shape(n.p));
            if !(underlined || border || shape) {
                a.target("TIEU_NGU_LINE", i);
                a.push("TIEU_NGU_LINE", Level::Warning, location(i, &texts[i]), "Dưới Tiêu ngữ chưa có đường kẻ ngang nét liền.".into(), true);
            }
        }
    }

    // Số, ký hiệu.
    match (0..head).find(|&i| {
        let t = texts[i].trim_start();
        t.starts_with("Số:") || t.starts_with("Số :") || t.starts_with("SỐ:")
    }) {
        None => a.push("SO_KY_HIEU", Level::Warning, "Đầu văn bản".into(), "Không thấy số, ký hiệu văn bản (“Số: .../...”).".into(), false),
        Some(i) if !texts[i].contains('/') => {
            a.push("SO_KY_HIEU", Level::Hint, location(i, &texts[i]), "Số, ký hiệu nên có dạng “Số: 12/QĐ-UBND”.".into(), false)
        }
        Some(_) => {}
    }

    // Địa danh, ngày tháng.
    match (0..head).find(|&i| texts[i].contains(',') && parse_date_line(&texts[i]).is_some() || fold(&texts[i]).contains(", ngay ")) {
        None => a.push("DIA_DANH", Level::Warning, "Đầu văn bản".into(), "Không thấy địa danh, ngày tháng (“..., ngày ... tháng ... năm ...”).".into(), false),
        Some(i) => {
            if !text_runs(&styles, paras[i].p).iter().all(|(_, e, _)| e.italic) {
                a.target("DIA_DANH_ITALIC", i);
                a.push("DIA_DANH_ITALIC", Level::Error, location(i, &texts[i]), "Địa danh, ngày tháng phải in nghiêng.".into(), true);
            }
            if date_needs_padding(&texts[i]) {
                a.target("NGAY_SO_0", i);
                a.push("NGAY_SO_0", Level::Error, location(i, &texts[i]), "Ngày dưới 10 và tháng 1, 2 phải thêm số 0 phía trước; tháng 3–12 không thêm.".into(), true);
            }
        }
    }

    // Tên cơ quan ban hành: đoạn có chữ cuối cùng trước "Số:" trong ô đầu của bảng đầu.
    let first_cell: Vec<usize> = (0..paras.len()).filter(|&i| paras[i].cell == Some((0, 0, 0))).collect();
    if let Some(so) = first_cell.iter().position(|&i| texts[i].trim_start().starts_with("Số")) {
        if let Some(&i) = first_cell[..so].iter().rev().find(|&&i| !texts[i].trim().is_empty()) {
            let runs = text_runs(&styles, paras[i].p);
            let upper = texts[i].trim() == texts[i].trim().to_uppercase() || runs.iter().all(|(_, e, _)| e.caps);
            if !upper || !runs.iter().all(|(_, e, _)| e.bold) {
                a.target("CO_QUAN", i);
                a.push("CO_QUAN", Level::Error, location(i, &texts[i]), "Tên cơ quan ban hành phải in hoa, đậm.".into(), true);
            }
        }
    }

    // Nơi nhận.
    if let Some(i) = paras.iter().enumerate().position(|(i, _)| fold(&texts[i]).starts_with("noi nhan")) {
        let runs = text_runs(&styles, paras[i].p);
        if !runs.iter().all(|(_, e, _)| e.bold && e.italic && in_range(e.size, 12.0, 12.0)) {
            a.target("NOI_NHAN", i);
            a.push("NOI_NHAN", Level::Error, location(i, &texts[i]), "“Nơi nhận:” phải in nghiêng, đậm, cỡ 12.".into(), true);
        }
        let mut wrong = 0;
        for j in i + 1..paras.len().min(i + 15) {
            let t = texts[j].trim_start();
            if t.is_empty() {
                continue;
            }
            if !(t.starts_with('-') || t.starts_with('+') || t.starts_with('–')) || paras[j].cell != paras[i].cell {
                break;
            }
            if !text_runs(&styles, paras[j].p).iter().all(|(_, e, _)| in_range(e.size, 11.0, 11.0)) {
                wrong += 1;
                a.target("NOI_NHAN_LIST", j);
            }
        }
        if wrong > 0 {
            a.push("NOI_NHAN_LIST", Level::Warning, location(i, &texts[i]), format!("{wrong} dòng danh sách nơi nhận chưa đúng cỡ 11."), true);
        }
    }

    // Số trang.
    let headers = header_parts(pkg, &main, wx::REL_HEADER)?;
    let footers = header_parts(pkg, &main, wx::REL_FOOTER)?;
    let in_header = headers
        .iter()
        .filter_map(|h| pkg.xml_opt(h).ok().flatten())
        .any(|d| has_page_field(&d.root));
    let in_footer = footers
        .iter()
        .filter_map(|h| pkg.xml_opt(h).ok().flatten())
        .any(|d| has_page_field(&d.root));
    if !in_header && !in_footer {
        a.push("PAGE_NUMBER", Level::Warning, "Toàn văn bản".into(), "Chưa đánh số trang (NĐ30: giữa đầu trang, từ trang 2).".into(), true);
    } else {
        if !in_header {
            a.push("PAGE_NUMBER_POS", Level::Hint, "Chân trang".into(), "Số trang nên đặt ở giữa, đầu trang.".into(), false);
        }
        let last = body.child("sectPr");
        if last.is_some_and(|s| s.child("titlePg").is_none()) {
            a.push("PAGE_FIRST", Level::Warning, "Trang 1".into(), "Trang đầu không được hiện số trang.".into(), true);
        }
    }

    a.issues.sort_by_key(|i| i.level);
    Ok(a)
}

fn fmt_num(v: f64) -> String {
    let s = format!("{v}");
    s.replace('.', ",")
}

fn summarize(issues: &[Issue]) -> Summary {
    let count = |l: Level| issues.iter().filter(|i| i.level == l).count();
    let (errors, warnings, hints) = (count(Level::Error), count(Level::Warning), count(Level::Hint));
    let fixable = issues.iter().filter(|i| i.fixable).count();
    let text = if issues.is_empty() {
        "Đúng thể thức NĐ30: không phát hiện lỗi.".to_string()
    } else {
        format!("{errors} lỗi, {warnings} cảnh báo, {hints} gợi ý; sửa tự động được {fixable} mục.")
    };
    Summary {
        errors,
        warnings,
        hints,
        fixable,
        text,
    }
}

/// Kiểm tra một gói DOCX đã mở.
pub fn check_package(pkg: &Package, path: &Path) -> Result<CheckResult> {
    let analysis = analyze(pkg)?;
    let summary = summarize(&analysis.issues);
    Ok(CheckResult {
        path: path.to_path_buf(),
        issues: analysis.issues,
        summary,
    })
}

pub fn check(a: CheckArgs) -> Result<CheckResult> {
    if !crate::output::is_word(&a.path) {
        return Err(OfficeError::Invalid("Chỉ kiểm tra được file Word (.docx).".into()));
    }
    let pkg = Package::open(&a.path)?;
    check_package(&pkg, &a.path)
}

// ---------------------------------------------------------------- sửa

/// Đặt định dạng chữ trực tiếp cho run.
fn set_run_format(r: &mut Element, bold: Option<bool>, italic: Option<bool>, size: Option<f64>, underline: Option<bool>) {
    let rpr = wx::rpr_mut(r);
    let flag = |rpr: &mut Element, name: &str, cs: &str, on: bool| {
        let el = if on { Element::new(format!("w:{name}")) } else { wx::w_val(name, "0") };
        let el_cs = if on { Element::new(format!("w:{cs}")) } else { wx::w_val(cs, "0") };
        wx::set_ordered(rpr, el, wx::RPR_ORDER);
        wx::set_ordered(rpr, el_cs, wx::RPR_ORDER);
    };
    if let Some(on) = bold {
        flag(rpr, "b", "bCs", on);
    }
    if let Some(on) = italic {
        flag(rpr, "i", "iCs", on);
    }
    if let Some(pt) = size {
        let half = ((pt * 2.0).round() as i64).to_string();
        wx::set_ordered(rpr, wx::w_val("sz", half.clone()), wx::RPR_ORDER);
        wx::set_ordered(rpr, wx::w_val("szCs", half), wx::RPR_ORDER);
    }
    if let Some(on) = underline {
        wx::set_ordered(rpr, wx::w_val("u", if on { "single" } else { "none" }), wx::RPR_ORDER);
    }
}

fn set_tnr(r: &mut Element) {
    let rpr = wx::rpr_mut(r);
    wx::set_ordered(
        rpr,
        Element::new("w:rFonts")
            .with_attr("w:ascii", "Times New Roman")
            .with_attr("w:hAnsi", "Times New Roman")
            .with_attr("w:eastAsia", "Times New Roman")
            .with_attr("w:cs", "Times New Roman"),
        wx::RPR_ORDER,
    );
}

/// Thay chữ cả đoạn bằng `text`, đặt vào run có chữ đầu tiên (giữ định dạng của nó).
fn replace_paragraph_text(p: &mut Element, text: &str) {
    let mut first = true;
    wx::for_each_run_mut(p, &mut |r| {
        if wx::run_text(r).is_empty() {
            return;
        }
        if first {
            wx::set_run_text(r, text);
            first = false;
        } else {
            wx::set_run_text(r, "");
        }
    });
}

fn uppercase_runs(p: &mut Element) {
    wx::for_each_run_mut(p, &mut |r| {
        let t = wx::run_text(r);
        if !t.is_empty() && t != t.to_uppercase() {
            wx::set_run_text(r, &t.to_uppercase());
        }
    });
}

fn set_spacing(p: &mut Element, line: Option<i64>, after: Option<i64>) {
    let ppr = wx::ppr_mut(p);
    let mut spacing = ppr.child("spacing").cloned().unwrap_or_else(|| Element::new("w:spacing"));
    if let Some(line) = line {
        spacing.set_attr("w:line", line.to_string());
        spacing.set_attr("w:lineRule", "auto");
    }
    if let Some(after) = after {
        spacing.set_attr("w:after", after.to_string());
        spacing.remove_attr("w:afterAutospacing");
    }
    wx::set_ordered(ppr, spacing, wx::PPR_ORDER);
}

/// Sửa các mã `codes` trên gói; trả danh sách mã đã sửa.
pub fn fix_package(pkg: &mut Package, codes: Option<&[String]>) -> Result<Vec<&'static str>> {
    let analysis = analyze(pkg)?;
    let wanted = |code: &str| codes.is_none_or(|c| c.is_empty() || c.iter().any(|x| x == code));
    let present: BTreeSet<&'static str> = analysis
        .issues
        .iter()
        .filter(|i| i.fixable && wanted(i.code))
        .map(|i| i.code)
        .collect();
    if present.is_empty() {
        return Ok(Vec::new());
    }
    let main = pkg.main_part()?;

    // (1) Bảng mã cũ → Unicode trước, để các bước sau làm trên chữ đúng.
    if present.contains("LEGACY_ENCODING") {
        if let Some(from) = analysis.legacy {
            crate::word::convert_encoding(
                pkg,
                &EncodingOptions {
                    from,
                    to: VnEncoding::Unicode,
                    change_font: true,
                    unicode_font: "Times New Roman".into(),
                },
            )?;
        }
    }
    // Đổi bảng mã có thể làm đổi chữ; tính lại đoạn cần sửa.
    let analysis = if present.contains("LEGACY_ENCODING") { analyze(pkg)? } else { analysis };
    let styles = StyleSheet::load(pkg, &main)?;
    let targets = analysis.targets;
    let has = |code: &str| present.contains(code);

    let mut doc: Document = pkg.xml(&main)?;
    // Đoạn theo đúng thứ tự `collect_paras` (cùng cách duyệt với `wx::for_each_paragraph_mut`).
    let originals: Vec<Element> = doc
        .root
        .child("body")
        .map(|b| collect_paras(b).into_iter().map(|r| r.p.clone()).collect())
        .unwrap_or_default();
    let mut index = 0usize;
    let body = doc
        .root
        .child_mut("body")
        .ok_or_else(|| OfficeError::Invalid("Văn bản không có phần thân.".into()))?;
    let in_target = |code: &str, i: usize| has(code) && targets.get(code).is_some_and(|s| s.contains(&i));
    wx::for_each_paragraph_mut(body, &mut |p| {
        let i = index;
        index += 1;
        let original = originals.get(i);
        if has("FONT") {
            wx::for_each_run_mut(p, &mut set_tnr);
        }
        if in_target("BODY_SIZE", i) {
            wx::for_each_run_mut(p, &mut |r| {
                let size = original.map_or(14.0, |o| styles.run(o, r).size);
                if !in_range(size, 13.0, 14.0) {
                    set_run_format(r, None, None, Some(14.0), None);
                }
            });
        }
        if in_target("LINE_SPACING", i) {
            let line = original.and_then(|o| styles.paragraph(o).line).map_or(276, |(l, _)| l.clamp(240, 360));
            set_spacing(p, Some(line), None);
        }
        if in_target("PARA_SPACING", i) {
            set_spacing(p, None, Some(120));
        }
        if in_target("QUOC_HIEU_FORMAT", i) {
            uppercase_runs(p);
            let size = original
                .and_then(|o| text_runs(&styles, o).first().map(|(_, e, _)| e.size))
                .filter(|s| in_range(*s, 12.0, 13.0));
            wx::for_each_run_mut(p, &mut |r| set_run_format(r, Some(true), None, Some(size.unwrap_or(13.0)), None));
        }
        if in_target("TIEU_NGU_FORMAT", i) {
            replace_paragraph_text(p, TIEU_NGU);
            wx::for_each_run_mut(p, &mut |r| {
                let size = original.map_or(13.0, |o| styles.run(o, r).size);
                let size = if in_range(size, 13.0, 14.0) { size } else { 13.0 };
                set_run_format(r, Some(true), None, Some(size), None);
            });
        }
        if in_target("TIEU_NGU_LINE", i) {
            wx::for_each_run_mut(p, &mut |r| set_run_format(r, None, None, None, Some(true)));
        }
        if in_target("NGAY_SO_0", i) {
            if let Some(text) = pad_date_text(&wx::para_text(p)) {
                replace_paragraph_text(p, &text);
            }
        }
        if in_target("DIA_DANH_ITALIC", i) {
            wx::for_each_run_mut(p, &mut |r| set_run_format(r, None, Some(true), None, None));
        }
        if in_target("CO_QUAN", i) {
            uppercase_runs(p);
            wx::for_each_run_mut(p, &mut |r| set_run_format(r, Some(true), None, None, None));
        }
        if in_target("NOI_NHAN", i) {
            wx::for_each_run_mut(p, &mut |r| set_run_format(r, Some(true), Some(true), Some(12.0), None));
        }
        if in_target("NOI_NHAN_LIST", i) {
            wx::for_each_run_mut(p, &mut |r| set_run_format(r, None, None, Some(11.0), None));
        }
    });

    // Khổ giấy, lề, trang đầu không số.
    let mut sections: Vec<&mut Element> = Vec::new();
    fn collect_sect<'a>(e: &'a mut Element, out: &mut Vec<&'a mut Element>) {
        for child in e.elements_mut() {
            if child.local() == "sectPr" {
                out.push(child);
            } else {
                collect_sect(child, out);
            }
        }
    }
    collect_sect(body, &mut sections);
    let last = sections.len().saturating_sub(1);
    for (k, sect) in sections.into_iter().enumerate() {
        let size = sect.child("pgSz");
        let w: i64 = size.and_then(|s| s.attr("w:w")).and_then(|v| v.parse().ok()).unwrap_or(A4.0);
        let h: i64 = size.and_then(|s| s.attr("w:h")).and_then(|v| v.parse().ok()).unwrap_or(A4.1);
        let landscape = w > h;
        if has("PAGE_SIZE") {
            let pg = sect.child_or_insert_ordered("pgSz", SECT_ORDER);
            let (nw, nh) = if landscape { (A4.1, A4.0) } else { A4 };
            pg.set_attr("w:w", nw.to_string());
            pg.set_attr("w:h", nh.to_string());
            pg.remove_attr("w:code");
        }
        if has("MARGIN") && !landscape {
            let mar = sect.child_or_insert_ordered("pgMar", SECT_ORDER);
            for (_, attr, lo, hi, standard) in MARGINS {
                let v: f64 = mar.attr(attr).and_then(|v| v.parse::<f64>().ok()).map_or(0.0, f64::abs);
                if !in_range(v / TWIPS_PER_CM, lo, hi) {
                    mar.set_attr(attr, standard.to_string());
                }
            }
        }
        if has("PAGE_FIRST") && k == last && sect.child("titlePg").is_none() {
            sect.insert_ordered(Element::new("w:titlePg"), SECT_ORDER);
        }
    }
    pkg.set_xml(&main, &doc);

    if has("FONT") {
        tnr_styles(pkg, &main)?;
    }
    if has("PAGE_NUMBER") {
        crate::word::page_numbers(
            pkg,
            &WordPageNumberOptions {
                position: PagePosition::TopCenter,
                format: WordPageFormat::Arabic,
                start_number: 1,
                skip_pages: 0,
                font: "Times New Roman".into(),
                font_size: 14.0,
                distance_cm: 1.0,
                different_first: true,
                different_odd_even: false,
                link_previous: true,
            },
        )?;
    }
    Ok(present.into_iter().collect())
}

/// Phông Times New Roman cho mặc định tài liệu và mọi style.
fn tnr_styles(pkg: &mut Package, main: &str) -> Result<()> {
    let Some(rel) = pkg.relationships(main)?.into_iter().find(|r| r.rel_type == wx::REL_STYLES) else {
        return Ok(());
    };
    pkg.edit_xml(&rel.target, |doc| {
        doc.root.walk_mut(&mut |e| {
            if e.local() == "rFonts" {
                for key in ["w:ascii", "w:hAnsi", "w:cs", "w:eastAsia"] {
                    e.set_attr(key, "Times New Roman");
                }
                e.attrs.retain(|(k, _)| !k.ends_with("Theme"));
            }
        });
        Ok(())
    })
}

pub fn fix(a: FixArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    let total = a.paths.len();
    let mut reports = Vec::with_capacity(total);
    for (i, path) in a.paths.iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        (ctx.progress)(i, total);
        let report = match fix_one(path, a.codes.as_deref(), a.output) {
            Ok((output, message)) => FileReport {
                input: path.clone(),
                output,
                ok: true,
                message,
            },
            Err(error) => FileReport {
                input: path.clone(),
                output: None,
                ok: false,
                message: error.to_string(),
            },
        };
        reports.push(report);
    }
    (ctx.progress)(reports.len(), total);
    Ok(reports)
}

fn fix_one(path: &Path, codes: Option<&[String]>, output: OutputMode) -> Result<(Option<PathBuf>, String)> {
    if !crate::output::is_word(path) {
        return Err(OfficeError::Invalid("Chỉ sửa được file Word (.docx).".into()));
    }
    let mut pkg = Package::open(path)?;
    let fixed = fix_package(&mut pkg, codes)?;
    if fixed.is_empty() {
        return Ok((None, "Không có lỗi nào sửa tự động được.".into()));
    }
    let target = match output {
        OutputMode::Overwrite => path.to_path_buf(),
        OutputMode::NewFile => {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("docx").to_string();
            crate::output::new_file_path(path, &ext)
        }
    };
    pkg.save_to(&target)?;
    let after = analyze(&pkg)?;
    let left = summarize(&after.issues);
    let labels: Vec<&str> = fixed.iter().map(|code| issue_label(code)).collect();
    let message = format!("Đã sửa {} mục: {}. Còn lại: {}", fixed.len(), labels.join(", "), left.text);
    Ok((Some(target), message))
}

/// Tên dễ hiểu của từng mã lỗi, dùng trong thông điệp cho người dùng.
pub fn issue_label(code: &str) -> &'static str {
    match code {
        "PAGE_SIZE" => "khổ giấy A4",
        "MARGIN" => "lề trang",
        "FONT" => "phông Times New Roman",
        "LEGACY_ENCODING" => "chữ mã cũ sang Unicode",
        "BODY_SIZE" => "cỡ chữ nội dung",
        "LINE_SPACING" => "giãn dòng",
        "PARA_SPACING" => "cách đoạn",
        "QUOC_HIEU_FORMAT" => "định dạng Quốc hiệu",
        "TIEU_NGU_FORMAT" => "định dạng Tiêu ngữ",
        "TIEU_NGU_LINE" => "đường kẻ dưới Tiêu ngữ",
        "DIA_DANH_ITALIC" => "địa danh, ngày tháng in nghiêng",
        "CO_QUAN" => "tên cơ quan in hoa, đậm",
        "NOI_NHAN" => "định dạng “Nơi nhận”",
        "NOI_NHAN_LIST" => "cỡ chữ danh sách nơi nhận",
        "PAGE_NUMBER" => "số trang giữa đầu trang",
        "PAGE_FIRST" => "ẩn số trang ở trang đầu",
        "DATE_ZERO" => "số 0 trong ngày tháng",
        _ => "mục khác",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::templates::{self, TemplateValues};

    #[test]
    fn date_padding_follows_nd30() {
        assert!(date_needs_padding("Hà Nội, ngày 5 tháng 2 năm 2026"));
        assert!(!date_needs_padding("Hà Nội, ngày 05 tháng 02 năm 2026"));
        assert!(date_needs_padding("Hà Nội, ngày 15 tháng 03 năm 2026"));
        assert_eq!(
            pad_date_text("Hà Nội, ngày 5 tháng 2 năm 2026").unwrap(),
            "Hà Nội, ngày 05 tháng 02 năm 2026"
        );
        assert_eq!(pad_date_text("Huế, ngày 15 tháng 03 năm 2026").unwrap(), "Huế, ngày 15 tháng 3 năm 2026");
    }

    #[test]
    fn generated_templates_have_no_errors() {
        let values = TemplateValues {
            co_quan_ban_hanh: "Sở Tài chính".into(),
            viet_tat_co_quan: "STC".into(),
            so: "15".into(),
            dia_danh: "Hà Giang".into(),
            ngay: "05/02/2026".into(),
            ..TemplateValues::default()
        };
        for t in templates::list() {
            let pkg = templates::build(t.id, &values).unwrap();
            let result = check_package(&pkg, Path::new("x.docx")).unwrap();
            let errors: Vec<_> = result.issues.iter().filter(|i| i.level == Level::Error).collect();
            assert!(errors.is_empty(), "{}: {errors:?}", t.id);
        }
    }
}
