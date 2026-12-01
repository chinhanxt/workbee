//! Chuẩn hoá ngày tháng sang dd/mm/yyyy (thay `_TLE_NORMALIZEDATEINWORKBOOK` của bản AutoIt).
//!
//! Hai việc như bản gốc: (1) mọi định dạng số kiểu ngày đổi thành `dd/mm/yyyy`; (2) ô chữ dạng
//! `ngày/tháng/năm` (`/`, `-` hoặc `.`, năm 4 chữ số) đổi thành giá trị ngày thật. Cột đã có ngày thì
//! các ô trống có sẵn trong cột cũng nhận định dạng `dd/mm/yyyy`.

use std::collections::{BTreeSet, HashMap};

use crate::error::Result;
use crate::package::Package;
use crate::task::Outcome;
use crate::xml::Element;

use super::schema::STYLESHEET;
use super::sheets::{is_protected, list_sheets, truthy, workbook_part};
use super::styles::{ensure_styles, push_counted, set_count, shared_strings_part, string_item_text};

pub const DMY: &str = "dd/mm/yyyy";

/// Mã định dạng có sẵn của Excel theo id (chỉ những id có ý nghĩa ngày/giờ).
fn builtin_format(id: u32) -> Option<&'static str> {
    Some(match id {
        14 => "mm-dd-yy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yy h:mm",
        // Định dạng ngày theo vùng (Đông Á): luôn là ngày.
        27..=36 | 50..=58 => "yyyy/m/d",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mmss.0",
        _ => return None,
    })
}

/// Định dạng kiểu ngày theo đúng luật của bản gốc: bỏ chữ trong nháy và trong `[...]`, không phải
/// General/@, không có `0`/`#`, và có `d` hoặc `y`. Giờ thuần (`h:mm`) không tính.
pub fn is_date_format(code: &str) -> bool {
    let mut clean = String::new();
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                for q in chars.by_ref() {
                    if q == '"' {
                        break;
                    }
                }
            }
            '[' => {
                for q in chars.by_ref() {
                    if q == ']' {
                        break;
                    }
                }
            }
            '\\' => {
                chars.next();
            }
            _ => clean.push(c),
        }
    }
    let trimmed = clean.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("general") || trimmed == "@" {
        return false;
    }
    if trimmed.contains(['0', '#']) {
        return false;
    }
    trimmed.chars().any(|c| matches!(c.to_ascii_lowercase(), 'd' | 'y'))
}

/// Số ngày kể từ 1970-01-01 của một ngày dương lịch (thuật toán của Howard Hinnant).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

/// Số serial ngày của Excel. Hệ 1900 giữ lỗi "29/02/1900" của Excel (serial 60 không có thật).
pub fn excel_serial(y: i64, m: i64, d: i64, date1904: bool) -> Option<i64> {
    if !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) || !(1900..=9999).contains(&y) {
        return None;
    }
    let days = days_from_civil(y, m, d);
    if date1904 {
        let serial = days - days_from_civil(1904, 1, 1);
        return (serial >= 0).then_some(serial);
    }
    let serial = days - days_from_civil(1899, 12, 30);
    Some(if serial < 61 { serial - 1 } else { serial })
}

/// Chuỗi `d/m/yyyy` (dấu `/`, `-`, `.`) → (năm, tháng, ngày). Ngày không có thật (31/02) bị bỏ.
pub fn parse_dmy(text: &str) -> Option<(i64, i64, i64)> {
    let s = text.trim();
    let mut parts = Vec::with_capacity(3);
    let mut current = String::new();
    let mut separator: Option<char> = None;
    for c in s.chars() {
        if c.is_ascii_digit() {
            current.push(c);
        } else if matches!(c, '/' | '-' | '.') {
            // WHY cùng một dấu: "1.5-2024" giống số hơn là ngày.
            if separator.is_some_and(|sep| sep != c) {
                return None;
            }
            separator = Some(c);
            parts.push(std::mem::take(&mut current));
        } else {
            return None;
        }
    }
    parts.push(current);
    let [d, m, y] = parts.as_slice() else {
        return None;
    };
    if d.is_empty() || d.len() > 2 || m.is_empty() || m.len() > 2 || y.len() != 4 {
        return None;
    }
    let (d, m, y) = (d.parse().ok()?, m.parse().ok()?, y.parse().ok()?);
    if !(1..=31).contains(&d) || !(1..=12).contains(&m) || !(1900..=9999).contains(&y) {
        return None;
    }
    (d <= days_in_month(y, m)).then_some((y, m, d))
}

