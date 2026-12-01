//! Lấy chữ từ DOCX, XLSX, TXT/MD, PDF thành danh sách đoạn để so sánh và đếm.

use std::path::Path;

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::xml::Element;

/// Loại nguồn đọc được.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Word,
    Excel,
    Text,
    Pdf,
}

pub fn source_kind(path: &Path) -> Result<SourceKind> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "docx" | "docm" | "dotx" | "dotm" => Ok(SourceKind::Word),
        "xlsx" | "xlsm" | "xltx" | "xltm" => Ok(SourceKind::Excel),
        "txt" | "md" | "csv" | "srt" | "html" | "htm" => Ok(SourceKind::Text),
        "pdf" => Ok(SourceKind::Pdf),
        _ => Err(OfficeError::Invalid(format!(
            "Chưa đọc được loại file {} (dùng DOCX, XLSX, TXT, MD hoặc PDF).",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))),
    }
}

/// Mọi đoạn có chữ của file, theo thứ tự đọc. Header/footer của Word nằm cuối, có nhãn.
pub fn paragraphs(path: &Path) -> Result<Vec<String>> {
    let list = match source_kind(path)? {
        SourceKind::Word => {
            let pkg = Package::open(path)?;
            let mut out = word_body(&pkg)?;
            out.extend(word_headers_footers(&pkg)?);
            out
        }
        SourceKind::Excel => excel_cells(&Package::open(path)?)?,
        SourceKind::Text => text_lines(path)?,
        SourceKind::Pdf => pdf_paragraphs(path)?,
    };
    Ok(list.into_iter().filter(|p| !p.trim().is_empty()).collect())
}

/// Part chính của Word.
pub fn word_main(pkg: &Package) -> Result<String> {
    let main = pkg.main_part()?;
    let ct = pkg.content_type(&main)?.unwrap_or_default();
    if !ct.contains("wordprocessingml") || !pkg.has(&main) {
        return Err(OfficeError::Invalid("File không phải tài liệu Word.".into()));
    }
    Ok(main)
}

/// Chữ của một đoạn `w:p`: `w:t`, tab, xuống dòng; bỏ chữ đã xoá (Track Changes) và mã trường.
pub fn paragraph_text(p: &Element) -> String {
    let mut out = String::new();
    fn walk(e: &Element, out: &mut String) {
        for child in e.elements() {
            match child.local() {
                "t" => out.push_str(&child.text()),
                "tab" | "ptab" => out.push('\t'),
                "br" | "cr" => out.push('\n'),
                "noBreakHyphen" => out.push('-'),
                "delText" | "instrText" | "delInstrText" | "del" | "rPr" | "pPr" => {}
                _ => walk(child, out),
            }
        }
    }
    walk(p, &mut out);
    out
}

/// Gọi `f` cho từng đoạn `w:p` trong `container` theo thứ tự, không đi vào đoạn lồng trong đoạn.
pub fn for_each_paragraph<'a>(container: &'a Element, f: &mut dyn FnMut(&'a Element)) {
    for child in container.elements() {
        match child.local() {
            "p" => f(child),
            "sectPr" => {}
            _ => for_each_paragraph(child, f),
        }
    }
}

/// Mọi đoạn trong thân tài liệu (kể cả đoạn rỗng — cần để khớp vị trí khi xuất bản so sánh).
pub fn word_body_all(pkg: &Package) -> Result<Vec<String>> {
    let doc = pkg.xml(&word_main(pkg)?)?;
    let body = doc
        .root
        .child("body")
        .ok_or_else(|| OfficeError::Invalid("Tài liệu Word không có phần thân.".into()))?;
    let mut out = Vec::new();
    for_each_paragraph(body, &mut |p| out.push(paragraph_text(p)));
    Ok(out)
}

fn word_body(pkg: &Package) -> Result<Vec<String>> {
    word_body_all(pkg)
}

fn word_headers_footers(pkg: &Package) -> Result<Vec<String>> {
    let main = word_main(pkg)?;
    let mut out = Vec::new();
    for rel in pkg.relationships(&main)? {
        let label = if rel.rel_type.ends_with("/header") {
            "[Đầu trang]"
        } else if rel.rel_type.ends_with("/footer") {
            "[Chân trang]"
        } else {
            continue;
        };
        if rel.external || !pkg.has(&rel.target) {
            continue;
        }
        let doc = pkg.xml(&rel.target)?;
        for_each_paragraph(&doc.root, &mut |p| {
            let text = paragraph_text(p);
            if !text.trim().is_empty() {
                out.push(format!("{label} {text}"));
            }
        });
    }
    Ok(out)
}

