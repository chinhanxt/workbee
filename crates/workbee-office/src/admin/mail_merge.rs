//! Trộn thư: danh sách trong Excel/CSV + mẫu Word → mỗi dòng một file hoặc một file gộp.
//!
//! Mẫu nhận ba kiểu trường: `«Tên cột»`, `{{Tên cột}}` và trường MERGEFIELD thật của Word (cả
//! `w:fldSimple` lẫn trường phức hợp `w:fldChar`). Trường bị Word chia qua nhiều run vẫn nhận ra.
//! Bộ lọc: `{{Số tiền|chu}}` đọc số thành chữ, `{{Ngày|ngay}}` viết "ngày 05 tháng 02 năm 2025",
//! `{{Tên|hoa}}` / `{{Tên|thuong}}` đổi chữ hoa/thường.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::tools::ToolContext;
use crate::xml::{Document, Element, Node};

use super::table::{self, Cell, Table};
use super::wx;

/// Số dòng xem trước trả về giao diện.
const PREVIEW_ROWS: usize = 20;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectArgs {
    pub data: PathBuf,
    #[serde(default)]
    pub sheet: Option<String>,
    #[serde(default)]
    pub header_row: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectResult {
    pub sheets: Vec<String>,
    pub sheet: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldsArgs {
    pub template: PathBuf,
    /// Cột dữ liệu để đánh dấu trường nào có cột tương ứng.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldInfo {
    pub name: String,
    pub filter: Option<String>,
    /// `None` khi không gửi danh sách cột.
    pub matched: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldsResult {
    pub fields: Vec<FieldInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Mỗi dòng một file.
    #[default]
    Files,
    /// Một file gộp, mỗi bản ghi bắt đầu trang mới.
    Single,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunArgs {
    pub data: PathBuf,
    #[serde(default)]
    pub sheet: Option<String>,
    #[serde(default)]
    pub header_row: Option<usize>,
    pub template: PathBuf,
    #[serde(default)]
    pub mode: Mode,
    pub out_dir: PathBuf,
    /// Mẫu tên file, ví dụ "{{STT}} - {{Họ tên}}"; rỗng = "<tên mẫu>-<số>".
    #[serde(default)]
    pub file_name_pattern: String,
    /// "" = mọi dòng; "2-15", "1,3,5" (đánh số bản ghi từ 1).
    #[serde(default)]
    pub rows: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub outputs: Vec<PathBuf>,
    pub count: usize,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------- tên trường

/// Khoá so khớp tên trường với tên cột: thường hoá, `_` thành cách, gộp khoảng trắng.
pub fn field_key(name: &str) -> String {
    name.trim()
        .trim_matches('"')
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Tách "Tên cột|bộ lọc".
fn split_filter(spec: &str) -> (String, Option<String>) {
    match spec.split_once('|') {
        Some((name, filter)) => (name.trim().to_string(), Some(filter.trim().to_lowercase()).filter(|f| !f.is_empty())),
        None => (spec.trim().to_string(), None),
    }
}

/// Mã trường MERGEFIELD → (tên, bộ lọc từ switch `\* Upper/Lower`).
fn parse_mergefield(instr: &str) -> Option<(String, Option<String>)> {
    let rest = instr.trim_start();
    let upper = rest.to_uppercase();
    if !upper.starts_with("MERGEFIELD") {
        return None;
    }
    let rest = rest["MERGEFIELD".len()..].trim_start();
    let name = if let Some(stripped) = rest.strip_prefix('"') {
        stripped.split('"').next().unwrap_or_default().to_string()
    } else {
        rest.split_whitespace().next().unwrap_or_default().to_string()
    };
    if name.is_empty() {
        return None;
    }
    let switches = rest.to_lowercase();
    let filter = if switches.contains("\\* upper") {
        Some("hoa".to_string())
    } else if switches.contains("\\* lower") {
        Some("thuong".to_string())
    } else {
        None
    };
    let (name, from_name) = split_filter(&name);
    Some((name, from_name.or(filter)))
}

// ---------------------------------------------------------------- giá trị

/// Số kiểu Việt Nam: chấm ngăn hàng nghìn, phẩy thập phân ("1500000.5" → "1.500.000,5").
pub fn group_thousands(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let value: f64 = raw.replace(',', ".").parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    let negative = value < 0.0;
    let text = format!("{}", value.abs());
    let (int_part, frac_part) = text.split_once('.').map_or((text.as_str(), ""), |(i, f)| (i, f));
    let mut grouped = String::new();
    for (i, ch) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    if !frac_part.is_empty() {
        grouped.push(',');
        grouped.push_str(frac_part);
    }
    Some(if negative { format!("-{grouped}") } else { grouped })
}

/// Tra giá trị cho trường của một bản ghi, áp bộ lọc; ghi cảnh báo khi thiếu cột hoặc lọc lỗi.
struct Record<'a> {
    columns: &'a HashMap<String, usize>,
    row: &'a [Cell],
    warnings: &'a mut BTreeSet<String>,
}

impl Record<'_> {
    fn value(&mut self, name: &str, filter: Option<&str>) -> String {
        let Some(&index) = self.columns.get(&field_key(name)) else {
            self.warnings.insert(format!("Trường “{name}” không có cột tương ứng trong dữ liệu (để trống)."));
            return String::new();
        };
        let cell = self.row.get(index).cloned().unwrap_or_default();
        match filter {
            None => cell.display,
            Some("hoa") => cell.display.to_uppercase(),
            Some("thuong") => cell.display.to_lowercase(),
            Some("chu") => {
                if cell.raw.trim().is_empty() {
                    return String::new();
                }
                crate::vn::number_to_words(&cell.raw, crate::vn::NumberWords { currency: true, chan: false })
                    .unwrap_or_else(|_| {
                        self.warnings.insert(format!("“{}” ở trường {name} không phải số, giữ nguyên.", cell.display));
                        cell.display.clone()
                    })
            }
            Some("ngay") => {
                let source = match cell.date {
                    Some((y, m, d)) => format!("{d:02}/{m:02}/{y}"),
                    None => cell.display.clone(),
                };
                if source.trim().is_empty() {
                    return String::new();
                }
                crate::vn::date_text(&source).unwrap_or_else(|_| {
                    self.warnings.insert(format!("“{}” ở trường {name} không phải ngày, giữ nguyên.", cell.display));
                    cell.display.clone()
                })
            }
            Some("so") => match group_thousands(&cell.raw) {
                Some(text) => text,
                None => {
                    self.warnings.insert(format!("“{}” ở trường {name} không phải số, giữ nguyên.", cell.display));
                    cell.display
                }
            },
            Some(other) => {
                self.warnings.insert(format!("Bộ lọc “{other}” không hỗ trợ (dùng so, chu, ngay, hoa, thuong)."));
                cell.display
            }
        }
    }
}

// ---------------------------------------------------------------- tìm và thay trường

/// Run có thể viết lại chữ an toàn (chỉ chứa định dạng và chữ).
fn plain_run(r: &Element) -> bool {
    r.elements().all(|e| {
        matches!(
            e.local(),
            "rPr" | "t" | "tab" | "br" | "cr" | "lastRenderedPageBreak" | "softHyphen" | "noBreakHyphen"
        ) && !(e.local() == "br" && e.attr("w:type").is_some_and(|t| t != "textWrapping"))
    })
}

/// Vị trí chỗ đặt trường trong chuỗi: (bắt đầu, kết thúc, nội dung bên trong) theo byte.
fn find_placeholders(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < text.len() {
        let rest = &text[pos..];
        let next_guillemet = rest.find('«').map(|i| (i, "«", "»"));
        let next_brace = rest.find("{{").map(|i| (i, "{{", "}}"));
        let next = match (next_guillemet, next_brace) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (a, b) => a.or(b),
        };
        let Some((offset, open, close)) = next else {
            break;
        };
        let start = pos + offset;
        let inner_start = start + open.len();
        match text[inner_start..].find(close) {
            Some(len) if !text[inner_start..inner_start + len].contains(['\n', '«', '{']) && len > 0 => {
                let end = inner_start + len + close.len();
                out.push((start, end, text[inner_start..inner_start + len].to_string()));
                pos = end;
            }
            _ => pos = inner_start,
        }
    }
    out
}

/// Thay `«...»`/`{{...}}` trong một đoạn, kể cả khi bị chia qua nhiều run. Giá trị mang định dạng
/// của run chứa ký tự mở trường.
fn replace_placeholders(p: &mut Element, lookup: &mut dyn FnMut(&str, Option<&str>) -> String) -> usize {
    let mut texts: Vec<Option<String>> = Vec::new();
    wx::for_each_run_mut(p, &mut |r| {
        texts.push(plain_run(r).then(|| wx::run_text(r)));
    });
    // WHY \u{0}: run không viết lại được (hình, trường) chặn giữa, trường không được nối qua nó.
    let joined: String = texts.iter().map(|t| t.as_deref().unwrap_or("\u{0}")).collect();
    let matches = find_placeholders(&joined);
    if matches.is_empty() {
        return 0;
    }
    let values: Vec<String> = matches
        .iter()
        .map(|(_, _, inner)| {
            let (name, filter) = split_filter(inner);
            lookup(&name, filter.as_deref())
        })
        .collect();
    let mut new_texts: Vec<Option<String>> = Vec::with_capacity(texts.len());
    let mut offset = 0usize;
    for t in &texts {
        let piece = t.as_deref().unwrap_or("\u{0}");
        let (start, end) = (offset, offset + piece.len());
        offset = end;
        if t.is_none() {
            new_texts.push(None);
            continue;
        }
        let mut out = String::new();
        let mut cursor = start;
        for (k, (ms, me, _)) in matches.iter().enumerate() {
            if *me <= start || *ms >= end {
                continue;
            }
            if *ms >= cursor {
                out.push_str(&joined[cursor..*ms]);
            }
            if *ms >= start {
                out.push_str(&values[k]);
            }
            cursor = (*me).min(end).max(cursor);
        }
        if cursor < end {
            out.push_str(&joined[cursor..end]);
        }
        new_texts.push(if out == piece { None } else { Some(out) });
    }
    let mut index = 0;
    wx::for_each_run_mut(p, &mut |r| {
        if let Some(Some(text)) = new_texts.get(index) {
            wx::set_run_text(r, text);
        }
        index += 1;
    });
    matches.len()
}

fn run_with(rpr: Option<&Element>, text: &str) -> Element {
    let mut r = Element::new("w:r");
    if let Some(rpr) = rpr {
        r.children.push(Node::Element(rpr.clone()));
    }
    wx::set_run_text(&mut r, text);
    r
}

fn fld_char(r: &Element) -> Option<&str> {
    r.child("fldChar").and_then(|f| f.attr("w:fldCharType"))
}

/// Thay trường MERGEFIELD (đơn giản và phức hợp) trong danh sách con của một phần tử.
fn replace_fields(e: &mut Element, lookup: &mut dyn FnMut(&str, Option<&str>) -> String) -> usize {
    let mut count = 0;
    // (1) fldSimple ở mọi cấp.
    let mut i = 0;
    while i < e.children.len() {
        let simple = match &e.children[i] {
            Node::Element(c) if c.local() == "fldSimple" => c.attr("w:instr").and_then(parse_mergefield).map(|f| (f, c.descendants("rPr").first().map(|r| (*r).clone()))),
            _ => None,
        };
        if let Some(((name, filter), rpr)) = simple {
            let value = lookup(&name, filter.as_deref());
            e.children[i] = Node::Element(run_with(rpr.as_ref(), &value));
            count += 1;
        } else if let Node::Element(child) = &mut e.children[i] {
            if !matches!(child.local(), "drawing" | "pict") {
                count += replace_fields(child, lookup);
            }
        }
        i += 1;
    }
    // (2) Trường phức hợp nằm trọn trong danh sách con này.
    let mut i = 0;
    while i < e.children.len() {
        let is_begin = matches!(&e.children[i], Node::Element(r) if r.local() == "r" && fld_char(r) == Some("begin"));
        if !is_begin {
            i += 1;
            continue;
        }
        let mut depth = 0;
        let mut instr = String::new();
        let mut separate = None;
        let mut end = None;
        for (j, node) in e.children.iter().enumerate().skip(i) {
            let Node::Element(r) = node else { continue };
            if r.local() != "r" {
                continue;
            }
            match fld_char(r) {
                Some("begin") => depth += 1,
                Some("separate") if depth == 1 => separate = Some(j),
                Some("end") => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                _ => {}
            }
            if depth == 1 && separate.is_none() {
                for t in r.children_named("instrText") {
                    instr.push_str(&t.text());
                }
            }
        }
        let (Some(end), Some((name, filter))) = (end, parse_mergefield(&instr)) else {
            i += 1;
            continue;
        };
        // Định dạng: run kết quả đầu tiên có chữ, không có thì run mở trường.
        let rpr = separate
            .and_then(|s| {
                e.children[s + 1..end].iter().find_map(|n| match n {
                    Node::Element(r) if r.local() == "r" && r.child("t").is_some() => r.child("rPr").cloned(),
                    _ => None,
                })
            })
            .or_else(|| match &e.children[i] {
                Node::Element(r) => r.child("rPr").cloned(),
                _ => None,
            });
        let value = lookup(&name, filter.as_deref());
        e.children.splice(i..=end, [Node::Element(run_with(rpr.as_ref(), &value))]);
        count += 1;
        i += 1;
    }
    count
}

/// Trộn một part (thân văn bản, header, footer): trường MERGEFIELD rồi chỗ đặt dạng chữ.
fn merge_part(root: &mut Element, lookup: &mut dyn FnMut(&str, Option<&str>) -> String) -> usize {
    let mut count = replace_fields(root, lookup);
    wx::for_each_paragraph_mut(root, &mut |p| {
        count += replace_placeholders(p, lookup);
    });
    count
}

/// Liệt kê trường trong một part (không sửa).
fn collect_fields(root: &Element, out: &mut Vec<(String, Option<String>)>) {
    root.walk(&mut |e| {
        if e.local() == "fldSimple" {
            if let Some(f) = e.attr("w:instr").and_then(parse_mergefield) {
                out.push(f);
            }
        }
    });
    let mut instr = String::new();
    root.walk(&mut |e| match e.local() {
        "fldChar" if e.attr("w:fldCharType") == Some("begin") => instr.clear(),
        "instrText" => instr.push_str(&e.text()),
        "fldChar" if e.attr("w:fldCharType") == Some("separate") => {
            if let Some(f) = parse_mergefield(&instr) {
                out.push(f);
            }
            instr.clear();
        }
        _ => {}
    });
    for p in wx::paragraphs(root) {
        let joined: String = wx::runs(p)
            .iter()
            .map(|r| if plain_run(r) { wx::run_text(r) } else { "\u{0}".into() })
            .collect();
        for (_, _, inner) in find_placeholders(&joined) {
            out.push(split_filter(&inner));
        }
    }
}

// ---------------------------------------------------------------- mẫu

/// Các part chứa trường: thân văn bản, header, footer.
fn merge_parts(pkg: &Package, main: &str) -> Result<Vec<String>> {
    let mut parts = vec![main.to_string()];
    for r in pkg.relationships(main)? {
        if r.rel_type == wx::REL_HEADER || r.rel_type == wx::REL_FOOTER {
            parts.push(r.target);
        }
    }
    Ok(parts)
}

/// Mở mẫu và chuẩn bị cho trộn: bỏ liên kết nguồn dữ liệu của Word, đưa mẫu .dotx về .docx.
fn open_template(path: &Path) -> Result<(Package, String, &'static str)> {
    if !crate::output::is_word(path) {
        return Err(OfficeError::Invalid("Mẫu trộn thư phải là file Word (.docx/.dotx).".into()));
    }
    let mut pkg = Package::open(path)?;
    let main = pkg.main_part()?;
    let ct = pkg.content_type(&main)?.unwrap_or_default();
    let ext = match ct.as_str() {
        wx::CT_TEMPLATE => {
            pkg.set_content_type(&main, wx::CT_DOCUMENT)?;
            "docx"
        }
        wx::CT_TEMPLATE_MACRO => {
            pkg.set_content_type(&main, wx::CT_DOCUMENT_MACRO)?;
            "docm"
        }
        wx::CT_DOCUMENT_MACRO => "docm",
        _ => "docx",
    };
    // WHY: giữ w:mailMerge thì Word mở file kết quả sẽ hỏi lại nguồn dữ liệu (thường không còn).
    if let Some(rel) = pkg.relationships(&main)?.into_iter().find(|r| r.rel_type == wx::REL_SETTINGS) {
        if pkg.has(&rel.target) {
            pkg.edit_xml(&rel.target, |doc| {
                doc.root.remove_children(&["mailMerge"]);
                Ok(())
            })?;
        }
    }
    Ok((pkg, main, ext))
}

/// Trộn một bản ghi vào bản sao của mẫu (mọi part chứa trường).
fn merge_record(pkg: &mut Package, parts: &[String], record: &mut Record<'_>) -> Result<()> {
    for part in parts {
        if !pkg.has(part) {
            continue;
        }
        let mut doc = pkg.xml(part)?;
        merge_part(&mut doc.root, &mut |name, filter| record.value(name, filter));
        pkg.set_xml(part, &doc);
    }
    Ok(())
}

// ---------------------------------------------------------------- công cụ

pub fn inspect(a: InspectArgs) -> Result<InspectResult> {
    let t = table::read(&a.data, a.sheet.as_deref(), a.header_row.unwrap_or(1))?;
    Ok(InspectResult {
        rows: t.rows.iter().take(PREVIEW_ROWS).map(|r| r.iter().map(|c| c.display.clone()).collect()).collect(),
        total: t.rows.len(),
        sheets: t.sheets,
        sheet: t.sheet,
        columns: t.columns,
    })
}

pub fn fields(a: FieldsArgs) -> Result<FieldsResult> {
    let (pkg, main, _) = open_template(&a.template)?;
    let mut found = Vec::new();
    for part in merge_parts(&pkg, &main)? {
        if let Some(doc) = pkg.xml_opt(&part)? {
            collect_fields(&doc.root, &mut found);
        }
    }
    let keys: Option<BTreeSet<String>> = a.columns.map(|c| c.iter().map(|x| field_key(x)).collect());
    let mut seen = BTreeSet::new();
    let fields = found
        .into_iter()
        .filter(|(name, filter)| seen.insert((field_key(name), filter.clone())))
        .map(|(name, filter)| FieldInfo {
            matched: keys.as_ref().map(|k| k.contains(&field_key(&name))),
            name,
            filter,
        })
        .collect();
    Ok(FieldsResult { fields })
}

/// Bỏ ký tự cấm trong tên file của Windows/macOS/Linux, cắt ngắn.
pub fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '_' } else { c })
        .collect();
    let trimmed: String = cleaned.trim().trim_matches('.').trim().chars().take(120).collect();
    trimmed.trim().to_string()
}

