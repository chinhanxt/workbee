//! Thiết lập trang in của sheet: hướng, khổ giấy, thu phóng, lề, căn giữa, lặp dòng tiêu đề
//! (thay `_TLE_APPLYPRINTSETUPTOSHEET`, `_TLE_CALCAUTOFILLZOOM` của bản AutoIt).

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{ExcelFitMode, ExcelPrintOptions, Orientation, Outcome};
use crate::xml::{Element, Node};

use super::schema::{DEFAULT_MARGINS, SHEET_PR, WORKBOOK, WORKSHEET};
use super::sheets::{
    cm_to_inch, drop_if_empty, is_protected, num, page_margins, quote_sheet_name, target_sheets,
    truthy, workbook_part, SheetInfo,
};

const PRINT_TITLES: &str = "_xlnm.Print_Titles";
const PRINT_AREA: &str = "_xlnm.Print_Area";

/// Đọc chuỗi lặp tiêu đề người dùng nhập (`1`, `1:1`, `2:5`, `$2:$5`, `2-5`) thành (đầu, cuối).
/// Chuỗi rỗng trả `None` (xoá lặp tiêu đề).
pub fn parse_title_rows(raw: &str) -> Result<Option<(u32, u32)>> {
    let s: String = raw.chars().filter(|c| !c.is_whitespace() && *c != '$').collect();
    if s.is_empty() {
        return Ok(None);
    }
    let invalid = || {
        OfficeError::Invalid(format!(
            "Dòng tiêu đề \"{raw}\" không hợp lệ. Nhập dạng 1:1 hoặc 2:5."
        ))
    };
    let (a, b) = match s.split_once([':', '-']) {
        Some((a, b)) => (a, b),
        None => (s.as_str(), s.as_str()),
    };
    let a: u32 = a.parse().map_err(|_| invalid())?;
    let b: u32 = b.parse().map_err(|_| invalid())?;
    if a < 1 || b < 1 || a > 1_048_576 || b > 1_048_576 {
        return Err(invalid());
    }
    Ok(Some((a.min(b), a.max(b))))
}

/// Áp thiết lập trang in.
pub fn print_setup(pkg: &mut Package, o: &ExcelPrintOptions) -> Result<Outcome> {
    // Kiểm dòng tiêu đề trước khi sửa gì, để chuỗi sai không làm file sửa dở.
    let title_rows = if o.use_title_rows {
        Some(parse_title_rows(&o.title_rows)?)
    } else {
        None
    };
    let sheets = target_sheets(pkg, o.all_sheets)?;
    if sheets.is_empty() {
        return Ok(Outcome::unchanged("File không có sheet dữ liệu nào."));
    }
    let print_areas = defined_names_by_sheet(pkg, PRINT_AREA)?;
    let mut done = Vec::new();
    let mut skipped = Vec::new();
    for sheet in &sheets {
        let area = print_areas
            .iter()
            .find(|(idx, _)| *idx == sheet.index)
            .map(|(_, v)| v.clone());
        let applied = pkg.edit_xml(&sheet.part, |doc| {
            if is_protected(doc) {
                return Ok(false);
            }
            apply_to_sheet(&mut doc.root, o, area.as_deref());
            Ok(true)
        })?;
        if applied {
            done.push(sheet.clone());
        } else {
            skipped.push(sheet.name.clone());
        }
    }
    if let Some(rows) = title_rows {
        set_print_titles(pkg, &done, rows)?;
    }
    let mut message = format!("Đã áp dụng trang in cho {} sheet.", done.len());
    if !skipped.is_empty() {
        message.push_str(&format!(
            " Bỏ qua sheet đang khoá: {}.",
            skipped.join(", ")
        ));
    }
    if done.is_empty() {
        return Ok(Outcome::unchanged(message));
    }
    Ok(Outcome::modified(message))
}

