//! Liệt kê sheet của workbook và các tiện ích dùng chung khi sửa XML của Excel.

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::xml::{Document, Element};

const REL_WORKSHEET: &str = "/worksheet";

/// Một sheet trong `workbook.xml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetInfo {
    pub name: String,
    /// Đường dẫn part trong gói (`xl/worksheets/sheet1.xml`).
    pub part: String,
    /// Vị trí trong danh sách `sheets` (tính cả chartsheet) — chính là `localSheetId` của Name.
    pub index: usize,
}

/// Part workbook chính (`xl/workbook.xml`).
pub fn workbook_part(pkg: &Package) -> Result<String> {
    let part = pkg.main_part()?;
    if !pkg.has(&part) {
        return Err(OfficeError::MissingPart { part });
    }
    Ok(part)
}

/// Mọi worksheet theo thứ tự trong workbook (bỏ chartsheet, dialogsheet).
pub fn list_sheets(pkg: &Package) -> Result<Vec<SheetInfo>> {
    let wb_part = workbook_part(pkg)?;
    let wb = pkg.xml(&wb_part)?;
    let rels = pkg.relationships(&wb_part)?;
    let Some(sheets) = wb.root.child("sheets") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (index, sheet) in sheets.children_named("sheet").enumerate() {
        let Some(rid) = sheet.attr_local("id") else {
            continue;
        };
        let Some(rel) = rels.iter().find(|r| r.id == rid) else {
            continue;
        };
        if !rel.rel_type.ends_with(REL_WORKSHEET) || !pkg.has(&rel.target) {
            continue;
        }
        out.push(SheetInfo {
            name: sheet.attr("name").unwrap_or_default().to_string(),
            part: rel.target.clone(),
            index,
        });
    }
    Ok(out)
}