/// Đường dẫn chưa dùng trong `dir`: `tên.đuôi`, `tên (1).đuôi`...
fn unique_path(dir: &Path, stem: &str, ext: &str, taken: &BTreeSet<PathBuf>) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() && !taken.contains(&first) {
        return first;
    }
    (1..100_000)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists() && !taken.contains(p))
        .unwrap_or(first)
}

/// Chọn bản ghi: rỗng = tất cả; "2-15", "1,3,5" (từ 1).
fn select_rows(spec: Option<&str>, total: usize) -> Result<Vec<usize>> {
    let spec = spec.map(str::trim).unwrap_or_default();
    if spec.is_empty() {
        return Ok((0..total).collect());
    }
    let list = crate::word::parse_page_list(spec)
        .map_err(|_| OfficeError::Invalid(format!("Danh sách dòng “{spec}” không hợp lệ (ví dụ: 2-15 hoặc 1,3,5).")))?;
    let rows: Vec<usize> = list.into_iter().filter(|&n| n >= 1 && (n as usize) <= total).map(|n| n as usize - 1).collect();
    if rows.is_empty() {
        return Err(OfficeError::Invalid(format!("Không có dòng nào trong “{spec}” (dữ liệu có {total} dòng).")));
    }
    Ok(rows)
}