fn apply_to_sheet(root: &mut Element, o: &ExcelPrintOptions, print_area: Option<&str>) {
    {
        let margins = page_margins(root);
        margins.set_attr("top", num(cm_to_inch(o.margins.top)));
        margins.set_attr("bottom", num(cm_to_inch(o.margins.bottom)));
        margins.set_attr("left", num(cm_to_inch(o.margins.left)));
        margins.set_attr("right", num(cm_to_inch(o.margins.right)));
        if o.header_footer_zero {
            margins.set_attr("header", "0");
            margins.set_attr("footer", "0");
        }
    }
    {
        let setup = root.child_or_insert_ordered("pageSetup", WORKSHEET);
        if let Some(orientation) = o.orientation {
            setup.set_attr(
                "orientation",
                match orientation {
                    Orientation::Portrait => "portrait",
                    Orientation::Landscape => "landscape",
                },
            );
        }
        if let Some(code) = o.paper.code() {
            setup.set_attr("paperSize", code.to_string());
        }
    }
    match o.fit {
        ExcelFitMode::Keep => {}
        ExcelFitMode::FitColumns => set_fit(root, Some((1, 0))),
        ExcelFitMode::FitRows => set_fit(root, Some((0, 1))),
        ExcelFitMode::FitSheet => set_fit(root, Some((1, 1))),
        ExcelFitMode::Actual => {
            set_fit(root, None);
            root.child_or_insert_ordered("pageSetup", WORKSHEET)
                .set_attr("scale", "100");
        }
        ExcelFitMode::AutoFillWidth => {
            let zoom = auto_fill_zoom(root, print_area);
            set_fit(root, None);
            root.child_or_insert_ordered("pageSetup", WORKSHEET)
                .set_attr("scale", zoom.to_string());
        }
    }
    {
        let options = root.child_or_insert_ordered("printOptions", WORKSHEET);
        set_flag(options, "horizontalCentered", o.center_horizontally);
        set_flag(options, "verticalCentered", o.center_vertically);
    }
    drop_if_empty(root, "printOptions");
}

fn set_flag(e: &mut Element, key: &str, on: bool) {
    if on {
        e.set_attr(key, "1");
    } else {
        e.remove_attr(key);
    }
}

/// Bật "Fit to" với (rộng, cao) trang — 0 nghĩa là tự do — hoặc tắt (`None`).
fn set_fit(root: &mut Element, fit: Option<(u32, u32)>) {
    match fit {
        Some((wide, tall)) => {
            let pr = root.child_or_insert_ordered("sheetPr", WORKSHEET);
            pr.child_or_insert_ordered("pageSetUpPr", SHEET_PR)
                .set_attr("fitToPage", "1");
            let setup = root.child_or_insert_ordered("pageSetup", WORKSHEET);
            setup.set_attr("fitToWidth", wide.to_string());
            setup.set_attr("fitToHeight", tall.to_string());
            setup.remove_attr("scale");
        }
        None => {
            if let Some(pr) = root.child_mut("sheetPr") {
                if let Some(setup_pr) = pr.child_mut("pageSetUpPr") {
                    setup_pr.remove_attr("fitToPage");
                }
                drop_if_empty(pr, "pageSetUpPr");
            }
            drop_if_empty(root, "sheetPr");
            if let Some(setup) = root.child_mut("pageSetup") {
                setup.remove_attr("fitToWidth");
                setup.remove_attr("fitToHeight");
            }
        }
    }
}