/// Vị trí sheet đang mở (`bookViews/workbookView/@activeTab`, mặc định 0).
pub fn active_tab(pkg: &Package) -> Result<usize> {
    let wb = pkg.xml(&workbook_part(pkg)?)?;
    Ok(wb
        .root
        .child("bookViews")
        .and_then(|v| v.child("workbookView"))
        .and_then(|v| v.attr("activeTab"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0))
}

/// Các sheet cần xử lý: tất cả, hoặc chỉ sheet đang mở. Sheet đang mở là chartsheet thì lấy worksheet đầu.
pub fn target_sheets(pkg: &Package, all: bool) -> Result<Vec<SheetInfo>> {
    let sheets = list_sheets(pkg)?;
    if all || sheets.is_empty() {
        return Ok(sheets);
    }
    let active = active_tab(pkg)?;
    let chosen = sheets
        .iter()
        .find(|s| s.index == active)
        .or_else(|| sheets.first())
        .cloned();
    Ok(chosen.into_iter().collect())
}

/// Sheet đang bị khoá nội dung (`sheetProtection sheet="1"`).
pub fn is_protected(sheet: &Document) -> bool {
    sheet
        .root
        .child("sheetProtection")
        .and_then(|p| p.attr("sheet"))
        .is_some_and(truthy)
}

/// Giá trị boolean của XML Schema.
pub fn truthy(v: &str) -> bool {
    v == "1" || v.eq_ignore_ascii_case("true")
}

/// Số thực gọn cho thuộc tính XML (bỏ số 0 thừa, tối đa 6 chữ số thập phân).
pub fn num(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// cm → inch (đơn vị của `pageMargins`).
pub fn cm_to_inch(cm: f64) -> f64 {
    cm.max(0.0) / 2.54
}

/// `pageMargins` của sheet; chưa có thì tạo với lề mặc định của Excel (mọi thuộc tính đều bắt buộc).
pub fn page_margins(root: &mut Element) -> &mut Element {
    let margins = root.child_or_insert_ordered("pageMargins", super::schema::WORKSHEET);
    for (k, v) in super::schema::DEFAULT_MARGINS {
        if margins.attr(k).is_none() {
            margins.set_attr(k, v);
        }
    }
    margins
}

/// Bỏ một phần tử con khi nó không còn thuộc tính hay con nào.
pub fn drop_if_empty(root: &mut Element, name: &str) {
    if root
        .child(name)
        .is_some_and(|e| e.attrs.is_empty() && e.children.is_empty())
    {
        root.remove_children(&[name]);
    }
}

/// Tên sheet trong công thức: thêm nháy đơn khi cần.
pub fn quote_sheet_name(name: &str) -> String {
    let plain = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.chars().next().is_some_and(|c| c.is_ascii_digit())
        && !looks_like_cell_ref(name);
    if plain {
        name.to_string()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

/// Tên như `A1`, `XFD100`, `R1C1` phải có nháy, nếu không Excel đọc thành địa chỉ ô.
fn looks_like_cell_ref(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let letters: String = upper.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let rest = &upper[letters.len()..];
    let a1 = !letters.is_empty()
        && letters.len() <= 3
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_digit());
    let r1c1 = upper.starts_with('R')
        && upper[1..]
            .split_once('C')
            .is_some_and(|(r, c)| r.chars().all(|x| x.is_ascii_digit()) && c.chars().all(|x| x.is_ascii_digit()));
    a1 || r1c1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formatting_is_compact() {
        assert_eq!(num(0.70), "0.7");
        assert_eq!(num(1.0), "1");
        assert_eq!(num(0.0), "0");
        assert_eq!(num(2.0 / 2.54), "0.787402");
    }

    #[test]
    fn sheet_names_are_quoted_when_needed() {
        assert_eq!(quote_sheet_name("Sheet1"), "Sheet1");
        assert_eq!(quote_sheet_name("Bảng lương"), "'Bảng lương'");
        assert_eq!(quote_sheet_name("O'Neil"), "'O''Neil'");
        assert_eq!(quote_sheet_name("A1"), "'A1'");
        assert_eq!(quote_sheet_name("2024"), "'2024'");
        assert_eq!(quote_sheet_name("RC"), "'RC'");
        assert_eq!(quote_sheet_name("ThuChi"), "ThuChi");
    }
}

/// Độ rộng cột mặc định của sheet (đơn vị ký tự), như Excel: `defaultColWidth`, hoặc `baseColWidth` + 0,71.
pub fn default_column_width(root: &Element) -> f64 {
    let format = root.child("sheetFormatPr");
    if let Some(width) = format
        .and_then(|f| f.attr("defaultColWidth"))
        .and_then(|v| v.parse::<f64>().ok())
    {
        return width;
    }
    let base = format
        .and_then(|f| f.attr("baseColWidth"))
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(8.0);
    base + 0.71
}

/// Bảo đảm các cột `columns` (đánh số từ 1) rộng ít nhất `min_width` ký tự; trả số cột đã nới.
/// Cột nằm trong một khoảng `<col min..max>` thì nới cả khoảng (giữ các cột cùng nhóm rộng như nhau).
pub fn ensure_min_column_width(
    root: &mut Element,
    columns: &std::collections::BTreeSet<u32>,
    min_width: f64,
) -> usize {
    let default = default_column_width(root);
    let mut widened = 0usize;
    for &column in columns {
        let existing = root.child("cols").and_then(|cols| {
            cols.children_named("col").position(|c| {
                let lo: u32 = c.attr("min").and_then(|v| v.parse().ok()).unwrap_or(0);
                let hi: u32 = c.attr("max").and_then(|v| v.parse().ok()).unwrap_or(0);
                (lo..=hi).contains(&column)
            })
        });
        match existing {
            Some(index) => {
                let cols = root.child_mut("cols").expect("vừa tìm thấy");
                let col = cols
                    .elements_mut()
                    .filter(|e| e.local() == "col")
                    .nth(index)
                    .expect("vừa tìm thấy");
                let width: f64 = col.attr("width").and_then(|v| v.parse().ok()).unwrap_or(default);
                // Cột ẩn giữ nguyên: người dùng cố ý giấu.
                if width < min_width && !col.attr("hidden").is_some_and(truthy) {
                    col.set_attr("width", num(min_width));
                    col.set_attr("customWidth", "1");
                    widened += 1;
                }
            }
            None if default < min_width => {
                let cols = root.child_or_insert_ordered("cols", super::schema::WORKSHEET);
                let name = cols.sibling_name("col");
                let position = cols.children.iter().position(|node| {
                    matches!(node, crate::xml::Node::Element(e)
                        if e.local() == "col"
                            && e.attr("min").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) > column)
                });
                let col = Element::new(name)
                    .with_attr("min", column.to_string())
                    .with_attr("max", column.to_string())
                    .with_attr("width", num(min_width))
                    .with_attr("customWidth", "1");
                match position {
                    Some(i) => cols.children.insert(i, crate::xml::Node::Element(col)),
                    None => cols.children.push(crate::xml::Node::Element(col)),
                }
                widened += 1;
            }
            None => {}
        }
    }
    widened
}

#[cfg(test)]
mod width_tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn widens_narrow_and_missing_columns_in_order() {
        let mut root = Element::new("worksheet")
            .with_child(Element::new("sheetFormatPr").with_attr("defaultRowHeight", "15"))
            .with_child(
                Element::new("cols")
                    .with_child(Element::new("col").with_attr("min", "1").with_attr("max", "1").with_attr("width", "5"))
                    .with_child(Element::new("col").with_attr("min", "5").with_attr("max", "6").with_attr("width", "20")),
            )
            .with_child(Element::new("sheetData"));
        let columns: BTreeSet<u32> = [1, 3, 5].into_iter().collect();
        assert_eq!(ensure_min_column_width(&mut root, &columns, 11.0), 2);
        let cols: Vec<(String, String)> = root
            .child("cols")
            .unwrap()
            .children_named("col")
            .map(|c| (c.attr("min").unwrap().to_string(), c.attr("width").unwrap().to_string()))
            .collect();
        assert_eq!(cols, [("1".into(), "11".into()), ("3".into(), "11".into()), ("5".into(), "20".into())]);
    }
}