pub fn run(a: RunArgs, ctx: &mut ToolContext<'_>) -> Result<RunResult> {
    let data: Table = table::read(&a.data, a.sheet.as_deref(), a.header_row.unwrap_or(1))?;
    if data.rows.is_empty() {
        return Err(OfficeError::Invalid("Dữ liệu không có dòng nào để trộn.".into()));
    }
    let selected = select_rows(a.rows.as_deref(), data.rows.len())?;
    let (template, main, ext) = open_template(&a.template)?;
    std::fs::create_dir_all(&a.out_dir).map_err(|e| OfficeError::io(&a.out_dir, e))?;
    let columns: HashMap<String, usize> = data.columns.iter().enumerate().map(|(i, c)| (field_key(c), i)).collect();
    let parts = merge_parts(&template, &main)?;
    let stem = a
        .template
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "tron-thu".into());
    let mut warnings = BTreeSet::new();
    let total = selected.len();
    let mut outputs = Vec::new();
    match a.mode {
        Mode::Files => {
            let mut taken = BTreeSet::new();
            for (k, &row_index) in selected.iter().enumerate() {
                if (ctx.cancelled)() {
                    warnings.insert(format!("Đã dừng sau {k}/{total} bản ghi."));
                    break;
                }
                (ctx.progress)(k, total);
                let row = &data.rows[row_index];
                let mut pkg = template.clone();
                let mut record = Record {
                    columns: &columns,
                    row,
                    warnings: &mut warnings,
                };
                merge_record(&mut pkg, &parts, &mut record)?;
                let name = file_name(&a.file_name_pattern, &stem, row_index + 1, &mut record);
                let path = unique_path(&a.out_dir, &name, ext, &taken);
                pkg.save_to(&path)?;
                taken.insert(path.clone());
                outputs.push(path);
            }
        }
        Mode::Single => {
            let mut pkg = template.clone();
            let mut records = Vec::with_capacity(total);
            for (k, &row_index) in selected.iter().enumerate() {
                if (ctx.cancelled)() {
                    warnings.insert(format!("Đã dừng sau {k}/{total} bản ghi."));
                    break;
                }
                (ctx.progress)(k, total);
                records.push(row_index);
            }
            combine(&mut pkg, &template, &main, &data, &columns, &records, &mut warnings)?;
            let path = unique_path(&a.out_dir, &format!("{stem}-tron"), ext, &BTreeSet::new());
            pkg.save_to(&path)?;
            outputs.push(path);
        }
    }
    (ctx.progress)(total, total);
    let count = match a.mode {
        Mode::Files => outputs.len(),
        Mode::Single => total,
    };
    Ok(RunResult {
        outputs,
        count,
        warnings: warnings.into_iter().take(20).collect(),
    })
}