/// Đưa trang in về mặc định của Excel: 100%, khổ dọc A4, lề chuẩn, không căn giữa, bỏ lặp dòng tiêu đề.
pub fn reset_print(pkg: &mut Package, all_sheets: bool) -> Result<Outcome> {
    let sheets = target_sheets(pkg, all_sheets)?;
    if sheets.is_empty() {
        return Ok(Outcome::unchanged("File không có sheet dữ liệu nào."));
    }
    let mut done = Vec::new();
    let mut skipped = Vec::new();
    for sheet in &sheets {
        let applied = pkg.edit_xml(&sheet.part, |doc| {
            if is_protected(doc) {
                return Ok(false);
            }
            reset_sheet(&mut doc.root);
            Ok(true)
        })?;
        if applied {
            done.push(sheet.clone());
        } else {
            skipped.push(sheet.name.clone());
        }
    }
    clear_title_rows(pkg, &done)?;
    let mut message = format!("Đã khôi phục trang in mặc định cho {} sheet.", done.len());
    if !skipped.is_empty() {
        message.push_str(&format!(" Bỏ qua sheet đang khoá: {}.", skipped.join(", ")));
    }
    if done.is_empty() {
        return Ok(Outcome::unchanged(message));
    }
    Ok(Outcome::modified(message))
}

fn reset_sheet(root: &mut Element) {
    {
        let margins = page_margins(root);
        for (k, v) in DEFAULT_MARGINS {
            margins.set_attr(k, v);
        }
    }
    set_fit(root, None);
    {
        let setup = root.child_or_insert_ordered("pageSetup", WORKSHEET);
        // WHY giữ r:id: nó trỏ tới printerSettings của máy in, bỏ đi thì quan hệ thành mồ côi.
        setup.attrs.retain(|(k, _)| crate::xml::local(k) == "id");
        setup.set_attr("paperSize", "9");
        setup.set_attr("orientation", "portrait");
    }
    if let Some(options) = root.child_mut("printOptions") {
        options.remove_attr("horizontalCentered");
        options.remove_attr("verticalCentered");
    }
    drop_if_empty(root, "printOptions");
}

/// Giá trị các Name dựng sẵn (`_xlnm.*`) theo `localSheetId`.
fn defined_names_by_sheet(pkg: &Package, name: &str) -> Result<Vec<(usize, String)>> {
    let wb = pkg.xml(&workbook_part(pkg)?)?;
    let Some(names) = wb.root.child("definedNames") else {
        return Ok(Vec::new());
    };
    Ok(names
        .children_named("definedName")
        .filter(|d| d.attr("name").is_some_and(|n| n.eq_ignore_ascii_case(name)))
        .filter_map(|d| {
            let idx = d.attr("localSheetId")?.parse().ok()?;
            Some((idx, d.text()))
        })
        .collect())
}

