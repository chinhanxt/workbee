//! Đọc bảng dữ liệu cho trộn thư từ XLSX (giá trị hiển thị như Excel) hoặc CSV.

use std::collections::HashMap;
use std::path::Path;

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::xml::Element;

/// Một ô: chữ hiển thị, giá trị thô (số dạng "1250000" hoặc "5,5") và ngày nếu là ô ngày.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    pub display: String,
    pub raw: String,
    /// (năm, tháng, ngày).
    pub date: Option<(i64, u32, u32)>,
}

impl Cell {
    pub fn text(s: impl Into<String>) -> Cell {
        let s = s.into();
        Cell {
            raw: s.clone(),
            display: s,
            date: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub sheets: Vec<String>,
    pub sheet: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// Đọc bảng; `sheet` vắng = sheet đầu, `header_row` tính từ 1.
pub fn read(path: &Path, sheet: Option<&str>, header_row: usize) -> Result<Table> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let header_row = header_row.max(1);
    match ext.as_str() {
        "xlsx" | "xlsm" | "xltx" | "xltm" => read_xlsx(path, sheet, header_row),
        "csv" | "txt" | "tsv" => read_csv(path, header_row),
        _ => Err(OfficeError::Invalid(
            "Dữ liệu trộn thư phải là file Excel (.xlsx) hoặc CSV.".into(),
        )),
    }
}

/// Ghép dòng tiêu đề và các dòng dữ liệu (bỏ dòng trống, đặt tên cột trùng thành "Tên (2)").
fn build(sheets: Vec<String>, sheet: String, grid: Vec<(usize, Vec<(usize, Cell)>)>, header_row: usize) -> Result<Table> {
    let header = grid
        .iter()
        .find(|(r, _)| *r == header_row)
        .ok_or_else(|| OfficeError::Invalid(format!("Dòng tiêu đề {header_row} trống hoặc không có.")))?;
    let mut columns: Vec<(usize, String)> = Vec::new();
    for (col, cell) in &header.1 {
        let name = cell.display.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let mut unique = name.clone();
        let mut n = 2;
        while columns.iter().any(|(_, c)| c == &unique) {
            unique = format!("{name} ({n})");
            n += 1;
        }
        columns.push((*col, unique));
    }
    if columns.is_empty() {
        return Err(OfficeError::Invalid(format!("Dòng tiêu đề {header_row} không có tên cột nào.")));
    }
    let mut rows = Vec::new();
    for (r, cells) in grid.iter().filter(|(r, _)| *r > header_row) {
        let _ = r;
        let row: Vec<Cell> = columns
            .iter()
            .map(|(col, _)| cells.iter().find(|(c, _)| c == col).map(|(_, cell)| cell.clone()).unwrap_or_default())
            .collect();
        if row.iter().any(|c| !c.display.trim().is_empty()) {
            rows.push(row);
        }
    }
    Ok(Table {
        sheets,
        sheet,
        columns: columns.into_iter().map(|(_, c)| c).collect(),
        rows,
    })
}

// ---------------------------------------------------------------- CSV

fn read_csv(path: &Path, header_row: usize) -> Result<Table> {
    let bytes = std::fs::read(path).map_err(|e| OfficeError::io(path, e))?;
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let text = match std::str::from_utf8(body) {
        Ok(s) => s.to_string(),
        Err(_) => crate::vn::decode_cp1252(body),
    };
    let first = text.lines().next().unwrap_or_default();
    let delimiter = [',', ';', '\t']
        .into_iter()
        .max_by_key(|d| first.matches(*d).count())
        .unwrap_or(',');
    let records = parse_csv(&text, delimiter);
    let grid = records
        .into_iter()
        .enumerate()
        .map(|(i, rec)| (i + 1, rec.into_iter().enumerate().map(|(c, v)| (c, Cell::text(v))).collect()))
        .collect();
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    build(vec![name.clone()], name, grid, header_row)
}

/// CSV theo RFC 4180: trường trong ngoặc kép có thể chứa dấu phân cách, xuống dòng, `""`.
pub fn parse_csv(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            '\r' => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            c if c == delimiter => record.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    records
}

// ---------------------------------------------------------------- XLSX

const REL_SHARED: &str = "/sharedStrings";
const REL_STYLES: &str = "/styles";

/// Cột chữ ("AB") của tham chiếu ô → chỉ số từ 0.
fn column_of(reference: &str) -> Option<usize> {
    let letters: String = reference.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() {
        return None;
    }
    Some(letters.to_ascii_uppercase().bytes().fold(0usize, |acc, b| acc * 26 + (b - b'A' + 1) as usize) - 1)
}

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

#[derive(Debug, Clone, Copy, PartialEq)]
enum NumKind {
    General,
    Date,
    Time,
    Percent(usize),
    Grouped(usize),
    Fixed(usize),
}

fn builtin_kind(id: u32) -> Option<NumKind> {
    Some(match id {
        0 => NumKind::General,
        1 => NumKind::Fixed(0),
        2 => NumKind::Fixed(2),
        3 | 37 | 38 => NumKind::Grouped(0),
        4 | 39 | 40 => NumKind::Grouped(2),
        9 => NumKind::Percent(0),
        10 => NumKind::Percent(2),
        14..=17 | 22 | 27..=36 | 50..=58 => NumKind::Date,
        18..=21 | 45..=47 => NumKind::Time,
        _ => return None,
    })
}

/// Loại định dạng từ mã tuỳ biến (bỏ phần trong nháy và trong `[...]`).
fn custom_kind(code: &str) -> NumKind {
    let first = code.split(';').next().unwrap_or(code);
    let mut clean = String::new();
    let mut quote = false;
    let mut bracket = false;
    for c in first.chars() {
        match c {
            '"' => quote = !quote,
            '[' if !quote => bracket = true,
            ']' if !quote => bracket = false,
            _ if quote || bracket => {}
            '\\' => {}
            _ => clean.push(c.to_ascii_lowercase()),
        }
    }
    let decimals = clean.split_once('.').map_or(0, |(_, d)| d.chars().take_while(|c| *c == '0' || *c == '#').count());
    if clean.contains('%') {
        return NumKind::Percent(decimals);
    }
    let digits = clean.contains('0') || clean.contains('#');
    if !digits && (clean.contains('d') || clean.contains('y')) {
        return NumKind::Date;
    }
    if !digits && (clean.contains('h') || clean.contains('s')) {
        return NumKind::Time;
    }
    if !digits && clean.contains('m') && clean != "general" {
        return NumKind::Date;
    }
    if clean.contains("#,##") || clean.contains("#,#") {
        return NumKind::Grouped(decimals);
    }
    if digits {
        return NumKind::Fixed(decimals);
    }
    NumKind::General
}

/// Ngày từ số serial Excel → (năm, tháng, ngày).
pub fn serial_to_date(serial: f64, date1904: bool) -> Option<(i64, u32, u32)> {
    if !serial.is_finite() || serial < 0.0 {
        return None;
    }
    let mut days = serial.floor() as i64;
    if date1904 {
        days += 1462;
    }
    // WHY: Excel coi 1900 là năm nhuận (ngày 60 = 29/02/1900 không có thật); từ ngày 61 trừ 1.
    let unix = if days >= 61 { days - 25569 } else { days - 25568 };
    let z = unix + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    Some((y, m, d))
}

/// Số theo kiểu Việt Nam: nhóm nghìn bằng `.`, thập phân bằng `,`.
pub fn vn_number(value: f64, decimals: usize, group: bool) -> String {
    let negative = value < 0.0;
    let s = format!("{:.*}", decimals, value.abs());
    let (int, frac) = s.split_once('.').map_or((s.as_str(), ""), |(i, f)| (i, f));
    let int = if group {
        let bytes: Vec<char> = int.chars().collect();
        let mut out = String::new();
        for (i, c) in bytes.iter().enumerate() {
            if i > 0 && (bytes.len() - i).is_multiple_of(3) {
                out.push('.');
            }
            out.push(*c);
        }
        out
    } else {
        int.to_string()
    };
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&int);
    if !frac.is_empty() {
        out.push(',');
        out.push_str(frac);
    }
    out
}

/// Số "General": nguyên thì không có phần lẻ, còn lại tối đa 10 chữ số lẻ, dấu phẩy thập phân.
fn general_number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.replace('.', ",")
}