/// Tên file của một bản ghi theo mẫu tên.
fn file_name(pattern: &str, stem: &str, number: usize, record: &mut Record<'_>) -> String {
    let fallback = format!("{stem}-{number}");
    if pattern.trim().is_empty() {
        return fallback;
    }
    let mut text = pattern.to_string();
    for (start, end, inner) in find_placeholders(pattern).into_iter().rev() {
        let (name, filter) = split_filter(&inner);
        let value = record.value(&name, filter.as_deref());
        text.replace_range(start..end, &value);
    }
    let name = sanitize_file_name(&text);
    if name.is_empty() {
        fallback
    } else {
        name
    }
}

// ---------------------------------------------------------------- file gộp

const SECT_ORDER: &[&str] = &[
    "headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar",
    "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote",
    "titlePg", "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange",
];

/// Ghép mọi bản ghi vào một văn bản: mỗi bản ghi một section bắt đầu trang mới, header/footer
/// của từng bản ghi là bản sao riêng để trường trong header cũng đúng theo bản ghi.
fn combine(
    out: &mut Package,
    template: &Package,
    main: &str,
    data: &Table,
    columns: &HashMap<String, usize>,
    records: &[usize],
    warnings: &mut BTreeSet<String>,
) -> Result<()> {
    let tpl_doc: Document = template.xml(main)?;
    let hf: Vec<(String, String, bool)> = template
        .relationships(main)?
        .into_iter()
        .filter(|r| r.rel_type == wx::REL_HEADER || r.rel_type == wx::REL_FOOTER)
        .map(|r| (r.id, r.target, r.rel_type == wx::REL_HEADER))
        .collect();
    let mut new_body = Element::new("w:body");
    let mut doc_pr_id = 1000u32;
    let last = records.len().saturating_sub(1);
    for (k, &row_index) in records.iter().enumerate() {
        let mut record = Record {
            columns,
            row: &data.rows[row_index],
            warnings: &mut *warnings,
        };
        // Header/footer: bản ghi đầu trộn tại chỗ, các bản ghi sau dùng bản sao mới.
        let mut id_map: HashMap<String, String> = HashMap::new();
        for (id, target, is_header) in &hf {
            let Some(mut part) = template.xml_opt(target)? else { continue };
            merge_part(&mut part.root, &mut |n, f| record.value(n, f));
            if k == 0 {
                out.set_xml(target, &part);
                continue;
            }
            let (dir, file) = target.rsplit_once('/').unwrap_or(("", target));
            let stem = file.trim_end_matches(".xml");
            let new_name = format!("{stem}_b{}.xml", k + 1);
            let new_part = if dir.is_empty() { new_name.clone() } else { format!("{dir}/{new_name}") };
            out.set_xml(&new_part, &part);
            out.ensure_override(&new_part, if *is_header { wx::CT_HEADER } else { wx::CT_FOOTER })?;
            let rels = Package::rels_path(target);
            if let Some(bytes) = template.get(&rels) {
                out.set(&Package::rels_path(&new_part), bytes.to_vec());
            }
            let rel_type = if *is_header { wx::REL_HEADER } else { wx::REL_FOOTER };
            let new_id = out.add_relationship(main, rel_type, &new_name)?;
            id_map.insert(id.clone(), new_id);
        }
        let mut doc = tpl_doc.clone();
        let body = doc
            .root
            .child_mut("body")
            .ok_or_else(|| OfficeError::Invalid("Mẫu không có phần thân (w:body).".into()))?;
        merge_part(body, &mut |n, f| record.value(n, f));
        let mut children: Vec<Node> = std::mem::take(&mut body.children);
        let final_sect = match children.iter().rposition(|n| matches!(n, Node::Element(e) if e.local() == "sectPr")) {
            Some(i) => match children.remove(i) {
                Node::Element(e) => e,
                _ => unreachable!("vừa kiểm là phần tử"),
            },
            None => super::templates::nd30_sect_pr(),
        };
        let mut wrapper = Element::new("w:body");
        wrapper.children = children;
        wrapper.children.push(Node::Element(final_sect));
        // Đổi id quan hệ header/footer, đánh lại id bookmark/hình, bỏ paraId trùng.
        wrapper.walk_mut(&mut |e| match e.local() {
            "headerReference" | "footerReference" => {
                if let Some(new_id) = e.attr("r:id").and_then(|id| id_map.get(id)).cloned() {
                    e.set_attr("r:id", new_id);
                }
            }
            "bookmarkStart" | "bookmarkEnd" if k > 0 => {
                if let Some(id) = e.attr("w:id").and_then(|v| v.parse::<u64>().ok()) {
                    e.set_attr("w:id", (id + 100_000 * k as u64).to_string());
                }
                if let Some(name) = e.attr("w:name").map(str::to_string) {
                    e.set_attr("w:name", format!("{name}_{}", k + 1));
                }
            }
            "docPr" => {
                doc_pr_id += 1;
                e.set_attr("id", doc_pr_id.to_string());
            }
            "p" => {
                e.attrs.retain(|(key, _)| key != "w14:paraId" && key != "w14:textId");
            }
            _ => {}
        });
        let mut children = std::mem::take(&mut wrapper.children);
        let Some(Node::Element(mut sect)) = children.pop() else {
            unreachable!("vừa đẩy sectPr vào cuối");
        };
        new_body.children.extend(children.into_iter().filter(|n| !matches!(n, Node::Element(e) if e.local() == "sectPr")));
        if k == last {
            new_body.children.push(Node::Element(sect));
        } else {
            sect.remove_children(&["type"]);
            sect.insert_ordered(wx::w_val("type", "nextPage"), SECT_ORDER);
            attach_section(&mut new_body, sect);
        }
    }
    let mut doc = tpl_doc;
    if let Some(body) = doc.root.child_mut("body") {
        *body = new_body;
    }
    out.set_xml(main, &doc);
    Ok(())
}