/// Mỗi ô có giá trị thành một dòng `Sheet!A1: giá trị`.
pub fn excel_cells(pkg: &Package) -> Result<Vec<String>> {
    let shared = shared_strings(pkg)?;
    let mut out = Vec::new();
    for sheet in crate::excel::list_sheets(pkg)? {
        let doc = pkg.xml(&sheet.part)?;
        let Some(data) = doc.root.child("sheetData") else {
            continue;
        };
        for row in data.children_named("row") {
            for cell in row.children_named("c") {
                let value = cell_value(cell, &shared);
                if value.trim().is_empty() {
                    continue;
                }
                let r = cell.attr("r").unwrap_or("?");
                out.push(format!("{}!{r}: {value}", sheet.name));
            }
        }
    }
    Ok(out)
}

fn cell_value(cell: &Element, shared: &[String]) -> String {
    let v = cell.child("v").map(|v| v.text()).unwrap_or_default();
    match cell.attr("t").unwrap_or("n") {
        "s" => v
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|i| shared.get(i).cloned())
            .unwrap_or_default(),
        "inlineStr" => cell.child("is").map(string_item).unwrap_or_default(),
        "b" => if v.trim() == "1" { "TRUE".into() } else { "FALSE".into() },
        _ => v,
    }
}

/// Chữ của một `si`/`is`: các `t` (cả rich text), bỏ phiên âm `rPh`.
fn string_item(si: &Element) -> String {
    let mut out = String::new();
    for child in si.elements() {
        match child.local() {
            "t" => out.push_str(&child.text()),
            "r" => {
                if let Some(t) = child.child("t") {
                    out.push_str(&t.text());
                }
            }
            _ => {}
        }
    }
    out
}

/// Chuỗi dùng chung của workbook (rỗng nếu không có).
pub fn shared_strings(pkg: &Package) -> Result<Vec<String>> {
    let main = pkg.main_part()?;
    let Some(rel) = pkg
        .relationships(&main)?
        .into_iter()
        .find(|r| r.rel_type.ends_with("/sharedStrings") && pkg.has(&r.target))
    else {
        return Ok(Vec::new());
    };
    let doc = pkg.xml(&rel.target)?;
    Ok(doc.root.children_named("si").map(string_item).collect())
}

/// Đọc file chữ: UTF-8 (bỏ BOM), không phải UTF-8 thì theo Windows-1252 như file cũ của Office.
pub fn read_text_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(|e| OfficeError::io(path, e))?;
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Ok(match std::str::from_utf8(body) {
        Ok(s) => s.to_string(),
        Err(_) => crate::vn::decode_cp1252(body),
    })
}

fn text_lines(path: &Path) -> Result<Vec<String>> {
    Ok(read_text_file(path)?
        .lines()
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect())
}

/// Lệnh `pdftotext` có trên máy không.
pub fn pdftotext_available() -> bool {
    std::process::Command::new("pdftotext")
        .arg("-v")
        .output()
        .is_ok()
}

/// Chữ của PDF qua `pdftotext` (Poppler); các dòng liền nhau gộp thành đoạn, dòng trống/ngắt trang tách đoạn.
fn pdf_paragraphs(path: &Path) -> Result<Vec<String>> {
    let output = std::process::Command::new("pdftotext")
        .args(["-enc", "UTF-8"])
        .arg(path)
        .arg("-")
        .output()
        .map_err(|_| {
            OfficeError::Invalid(
                "So sánh PDF cần bộ đọc PDF scan. Cài trong Cài đặt → Thành phần bổ sung, hoặc đổi PDF sang Word trước.".into(),
            )
        })?;
    if !output.status.success() {
        return Err(OfficeError::Invalid(format!(
            "pdftotext không đọc được {}.",
            path.file_name().unwrap_or_default().to_string_lossy()
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut out = Vec::new();
    let mut current = String::new();
    for line in text.split(['\n', '\x0c']) {
        let line = line.trim();
        if line.is_empty() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            continue;
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(line);
    }
    if !current.is_empty() {
        out.push(current);
    }
    Ok(out)
}