/// Tách công thức theo dấu phẩy ngoài nháy đơn.
fn split_refs(formula: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in formula.chars() {
        match c {
            '\'' => {
                quoted = !quoted;
                current.push(c);
            }
            ',' if !quoted => parts.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}

/// Phần địa chỉ sau dấu `!` của một tham chiếu, bỏ `$`.
fn ref_body(reference: &str) -> String {
    let body = reference.rsplit_once('!').map_or(reference, |(_, b)| b);
    body.chars().filter(|c| *c != '$').collect()
}

/// Tham chiếu chỉ gồm cột (`$A:$B`): phần lặp cột của Print_Titles, phải giữ lại.
fn is_column_ref(reference: &str) -> bool {
    let body = ref_body(reference);
    !body.is_empty() && body.chars().all(|c| c.is_ascii_alphabetic() || c == ':')
}

/// Đặt dòng lặp tiêu đề cho các sheet; `None` xoá phần lặp dòng.
fn set_print_titles(pkg: &mut Package, sheets: &[SheetInfo], rows: Option<(u32, u32)>) -> Result<()> {
    if sheets.is_empty() {
        return Ok(());
    }
    let part = workbook_part(pkg)?;
    pkg.edit_xml(&part, |doc| {
        for sheet in sheets {
            update_title_name(&mut doc.root, sheet, rows);
        }
        drop_if_empty(&mut doc.root, "definedNames");
        Ok(())
    })
}

fn clear_title_rows(pkg: &mut Package, sheets: &[SheetInfo]) -> Result<()> {
    set_print_titles(pkg, sheets, None)
}

fn update_title_name(workbook: &mut Element, sheet: &SheetInfo, rows: Option<(u32, u32)>) {
    let local_id = sheet.index.to_string();
    let existing = workbook.child("definedNames").and_then(|names| {
        names
            .children_named("definedName")
            .find(|d| {
                d.attr("name").is_some_and(|n| n.eq_ignore_ascii_case(PRINT_TITLES))
                    && d.attr("localSheetId") == Some(local_id.as_str())
            })
            .map(Element::text)
    });
    if existing.is_none() && rows.is_none() {
        return;
    }
    let mut refs: Vec<String> = existing
        .as_deref()
        .map(split_refs)
        .unwrap_or_default()
        .into_iter()
        .filter(|r| is_column_ref(r))
        .collect();
    if let Some((first, last)) = rows {
        refs.push(format!("{}!${first}:${last}", quote_sheet_name(&sheet.name)));
    }
    let names = workbook.child_or_insert_ordered("definedNames", WORKBOOK);
    names.children.retain(|n| {
        !matches!(n, Node::Element(d) if d.local() == "definedName"
            && d.attr("name").is_some_and(|x| x.eq_ignore_ascii_case(PRINT_TITLES))
            && d.attr("localSheetId") == Some(local_id.as_str()))
    });
    if refs.is_empty() {
        return;
    }
    let name = Element::new(names.sibling_name("definedName"))
        .with_attr("name", PRINT_TITLES)
        .with_attr("localSheetId", local_id)
        .with_text(refs.join(","));
    names.children.push(Node::Element(name));
}

// ------------------------------------------------------------------ Auto-Fill Page Width

/// Phần trăm bề ngang khả dụng mà Auto-Fill nhắm tới.
const AUTO_FILL_PERCENT: f64 = 96.0;

/// Số thứ tự cột (A = 1) từ chữ cái đầu của địa chỉ ô.
pub fn column_index(reference: &str) -> Option<u32> {
    let mut col = 0u32;
    let mut any = false;
    for c in reference.chars() {
        if c == '$' {
            continue;
        }
        if c.is_ascii_alphabetic() {
            col = col * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1);
            any = true;
        } else {
            break;
        }
    }
    any.then_some(col)
}

/// Cột đầu/cuối có dữ liệu thật (ô có giá trị); ô trống chỉ có định dạng không tính.
fn data_columns(root: &Element) -> Option<(u32, u32)> {
    let data = root.child("sheetData")?;
    let mut range: Option<(u32, u32)> = None;
    for row in data.children_named("row") {
        let mut col = 0u32;
        for cell in row.children_named("c") {
            col = cell.attr("r").and_then(column_index).unwrap_or(col + 1);
            let has_value = cell
                .child("v")
                .map(|v| !v.text().is_empty())
                .or_else(|| cell.child("is").map(|i| !i.text().is_empty()))
                .unwrap_or(false);
            if has_value {
                range = Some(match range {
                    Some((a, b)) => (a.min(col), b.max(col)),
                    None => (col, col),
                });
            }
        }
    }
    range
}

/// Cột của vùng in (`'Sheet'!$A$1:$F$20,...`).
fn print_area_columns(area: &str) -> Option<(u32, u32)> {
    let mut range: Option<(u32, u32)> = None;
    for reference in split_refs(area) {
        let body = ref_body(&reference);
        for side in body.split(':') {
            if let Some(col) = column_index(side) {
                range = Some(match range {
                    Some((a, b)) => (a.min(col), b.max(col)),
                    None => (col, col),
                });
            }
        }
    }
    range
}

/// Độ rộng cột (đơn vị ký tự của Excel) ra pixel, theo công thức trong đặc tả OOXML với
/// chữ số rộng 7 px (Calibri 11).
fn width_to_px(width: f64) -> f64 {
    (((256.0 * width + (128.0f64 / 7.0).trunc()) / 256.0) * 7.0).trunc()
}

/// Độ rộng (pt) của các cột `first..=last`.
fn columns_width_pt(root: &Element, first: u32, last: u32) -> f64 {
    let format = root.child("sheetFormatPr");
    let default_px = match format.and_then(|f| f.attr("defaultColWidth")).and_then(|v| v.parse::<f64>().ok()) {
        Some(w) => width_to_px(w),
        None => {
            let base: f64 = format
                .and_then(|f| f.attr("baseColWidth"))
                .and_then(|v| v.parse().ok())
                .unwrap_or(8.0);
            // Cột mặc định: base chữ số + 5 px lề, làm tròn lên bội số của 8 px.
            ((base * 7.0 + 5.0) / 8.0).ceil() * 8.0
        }
    };
    let cols: Vec<(u32, u32, Option<f64>, bool)> = root
        .child("cols")
        .map(|c| {
            c.children_named("col")
                .filter_map(|col| {
                    let min = col.attr("min")?.parse().ok()?;
                    let max = col.attr("max")?.parse().ok()?;
                    let width = col.attr("width").and_then(|w| w.parse().ok());
                    let hidden = col.attr("hidden").is_some_and(truthy);
                    Some((min, max, width, hidden))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut px = 0.0;
    for index in first..=last {
        let spec = cols.iter().find(|(min, max, _, _)| (*min..=*max).contains(&index));
        px += match spec {
            Some((_, _, _, true)) => 0.0,
            Some((_, _, Some(w), false)) => width_to_px(*w),
            _ => default_px,
        };
    }
    px * 0.75
}

/// Kích thước giấy (cạnh ngắn, cạnh dài) theo cm, theo mã `paperSize`.
fn paper_cm(code: Option<u32>) -> (f64, f64) {
    match code {
        Some(8) => (29.7, 42.0),
        Some(1) => (21.59, 27.94),
        Some(5) => (21.59, 35.56),
        Some(11) => (14.8, 21.0),
        Some(12) => (25.7, 36.4),
        Some(13) => (18.2, 25.7),
        _ => (21.0, 29.7),
    }
}

/// Tỉ lệ in để bảng vừa khít chiều ngang trang (10–400%), như `_TLE_CALCAUTOFILLZOOM`.
fn auto_fill_zoom(root: &Element, print_area: Option<&str>) -> u32 {
    let Some((first, last)) = print_area.and_then(print_area_columns).or_else(|| data_columns(root)) else {
        return 100;
    };
    let table_pt = columns_width_pt(root, first, last);
    if table_pt <= 0.0 {
        return 100;
    }
    let setup = root.child("pageSetup");
    // WHY A4 khi không ghi: Excel lấy khổ mặc định của máy in, ở Việt Nam gần như luôn là A4.
    let code = setup.and_then(|s| s.attr("paperSize")).and_then(|v| v.parse().ok());
    let landscape = setup.and_then(|s| s.attr("orientation")) == Some("landscape");
    let (short, long) = paper_cm(code);
    let page_pt = (if landscape { long } else { short }) / 2.54 * 72.0;
    let margin = |key: &str| -> f64 {
        root.child("pageMargins")
            .and_then(|m| m.attr(key))
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.7)
            * 72.0
    };
    let available = page_pt - margin("left") - margin("right") - 14.0;
    if available <= 50.0 {
        return 100;
    }
    // WHY 96 thay vì 100: LibreOffice đo cột rộng hơn Excel khoảng 3%, in đúng 100% bề ngang thì cột
    // cuối tràn sang trang khác; chừa 4% để vừa cả hai.
    ((available / table_pt) * AUTO_FILL_PERCENT).trunc().clamp(10.0, 400.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Margins;

    #[test]
    fn parses_title_rows_like_original() {
        assert_eq!(parse_title_rows("1:1").unwrap(), Some((1, 1)));
        assert_eq!(parse_title_rows(" $5 - $2 ").unwrap(), Some((2, 5)));
        assert_eq!(parse_title_rows("3").unwrap(), Some((3, 3)));
        assert_eq!(parse_title_rows("").unwrap(), None);
        assert!(parse_title_rows("A1").is_err());
        assert!(parse_title_rows("0:2").is_err());
    }

    #[test]
    fn column_widths_follow_excel_pixels() {
        assert_eq!(width_to_px(9.140625), 64.0);
        assert_eq!(column_index("$AB$12"), Some(28));
        let root = Element::new("worksheet")
            .with_child(Element::new("cols").with_child(
                Element::new("col")
                    .with_attr("min", "2")
                    .with_attr("max", "3")
                    .with_attr("width", "20"),
            ));
        // Cột A mặc định 64 px, B và C mỗi cột trunc((5120+18)/256*7) = 140 px.
        assert_eq!(columns_width_pt(&root, 1, 3), (64.0 + 140.0 * 2.0) * 0.75);
    }

    #[test]
    fn auto_fill_scales_narrow_table_up() {
        let mut root = Element::new("worksheet").with_child(
            Element::new("sheetData").with_child(
                Element::new("row")
                    .with_attr("r", "1")
                    .with_child(
                        Element::new("c")
                            .with_attr("r", "A1")
                            .with_child(Element::new("v").with_text("1")),
                    )
                    .with_child(Element::new("c").with_attr("r", "B1").with_attr("s", "3"))
                    .with_child(
                        Element::new("c")
                            .with_attr("r", "C1")
                            .with_child(Element::new("v").with_text("5")),
                    ),
            ),
        );
        let o = ExcelPrintOptions {
            margins: Margins { top: 1.0, bottom: 1.0, left: 0.8, right: 0.8 },
            ..Default::default()
        };
        apply_to_sheet(&mut root, &o, None);
        let setup = root.child("pageSetup").unwrap();
        // A4 dọc 21 cm = 595.28 pt, trừ lề 2×22.68 pt và 14 pt = 535.9 pt; 3 cột mặc định = 144 pt;
        // 535.9 / 144 × 96 = 357.
        assert_eq!(setup.attr("scale"), Some("357"));
        assert_eq!(setup.attr("paperSize"), Some("9"));
        assert!(root.child("printOptions").unwrap().attr("horizontalCentered").is_some());
        let names: Vec<_> = root.elements().map(|e| e.name.clone()).collect();
        assert_eq!(names, ["sheetData", "printOptions", "pageMargins", "pageSetup"]);
    }

    #[test]
    fn print_titles_keep_column_part() {
        let mut wb = Element::new("workbook")
            .with_child(Element::new("sheets"))
            .with_child(Element::new("definedNames").with_child(
                Element::new("definedName")
                    .with_attr("name", PRINT_TITLES)
                    .with_attr("localSheetId", "1")
                    .with_text("'Bảng 1'!$A:$B,'Bảng 1'!$1:$1"),
            ));
        let sheet = SheetInfo { name: "Bảng 1".into(), part: String::new(), index: 1 };
        update_title_name(&mut wb, &sheet, Some((2, 5)));
        let names = wb.child("definedNames").unwrap();
        assert_eq!(names.children_named("definedName").count(), 1);
        assert_eq!(
            names.child("definedName").unwrap().text(),
            "'Bảng 1'!$A:$B,'Bảng 1'!$2:$5"
        );
        update_title_name(&mut wb, &sheet, None);
        assert_eq!(wb.child("definedNames").unwrap().child("definedName").unwrap().text(), "'Bảng 1'!$A:$B");
    }

    #[test]
    fn fit_modes_toggle_fit_to_page() {
        let mut root = Element::new("worksheet").with_child(Element::new("sheetData"));
        set_fit(&mut root, Some((1, 0)));
        assert_eq!(
            root.child("sheetPr").unwrap().child("pageSetUpPr").unwrap().attr("fitToPage"),
            Some("1")
        );
        assert_eq!(root.child("pageSetup").unwrap().attr("fitToHeight"), Some("0"));
        set_fit(&mut root, None);
        assert!(root.child("sheetPr").is_none());
    }
}