/// Gắn sectPr kết thúc section vào đoạn cuối (nếu là đoạn chưa có sectPr), không thì thêm đoạn mới.
fn attach_section(body: &mut Element, sect: Element) {
    if let Some(Node::Element(last)) = body.children.last_mut() {
        if last.local() == "p" && last.child("pPr").is_none_or(|p| p.child("sectPr").is_none()) {
            wx::set_ordered(wx::ppr_mut(last), sect, wx::PPR_ORDER);
            return;
        }
    }
    let mut p = Element::new("w:p");
    wx::ppr_mut(&mut p).children.push(Node::Element(sect));
    body.children.push(Node::Element(p));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(name: &str, filter: Option<&str>) -> String {
        let v = match field_key(name).as_str() {
            "họ tên" => "Nguyễn Văn An",
            "số tiền" => "1250000",
            _ => "?",
        };
        match filter {
            Some("hoa") => v.to_uppercase(),
            Some(f) => format!("{v}[{f}]"),
            None => v.into(),
        }
    }

    fn paragraph(runs: &[&str]) -> Element {
        let mut p = Element::new("w:p");
        for (i, t) in runs.iter().enumerate() {
            let mut r = Element::new("w:r").with_child(Element::new("w:rPr").with_child(wx::w_val("sz", (20 + i).to_string())));
            wx::set_run_text(&mut r, t);
            p.children.push(Node::Element(r));
        }
        p
    }

    #[test]
    fn placeholders_split_across_runs_are_replaced() {
        let mut p = paragraph(&["Kính gửi: {{Họ", "_tên|hoa}}", ", số tiền «Số tiền»."]);
        assert_eq!(replace_placeholders(&mut p, &mut lookup), 2);
        assert_eq!(wx::para_text(&p), "Kính gửi: NGUYỄN VĂN AN, số tiền 1250000.");
        // Giá trị nằm ở run chứa ký tự mở trường (giữ định dạng run đó).
        assert_eq!(wx::run_text(wx::runs(&p)[0]), "Kính gửi: NGUYỄN VĂN AN");
    }

    #[test]
    fn complex_and_simple_mergefields_are_replaced() {
        let field = |kind: &str| Element::new("w:r").with_child(Element::new("w:fldChar").with_attr("w:fldCharType", kind));
        let instr = Element::new("w:r").with_child(Element::new("w:instrText").with_text(" MERGEFIELD Họ_tên \\* Upper "));
        let result = Element::new("w:r")
            .with_child(Element::new("w:rPr").with_child(Element::new("w:b")))
            .with_child(Element::new("w:t").with_text("«Họ_tên»"));
        let simple = Element::new("w:fldSimple")
            .with_attr("w:instr", " MERGEFIELD \"Số tiền\" ")
            .with_child(Element::new("w:r").with_child(Element::new("w:t").with_text("«Số tiền»")));
        let mut p = Element::new("w:p")
            .with_child(field("begin"))
            .with_child(instr)
            .with_child(field("separate"))
            .with_child(result)
            .with_child(field("end"))
            .with_child(Element::new("w:r").with_child(Element::new("w:t").with_text(" - ")))
            .with_child(simple);
        assert_eq!(merge_part(&mut p, &mut lookup), 2);
        assert_eq!(wx::para_text(&p), "NGUYỄN VĂN AN - 1250000");
        assert!(wx::runs(&p)[0].child("rPr").unwrap().child("b").is_some());
    }

    #[test]
    fn file_names_are_sanitized() {
        assert_eq!(sanitize_file_name(" 01 - Lê Văn: A/B? "), "01 - Lê Văn_ A_B_");
        assert_eq!(select_rows(Some("2-3,5"), 4).unwrap(), vec![1, 2]);
        assert!(select_rows(Some("9"), 4).is_err());
    }
}

#[cfg(test)]
mod group_tests {
    #[test]
    fn groups_thousands_vietnamese_style() {
        assert_eq!(super::group_thousands("1500000").as_deref(), Some("1.500.000"));
        assert_eq!(super::group_thousands("999").as_deref(), Some("999"));
        assert_eq!(super::group_thousands("-1234.5").as_deref(), Some("-1.234,5"));
        assert_eq!(super::group_thousands("abc"), None);
    }
}