fn number_cell(v: f64, kind: NumKind, date1904: bool) -> Cell {
    let raw = general_number(v);
    match kind {
        NumKind::Date => match serial_to_date(v, date1904) {
            Some((y, m, d)) => Cell {
                display: format!("{d:02}/{m:02}/{y}"),
                raw,
                date: Some((y, m, d)),
            },
            None => Cell::text(raw),
        },
        NumKind::Time => {
            let secs = ((v.fract()) * 86_400.0).round() as i64;
            Cell {
                display: format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60),
                raw,
                date: None,
            }
        }
        NumKind::Percent(d) => Cell {
            display: format!("{}%", vn_number(v * 100.0, d, false)),
            raw,
            date: None,
        },
        NumKind::Grouped(d) => Cell {
            display: vn_number(v, d, true),
            raw,
            date: None,
        },
        NumKind::Fixed(d) => Cell {
            display: vn_number(v, d, false),
            raw,
            date: None,
        },
        NumKind::General => Cell {
            display: raw.clone(),
            raw,
            date: None,
        },
    }
}

fn read_xlsx(path: &Path, sheet: Option<&str>, header_row: usize) -> Result<Table> {
    let pkg = Package::open(path)?;
    let wb_part = pkg.main_part()?;
    let wb = pkg.xml(&wb_part)?;
    let rels = pkg.relationships(&wb_part)?;
    let date1904 = wb
        .root
        .child("workbookPr")
        .and_then(|p| p.attr("date1904"))
        .is_some_and(|v| v == "1" || v == "true");
    let mut sheets: Vec<(String, String)> = Vec::new();
    if let Some(list) = wb.root.child("sheets") {
        for s in list.children_named("sheet") {
            let name = s.attr("name").unwrap_or_default().to_string();
            let id = s.attr_local("id").unwrap_or_default();
            if let Some(rel) = rels.iter().find(|r| r.id == id && r.rel_type.ends_with("/worksheet")) {
                sheets.push((name, rel.target.clone()));
            }
        }
    }
    let (sheet_name, sheet_part) = match sheet.filter(|s| !s.is_empty()) {
        Some(want) => sheets
            .iter()
            .find(|(n, _)| n == want)
            .cloned()
            .ok_or_else(|| OfficeError::Invalid(format!("Không có sheet “{want}”.")))?,
        None => sheets
            .first()
            .cloned()
            .ok_or_else(|| OfficeError::Invalid("File Excel không có sheet dữ liệu nào.".into()))?,
    };
    let shared: Vec<String> = match rels.iter().find(|r| r.rel_type.ends_with(REL_SHARED)) {
        Some(r) => pkg
            .xml_opt(&r.target)?
            .map(|d| d.root.children_named("si").map(string_item).collect())
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let mut custom: HashMap<u32, String> = HashMap::new();
    let mut xf_formats: Vec<u32> = Vec::new();
    if let Some(r) = rels.iter().find(|r| r.rel_type.ends_with(REL_STYLES)) {
        if let Some(styles) = pkg.xml_opt(&r.target)? {
            if let Some(fmts) = styles.root.child("numFmts") {
                for f in fmts.children_named("numFmt") {
                    if let (Some(id), Some(code)) = (f.attr("numFmtId").and_then(|v| v.parse().ok()), f.attr("formatCode")) {
                        custom.insert(id, code.to_string());
                    }
                }
            }
            if let Some(xfs) = styles.root.child("cellXfs") {
                xf_formats = xfs
                    .children_named("xf")
                    .map(|x| x.attr("numFmtId").and_then(|v| v.parse().ok()).unwrap_or(0))
                    .collect();
            }
        }
    }
    let kind_of = |style: usize| -> NumKind {
        let id = xf_formats.get(style).copied().unwrap_or(0);
        match custom.get(&id) {
            Some(code) => custom_kind(code),
            None => builtin_kind(id).unwrap_or(NumKind::General),
        }
    };
    let doc = pkg.xml(&sheet_part)?;
    let mut grid: Vec<(usize, Vec<(usize, Cell)>)> = Vec::new();
    if let Some(data) = doc.root.child("sheetData") {
        let mut row_no = 0usize;
        for row in data.children_named("row") {
            row_no = row.attr("r").and_then(|v| v.parse().ok()).unwrap_or(row_no + 1);
            let mut cells = Vec::new();
            let mut col = 0usize;
            for (k, c) in row.children_named("c").enumerate() {
                col = c.attr("r").and_then(column_of).unwrap_or(if k == 0 { 0 } else { col + 1 });
                let value = c.child("v").map(|v| v.text()).unwrap_or_default();
                let style: usize = c.attr("s").and_then(|v| v.parse().ok()).unwrap_or(0);
                let cell = match c.attr("t").unwrap_or("n") {
                    "s" => Cell::text(value.trim().parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default()),
                    "inlineStr" => Cell::text(c.child("is").map(string_item).unwrap_or_default()),
                    "str" | "e" => Cell::text(value),
                    "b" => Cell::text(if value.trim() == "1" { "TRUE" } else { "FALSE" }),
                    _ => match value.trim().parse::<f64>() {
                        Ok(v) => number_cell(v, kind_of(style), date1904),
                        Err(_) => Cell::text(value),
                    },
                };
                cells.push((col, cell));
            }
            grid.push((row_no, cells));
        }
    }
    build(sheets.into_iter().map(|(n, _)| n).collect(), sheet_name, grid, header_row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serials_map_to_calendar_dates() {
        assert_eq!(serial_to_date(45658.0, false), Some((2025, 1, 1)));
        assert_eq!(serial_to_date(1.0, false), Some((1900, 1, 1)));
        assert_eq!(serial_to_date(61.0, false), Some((1900, 3, 1)));
        assert_eq!(serial_to_date(0.0, true), Some((1904, 1, 1)));
    }

    #[test]
    fn vietnamese_number_formats() {
        assert_eq!(vn_number(1250000.0, 0, true), "1.250.000");
        assert_eq!(vn_number(-1234.5, 2, true), "-1.234,50");
        assert_eq!(general_number(5.5), "5,5");
        assert_eq!(custom_kind("#,##0\" đ\""), NumKind::Grouped(0));
        assert_eq!(custom_kind("dd/mm/yyyy"), NumKind::Date);
        assert_eq!(custom_kind("0.00%"), NumKind::Percent(2));
    }

    #[test]
    fn csv_handles_quotes_and_newlines() {
        let rows = parse_csv("a;b\n\"x;1\";\"dòng\nhai\"\n", ';');
        assert_eq!(rows, vec![vec!["a", "b"], vec!["x;1", "dòng\nhai"]]);
    }
}