/// Bảng style đã nạp: định dạng số theo id và định dạng của từng xf trong `cellXfs`.
struct StyleTable {
    formats: HashMap<u32, String>,
    xf_formats: Vec<u32>,
}

impl StyleTable {
    fn read(styles: &Element) -> StyleTable {
        let formats = styles
            .child("numFmts")
            .map(|n| {
                n.children_named("numFmt")
                    .filter_map(|f| {
                        Some((f.attr("numFmtId")?.parse().ok()?, f.attr("formatCode")?.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let xf_formats = styles
            .child("cellXfs")
            .map(|x| {
                x.children_named("xf")
                    .map(|xf| xf.attr("numFmtId").and_then(|v| v.parse().ok()).unwrap_or(0))
                    .collect()
            })
            .unwrap_or_default();
        StyleTable { formats, xf_formats }
    }

    fn is_date_id(&self, id: u32) -> bool {
        match self.formats.get(&id) {
            Some(code) => is_date_format(code),
            None => builtin_format(id).is_some_and(is_date_format),
        }
    }

    fn xf_is_date(&self, xf: usize) -> bool {
        self.xf_formats.get(xf).is_some_and(|id| self.is_date_id(*id))
    }
}

/// Id của định dạng `dd/mm/yyyy` trong `numFmts`, tạo mới (≥ 164) nếu chưa có.
fn ensure_dmy_format(styles: &mut Element) -> u32 {
    let existing = styles.child("numFmts").and_then(|n| {
        n.children_named("numFmt")
            .find(|f| f.attr("formatCode").is_some_and(|c| c.eq_ignore_ascii_case(DMY)))
            .and_then(|f| f.attr("numFmtId")?.parse().ok())
    });
    if let Some(id) = existing {
        return id;
    }
    let numfmts = styles.child_or_insert_ordered("numFmts", STYLESHEET);
    let next = numfmts
        .children_named("numFmt")
        .filter_map(|f| f.attr("numFmtId")?.parse::<u32>().ok())
        .max()
        .map_or(164, |m| (m + 1).max(164));
    let name = numfmts.sibling_name("numFmt");
    push_counted(
        numfmts,
        Element::new(name)
            .with_attr("numFmtId", next.to_string())
            .with_attr("formatCode", DMY),
    );
    next
}

/// Chuẩn hoá ngày của cả workbook.
/// Độ rộng tối thiểu (ký tự) của cột chứa ngày dd/mm/yyyy.
const DATE_COLUMN_WIDTH: f64 = 11.0;

pub fn normalize_dates(pkg: &mut Package) -> Result<Outcome> {
    let wb = pkg.xml(&workbook_part(pkg)?)?;
    let date1904 = wb
        .root
        .child("workbookPr")
        .and_then(|p| p.attr("date1904"))
        .is_some_and(truthy);
    let styles_name = ensure_styles(pkg)?;
    let mut styles = pkg.xml(&styles_name)?;
    let table = StyleTable::read(&styles.root);
    let dmy = ensure_dmy_format(&mut styles.root);

    // (1) Mọi xf mang định dạng ngày → dd/mm/yyyy.
    let mut formats_changed = 0usize;
    if let Some(xfs) = styles.root.child_mut("cellXfs") {
        for xf in xfs.elements_mut().filter(|e| e.local() == "xf") {
            let id: u32 = xf.attr("numFmtId").and_then(|v| v.parse().ok()).unwrap_or(0);
            if id != dmy && table.is_date_id(id) {
                xf.set_attr("numFmtId", dmy.to_string());
                xf.set_attr("applyNumberFormat", "1");
                formats_changed += 1;
            }
        }
    }

    // (2) Ô chữ dạng ngày → số ngày; ô trống trong cột ngày → định dạng ngày.
    let shared_part = shared_strings_part(pkg)?;
    let shared: Vec<String> = match &shared_part {
        Some(part) => pkg
            .xml(part)?
            .root
            .children_named("si")
            .map(string_item_text)
            .collect(),
        None => Vec::new(),
    };
    let mut clones: HashMap<usize, usize> = HashMap::new();
    let mut cells_converted = 0usize;
    let mut shared_refs_removed = 0usize;
    let mut columns_widened = 0usize;
    for sheet in list_sheets(pkg)? {
        let mut doc = pkg.xml(&sheet.part)?;
        if is_protected(&doc) {
            continue;
        }
        let Some(data) = doc.root.child_mut("sheetData") else {
            continue;
        };
        let mut date_columns: BTreeSet<u32> = BTreeSet::new();
        let mut touched = false;
        for row in data.elements_mut().filter(|e| e.local() == "row") {
            let mut col = 0u32;
            for cell in row.elements_mut().filter(|e| e.local() == "c") {
                col = cell
                    .attr("r")
                    .and_then(super::print::column_index)
                    .unwrap_or(col + 1);
                let style: usize = cell.attr("s").and_then(|v| v.parse().ok()).unwrap_or(0);
                let kind = cell.attr("t").unwrap_or("n").to_string();
                let has_formula = cell.child("f").is_some();
                let text = match kind.as_str() {
                    "s" if !has_formula => cell
                        .child("v")
                        .and_then(|v| v.text().trim().parse::<usize>().ok())
                        .and_then(|i| shared.get(i).cloned()),
                    "inlineStr" => cell.child("is").map(string_item_text),
                    _ => None,
                };
                if let Some((y, m, d)) = text.as_deref().and_then(parse_dmy) {
                    if let Some(serial) = excel_serial(y, m, d, date1904) {
                        if kind == "s" {
                            shared_refs_removed += 1;
                        }
                        cell.remove_attr("t");
                        cell.remove_children(&["is", "v"]);
                        let v = Element::new(cell.sibling_name("v")).with_text(serial.to_string());
                        cell.insert_ordered(v, &["f", "v", "is", "extLst"]);
                        let new_style = date_style(&mut styles.root, &table, &mut clones, style, dmy);
                        cell.set_attr("s", new_style.to_string());
                        cells_converted += 1;
                        touched = true;
                        date_columns.insert(col);
                        continue;
                    }
                }
                let has_value = cell.child("v").is_some_and(|v| !v.text().is_empty())
                    || cell.child("is").is_some();
                if has_value && kind == "n" && table.xf_is_date(style) {
                    date_columns.insert(col);
                }
            }
        }
        // Ô trống đã có sẵn trong cột ngày nhận định dạng ngày như bản gốc.
        if !date_columns.is_empty() {
            for row in data.elements_mut().filter(|e| e.local() == "row") {
                let mut col = 0u32;
                for cell in row.elements_mut().filter(|e| e.local() == "c") {
                    col = cell
                        .attr("r")
                        .and_then(super::print::column_index)
                        .unwrap_or(col + 1);
                    let empty = cell.child("v").is_none() && cell.child("is").is_none() && cell.child("f").is_none();
                    if empty && date_columns.contains(&col) {
                        let style: usize = cell.attr("s").and_then(|v| v.parse().ok()).unwrap_or(0);
                        let new_style = date_style(&mut styles.root, &table, &mut clones, style, dmy);
                        if new_style != style {
                            cell.set_attr("s", new_style.to_string());
                            touched = true;
                        }
                    }
                }
            }
        }
        // WHY nới cột: "dd/mm/yyyy" cần khoảng 10 ký tự; cột hẹp hơn thì Excel/LibreOffice chỉ hiện "####".
        let widened = super::sheets::ensure_min_column_width(&mut doc.root, &date_columns, DATE_COLUMN_WIDTH);
        columns_widened += widened;
        if touched || widened > 0 {
            pkg.set_xml(&sheet.part, &doc);
        }
    }
    if shared_refs_removed > 0 {
        if let Some(part) = &shared_part {
            pkg.edit_xml(part, |doc| {
                if let Some(count) = doc.root.attr("count").and_then(|v| v.parse::<usize>().ok()) {
                    doc.root
                        .set_attr("count", count.saturating_sub(shared_refs_removed).to_string());
                }
                Ok(())
            })?;
        }
    }
    if formats_changed == 0 && cells_converted == 0 && clones.is_empty() && columns_widened == 0 {
        return Ok(Outcome::unchanged("Không có ngày tháng nào cần chuẩn hoá."));
    }
    pkg.set_xml(&styles_name, &styles);
    let mut message = format!(
        "Đã đổi {formats_changed} kiểu định dạng ngày và {cells_converted} ô chữ sang dd/mm/yyyy."
    );
    if columns_widened > 0 {
        message.push_str(&format!(" Nới {columns_widened} cột ngày cho khỏi hiện ####."));
    }
    Ok(Outcome::modified(message))
}

/// Chỉ số xf mang định dạng ngày cho một ô đang dùng xf `style`: giữ nguyên nếu xf đã là ngày,
/// ngược lại nhân bản xf đó với định dạng dd/mm/yyyy (mỗi xf gốc chỉ nhân bản một lần).
fn date_style(
    styles: &mut Element,
    table: &StyleTable,
    clones: &mut HashMap<usize, usize>,
    style: usize,
    dmy: u32,
) -> usize {
    if table.xf_is_date(style) || table.xf_formats.get(style) == Some(&dmy) {
        return style;
    }
    if let Some(index) = clones.get(&style) {
        return *index;
    }
    let xfs = styles.child_or_insert_ordered("cellXfs", STYLESHEET);
    let template = xfs
        .children_named("xf")
        .nth(style)
        .cloned()
        .unwrap_or_else(|| {
            Element::new(xfs.sibling_name("xf"))
                .with_attr("numFmtId", "0")
                .with_attr("fontId", "0")
                .with_attr("fillId", "0")
                .with_attr("borderId", "0")
                .with_attr("xfId", "0")
        });
    let mut xf = template;
    xf.set_attr("numFmtId", dmy.to_string());
    xf.set_attr("applyNumberFormat", "1");
    let index = push_counted(xfs, xf);
    set_count(xfs);
    clones.insert(style, index);
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_format_rule_matches_original() {
        assert!(is_date_format("mm-dd-yy"));
        assert!(is_date_format("[$-42A]dd/mm/yyyy"));
        assert!(is_date_format("d \"tháng\" m \"năm\" yyyy"));
        assert!(is_date_format("mmm-yy"));
        assert!(!is_date_format("h:mm"));
        assert!(!is_date_format("#,##0"));
        assert!(!is_date_format("General"));
        assert!(!is_date_format("\"day\" 0"));
        assert!(!is_date_format("@"));
    }

    #[test]
    fn serials_match_excel() {
        assert_eq!(excel_serial(1900, 1, 1, false), Some(1));
        assert_eq!(excel_serial(1900, 2, 28, false), Some(59));
        assert_eq!(excel_serial(1900, 3, 1, false), Some(61));
        assert_eq!(excel_serial(2024, 5, 1, false), Some(45413));
        assert_eq!(excel_serial(1904, 1, 2, true), Some(1));
        assert_eq!(excel_serial(2024, 2, 30, false), None);
    }

    #[test]
    fn parses_day_month_year_text() {
        assert_eq!(parse_dmy(" 05/01/2024 "), Some((2024, 1, 5)));
        assert_eq!(parse_dmy("1-12-1999"), Some((1999, 12, 1)));
        assert_eq!(parse_dmy("29.02.2023"), None);
        assert_eq!(parse_dmy("2024-05-01"), None);
        assert_eq!(parse_dmy("1/2/24"), None);
        assert_eq!(parse_dmy("1/2-2024"), None);
    }
}
