//! Lớp nền của công cụ Excel nâng cao: địa chỉ ô, đọc giá trị như người dùng thấy, ghi ô,
//! chèn cột / xoá dòng kèm dịch chuyển mọi tham chiếu (gộp ô, định dạng có điều kiện, Name...).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use serde::Serialize;

use crate::error::{OfficeError, Result};
use crate::excel::{
    column_index, is_date_format, list_sheets, shared_strings_part, string_item_text, styles_part,
    workbook_part, SheetInfo,
};
use crate::package::Package;
use crate::xml::{Element, Node};

// ------------------------------------------------------------------ địa chỉ ô

/// Số cột (A = 1) → chữ cái (`1 → A`, `28 → AB`).
pub fn col_letters(mut n: u32) -> String {
    let mut out = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.push((b'A' + rem as u8) as char);
        n = (n - 1) / 26;
    }
    out.iter().rev().collect()
}

/// Chữ cái cột → số (`AB → 28`); `None` nếu không phải tên cột hợp lệ (A..XFD).
pub fn col_number(letters: &str) -> Option<u32> {
    let letters = letters.trim().trim_start_matches('$');
    if letters.is_empty() || letters.len() > 3 || !letters.chars().all(|c| c.is_ascii_alphabetic())
    {
        return None;
    }
    column_index(letters).filter(|n| *n <= 16_384)
}

/// `B12`/`$B$12` → (cột, dòng).
pub fn parse_ref(reference: &str) -> Option<(u32, u32)> {
    let r = reference.replace('$', "");
    let split = r.find(|c: char| c.is_ascii_digit())?;
    let col = col_number(&r[..split])?;
    let row: u32 = r[split..].parse().ok()?;
    (row > 0).then_some((col, row))
}

pub fn make_ref(col: u32, row: u32) -> String {
    format!("{}{row}", col_letters(col))
}

// ------------------------------------------------------------------ giá trị

/// Giá trị của một ô như người dùng thấy.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Value {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    /// Số ngày kiểu Excel (ô có định dạng ngày).
    Date(f64),
    Error(String),
}

impl Value {
    pub fn is_empty(&self) -> bool {
        match self {
            Value::Empty => true,
            Value::Text(t) => t.trim().is_empty(),
            _ => false,
        }
    }

    /// Chữ hiển thị: số gọn, ngày dd/mm/yyyy.
    pub fn display(&self, date1904: bool) -> String {
        match self {
            Value::Empty => String::new(),
            Value::Number(n) => format_number(*n),
            Value::Text(t) => t.clone(),
            Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
            Value::Date(serial) => match serial_to_ymd(*serial, date1904) {
                Some((y, m, d)) => format!("{d:02}/{m:02}/{y:04}"),
                None => format_number(*serial),
            },
            Value::Error(e) => e.clone(),
        }
    }
}

/// Số gọn như Excel hiện ở kiểu General: số nguyên không có phần thập phân, còn lại tối đa 10 chữ số lẻ.
pub fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    let s = format!("{n:.10}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Ngày Gregory → số ngày kể từ 1970-01-01.
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Số ngày kể từ 1970-01-01 → (năm, tháng, ngày).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Số ngày Excel → (năm, tháng, ngày). Hệ 1900 có ngày ảo 29/02/1900 (serial 60) như Excel.
pub fn serial_to_ymd(serial: f64, date1904: bool) -> Option<(i64, u32, u32)> {
    if !serial.is_finite() || !(0.0..=2_958_465.0).contains(&serial) {
        return None;
    }
    let whole = serial.floor() as i64;
    let epoch = if date1904 {
        days_from_civil(1904, 1, 1)
    } else if whole < 60 {
        days_from_civil(1899, 12, 31)
    } else {
        days_from_civil(1899, 12, 30)
    };
    if !date1904 && whole == 60 {
        return Some((1900, 2, 29));
    }
    if !date1904 && whole == 0 {
        return Some((1900, 1, 0));
    }
    Some(civil_from_days(epoch + whole))
}

// ------------------------------------------------------------------ workbook

/// Định dạng ngày có sẵn của Excel (bỏ các id chỉ có giờ).
fn builtin_is_date(id: u32) -> bool {
    matches!(id, 14..=17 | 22 | 27..=36 | 50..=58)
}

/// Một workbook đã mở cùng bảng chuỗi dùng chung và bảng xf kiểu ngày.
pub struct Book {
    pub pkg: Package,
    pub shared: Vec<String>,
    pub date_xfs: Vec<bool>,
    pub date1904: bool,
    pub sheets: Vec<SheetInfo>,
}

impl Book {
    pub fn open(path: &Path) -> Result<Book> {
        Book::from_package(Package::open(path)?)
    }

    pub fn from_package(pkg: Package) -> Result<Book> {
        let wb = pkg.xml(&workbook_part(&pkg)?)?;
        let date1904 = wb
            .root
            .child("workbookPr")
            .and_then(|p| p.attr("date1904"))
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let shared = match shared_strings_part(&pkg)? {
            Some(part) => pkg
                .xml(&part)?
                .root
                .children_named("si")
                .map(string_item_text)
                .collect(),
            None => Vec::new(),
        };
        let date_xfs = match styles_part(&pkg)? {
            Some(part) => {
                let styles = pkg.xml(&part)?;
                let custom: HashMap<u32, String> = styles
                    .root
                    .child("numFmts")
                    .map(|n| {
                        n.children_named("numFmt")
                            .filter_map(|f| {
                                Some((
                                    f.attr("numFmtId")?.parse().ok()?,
                                    f.attr("formatCode")?.to_string(),
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                styles
                    .root
                    .child("cellXfs")
                    .map(|x| {
                        x.children_named("xf")
                            .map(|xf| {
                                let id: u32 = xf
                                    .attr("numFmtId")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0);
                                match custom.get(&id) {
                                    Some(code) => is_date_format(code),
                                    None => builtin_is_date(id),
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            }
            None => Vec::new(),
        };
        let sheets = list_sheets(&pkg)?;
        Ok(Book {
            pkg,
            shared,
            date_xfs,
            date1904,
            sheets,
        })
    }

    /// Sheet theo tên; rỗng hoặc `"first"` = worksheet đầu tiên.
    pub fn sheet(&self, name: &str) -> Result<SheetInfo> {
        let name = name.trim();
        if name.is_empty() || name == "first" {
            return self
                .sheets
                .first()
                .cloned()
                .ok_or_else(|| OfficeError::Invalid("File không có sheet dữ liệu nào.".into()));
        }
        self.sheets
            .iter()
            .find(|s| s.name == name)
            .cloned()
            .ok_or_else(|| OfficeError::Invalid(format!("Không có sheet \"{name}\" trong file.")))
    }

    /// Giá trị của phần tử `<c>`.
    pub fn cell_value(&self, cell: &Element) -> Value {
        let kind = cell.attr("t").unwrap_or("n");
        let raw = cell.child("v").map(|v| v.text());
        match kind {
            "s" => raw
                .and_then(|v| v.trim().parse::<usize>().ok())
                .and_then(|i| self.shared.get(i).cloned())
                .map_or(Value::Empty, Value::Text),
            "inlineStr" => cell
                .child("is")
                .map_or(Value::Empty, |is| Value::Text(string_item_text(is))),
            "str" => raw.map_or(Value::Empty, Value::Text),
            "b" => raw.map_or(Value::Empty, |v| Value::Bool(v.trim() == "1")),
            "e" => raw.map_or(Value::Empty, Value::Error),
            _ => match raw.and_then(|v| v.trim().parse::<f64>().ok()) {
                Some(n) => {
                    let style: usize = cell.attr("s").and_then(|v| v.parse().ok()).unwrap_or(0);
                    if self.date_xfs.get(style).copied().unwrap_or(false) {
                        Value::Date(n)
                    } else {
                        Value::Number(n)
                    }
                }
                None => Value::Empty,
            },
        }
    }

    /// Đọc toàn bộ giá trị của một sheet.
    pub fn grid(&self, sheet: &SheetInfo) -> Result<Grid> {
        let doc = self.pkg.xml(&sheet.part)?;
        Ok(self.grid_of(&doc.root))
    }

    pub fn grid_of(&self, root: &Element) -> Grid {
        let mut grid = Grid::default();
        let Some(data) = root.child("sheetData") else {
            return grid;
        };
        let mut row_no = 0u32;
        for row in data.children_named("row") {
            row_no = row
                .attr("r")
                .and_then(|v| v.parse().ok())
                .unwrap_or(row_no + 1);
            let mut col = 0u32;
            for cell in row.children_named("c") {
                col = cell
                    .attr("r")
                    .and_then(parse_ref)
                    .map(|(c, _)| c)
                    .unwrap_or(col + 1);
                let value = self.cell_value(cell);
                if value.is_empty() {
                    continue;
                }
                grid.max_row = grid.max_row.max(row_no);
                grid.max_col = grid.max_col.max(col);
                grid.cells.entry(row_no).or_default().insert(col, value);
            }
        }
        grid
    }
}

/// Giá trị không rỗng của một sheet theo (dòng → cột → giá trị).
#[derive(Debug, Default, Clone)]
pub struct Grid {
    pub cells: BTreeMap<u32, BTreeMap<u32, Value>>,
    pub max_row: u32,
    pub max_col: u32,
}

impl Grid {
    pub fn get(&self, row: u32, col: u32) -> &Value {
        static EMPTY: Value = Value::Empty;
        self.cells
            .get(&row)
            .and_then(|r| r.get(&col))
            .unwrap_or(&EMPTY)
    }
}

// ------------------------------------------------------------------ ghi ô

/// Số dòng của phần tử `<row>` (mặc định theo vị trí).
fn row_number(row: &Element) -> Option<u32> {
    row.attr("r").and_then(|v| v.parse().ok())
}

/// Bảo đảm mọi `<row>`/`<c>` có `r` để chèn/xoá theo địa chỉ không bị lệch.
pub fn normalize_refs(root: &mut Element) {
    let Some(data) = root.child_mut("sheetData") else {
        return;
    };
    let mut row_no = 0u32;
    for row in data.elements_mut().filter(|e| e.local() == "row") {
        row_no = row_number(row).unwrap_or(row_no + 1);
        row.set_attr("r", row_no.to_string());
        let mut col = 0u32;
        for cell in row.elements_mut().filter(|e| e.local() == "c") {
            col = cell
                .attr("r")
                .and_then(parse_ref)
                .map(|(c, _)| c)
                .unwrap_or(col + 1);
            cell.set_attr("r", make_ref(col, row_no));
        }
    }
}

/// Phần tử `<c>` tại (cột, dòng); tạo dòng/ô theo đúng thứ tự nếu chưa có.
pub fn cell_mut(root: &mut Element, col: u32, row: u32) -> &mut Element {
    let data = root.child_or_insert_ordered("sheetData", crate::excel::WORKSHEET);
    let row_name = data.sibling_name("row");
    let row_index = match data.children.iter().position(
        |n| matches!(n, Node::Element(e) if e.local() == "row" && row_number(e) == Some(row)),
    ) {
        Some(i) => i,
        None => {
            let at = data
                .children
                .iter()
                .position(|n| matches!(n, Node::Element(e) if e.local() == "row" && row_number(e).is_some_and(|r| r > row)))
                .unwrap_or(data.children.len());
            data.children.insert(
                at,
                Node::Element(Element::new(row_name).with_attr("r", row.to_string())),
            );
            at
        }
    };
    let Node::Element(row_el) = &mut data.children[row_index] else {
        unreachable!("vừa tìm thấy phần tử row");
    };
    // WHY bỏ spans: đó chỉ là gợi ý tối ưu; ghi ô ngoài khoảng cũ mà giữ spans thì Excel có thể báo lỗi.
    row_el.remove_attr("spans");
    let cell_name = row_el.sibling_name("c");
    let reference = make_ref(col, row);
    let index = match row_el
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(e) if e.local() == "c" && e.attr("r").and_then(parse_ref).map(|(c, _)| c) == Some(col)))
    {
        Some(i) => i,
        None => {
            let at = row_el
                .children
                .iter()
                .position(|n| matches!(n, Node::Element(e) if e.local() == "c" && e.attr("r").and_then(parse_ref).is_some_and(|(c, _)| c > col)))
                .unwrap_or(row_el.children.len());
            row_el
                .children
                .insert(at, Node::Element(Element::new(cell_name).with_attr("r", reference)));
            at
        }
    };
    let Node::Element(cell) = &mut row_el.children[index] else {
        unreachable!("vừa tìm thấy phần tử c");
    };
    cell
}

/// Kiểu xf (`s`) đang dùng của ô, nếu có.
pub fn cell_style(root: &Element, col: u32, row: u32) -> Option<u32> {
    let data = root.child("sheetData")?;
    let row_el = data
        .children_named("row")
        .find(|r| row_number(r) == Some(row))?;
    let cell = row_el
        .children_named("c")
        .find(|c| c.attr("r").and_then(parse_ref).map(|(c, _)| c) == Some(col))?;
    cell.attr("s").and_then(|v| v.parse().ok())
}

/// Ghi giá trị vào ô (chữ ghi dạng inlineStr, không đụng bảng chuỗi dùng chung). `style`: đặt `s` mới;
/// `None` giữ kiểu cũ của ô.
pub fn set_cell(root: &mut Element, col: u32, row: u32, value: &Value, style: Option<u32>) {
    let cell = cell_mut(root, col, row);
    cell.remove_children(&["f", "v", "is"]);
    cell.remove_attr("t");
    if let Some(s) = style {
        if s == 0 {
            cell.remove_attr("s");
        } else {
            cell.set_attr("s", s.to_string());
        }
    }
    let v_name = cell.sibling_name("v");
    match value {
        Value::Empty => {}
        Value::Number(n) | Value::Date(n) => {
            cell.children.push(Node::Element(
                Element::new(v_name).with_text(format_number(*n)),
            ));
        }
        Value::Bool(b) => {
            cell.set_attr("t", "b");
            cell.children
                .push(Node::Element(Element::new(v_name).with_text(if *b {
                    "1"
                } else {
                    "0"
                })));
        }
        Value::Error(e) => {
            cell.set_attr("t", "e");
            cell.children
                .push(Node::Element(Element::new(v_name).with_text(e.clone())));
        }
        Value::Text(text) => {
            cell.set_attr("t", "inlineStr");
            let is = Element::new(cell.sibling_name("is")).with_child(
                Element::new(cell.sibling_name("t"))
                    .with_attr("xml:space", "preserve")
                    .with_text(text.clone()),
            );
            cell.children.push(Node::Element(is));
        }
    }
}

/// Đặt lại `dimension` theo các ô thực có.
pub fn refresh_dimension(root: &mut Element) {
    let mut range: Option<(u32, u32, u32, u32)> = None;
    if let Some(data) = root.child("sheetData") {
        for row in data.children_named("row") {
            for cell in row.children_named("c") {
                if let Some((c, r)) = cell.attr("r").and_then(parse_ref) {
                    range = Some(match range {
                        None => (c, r, c, r),
                        Some((c1, r1, c2, r2)) => (c1.min(c), r1.min(r), c2.max(c), r2.max(r)),
                    });
                }
            }
        }
    }
    let reference = match range {
        Some((c1, r1, c2, r2)) if (c1, r1) == (c2, r2) => make_ref(c1, r1),
        Some((c1, r1, c2, r2)) => format!("{}:{}", make_ref(c1, r1), make_ref(c2, r2)),
        None => "A1".to_string(),
    };
    root.child_or_insert_ordered("dimension", crate::excel::WORKSHEET)
        .set_attr("ref", reference);
}

// ------------------------------------------------------------------ dịch chuyển tham chiếu

/// Phép dịch chuyển: chèn cột hoặc xoá dòng.
#[derive(Debug, Clone)]
pub enum Shift {
    /// Chèn `count` cột trước cột `at`.
    InsertCols { at: u32, count: u32 },
    /// Xoá các dòng trong tập.
    DeleteRows(BTreeSet<u32>),
}

impl Shift {
    /// Ánh xạ chỉ số cột (`is_col`) hoặc dòng. `end`: điểm cuối của vùng (dòng bị xoá thì lùi về dòng
    /// còn lại trước đó); `None`: ô đơn (bị xoá thì mất).
    fn map(&self, index: u32, is_col: bool, end: Option<bool>) -> Option<u32> {
        match self {
            Shift::InsertCols { at, count } => Some(if is_col && index >= *at {
                index + count
            } else {
                index
            }),
            Shift::DeleteRows(rows) => {
                if is_col {
                    return Some(index);
                }
                let mut target = index;
                if rows.contains(&index) {
                    match end {
                        None => return None,
                        Some(false) => {
                            target = (index + 1..).take(1_048_577).find(|r| !rows.contains(r))?;
                        }
                        Some(true) => {
                            target = (1..index).rev().find(|r| !rows.contains(r))?;
                        }
                    }
                }
                let removed = rows.range(..target).count() as u32;
                Some(target - removed)
            }
        }
    }
}

/// Một đầu mút địa chỉ: cột và/hoặc dòng, kèm dấu `$`.
#[derive(Debug, Clone, Copy)]
struct Point {
    col: Option<(u32, bool)>,
    row: Option<(u32, bool)>,
}

fn parse_point(s: &str) -> Option<Point> {
    let mut rest = s;
    let mut col = None;
    let abs_c = rest.starts_with('$');
    let letters_start = usize::from(abs_c);
    let letters_len = rest[letters_start..]
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .count();
    if letters_len > 0 {
        col = Some((
            col_number(&rest[letters_start..letters_start + letters_len])?,
            abs_c,
        ));
        rest = &rest[letters_start + letters_len..];
    } else if abs_c {
        // "$" đứng trước số dòng.
    }
    let mut row = None;
    if !rest.is_empty() {
        let abs_r = rest.starts_with('$');
        let digits = &rest[usize::from(abs_r)..];
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        row = Some((digits.parse().ok()?, abs_r));
    }
    if letters_len == 0 && abs_c && row.is_none() {
        return None;
    }
    (col.is_some() || row.is_some()).then_some(Point { col, row })
}

fn format_point(p: Point) -> String {
    let mut out = String::new();
    if let Some((c, abs)) = p.col {
        if abs {
            out.push('$');
        }
        out.push_str(&col_letters(c));
    }
    if let Some((r, abs)) = p.row {
        if abs {
            out.push('$');
        }
        out.push_str(&r.to_string());
    }
    out
}

fn map_point(p: Point, shift: &Shift, end: Option<bool>) -> Option<Point> {
    Some(Point {
        col: match p.col {
            Some((c, abs)) => Some((shift.map(c, true, end)?, abs)),
            None => None,
        },
        row: match p.row {
            Some((r, abs)) => Some((shift.map(r, false, end)?, abs)),
            None => None,
        },
    })
}

/// Chuỗi không phải địa chỉ ô/vùng thuần (có hàm, tên, phép tính...).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotARef;

/// Dịch một vùng `A1` / `A1:C5` / `A:A` / `1:3`. `Ok(None)`: vùng bị xoá hết. `Err`: không phải địa chỉ.
pub fn shift_area(area: &str, shift: &Shift) -> std::result::Result<Option<String>, NotARef> {
    match area.split_once(':') {
        None => {
            let p = parse_point(area).ok_or(NotARef)?;
            Ok(map_point(p, shift, None).map(format_point))
        }
        Some((a, b)) => {
            let (pa, pb) = (
                parse_point(a).ok_or(NotARef)?,
                parse_point(b).ok_or(NotARef)?,
            );
            let (Some(na), Some(nb)) = (
                map_point(pa, shift, Some(false)),
                map_point(pb, shift, Some(true)),
            ) else {
                return Ok(None);
            };
            let inverted = matches!((na.row, nb.row), (Some((x, _)), Some((y, _))) if x > y);
            if inverted {
                return Ok(None);
            }
            Ok(Some(format!("{}:{}", format_point(na), format_point(nb))))
        }
    }
}

/// Dịch danh sách vùng cách nhau bởi khoảng trắng (`sqref`). `None` nếu mọi vùng bị xoá.
pub fn shift_sqref(sqref: &str, shift: &Shift) -> Option<String> {
    let kept: Vec<String> = sqref
        .split_whitespace()
        .filter_map(|a| shift_area(a, shift).ok().flatten())
        .collect();
    (!kept.is_empty()).then(|| kept.join(" "))
}

/// Tách công thức Name theo dấu phẩy ở mức ngoài cùng (tôn trọng tên sheet trong nháy).
fn split_top_level(formula: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut start = 0;
    for (i, c) in formula.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            ',' if !quoted => {
                parts.push(&formula[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&formula[start..]);
    parts
}

/// Tên sheet trong tham chiếu (`'Bảng lương'` → `Bảng lương`).
fn unquote_sheet(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        s[1..s.len() - 1].replace("''", "'")
    } else {
        s.to_string()
    }
}

/// Dịch công thức của một Name chỉ gồm tham chiếu (`'Sheet'!$A$1:$C$9,'Sheet'!$1:$1`) trỏ tới
/// `sheet`. `Err`: Name có hàm/công thức phức tạp trỏ tới sheet này (không dám đoán). `Ok(None)`: mất hết.
pub fn shift_name_formula(
    formula: &str,
    sheet: &str,
    shift: &Shift,
) -> std::result::Result<Option<String>, NotARef> {
    // Có hàm (dấu ngoặc) thì không còn là danh sách vùng thuần.
    if formula.contains('(') {
        return if formula_mentions_sheet(formula, sheet) {
            Err(NotARef)
        } else {
            Ok(Some(formula.to_string()))
        };
    }
    let mut out = Vec::new();
    let mut touched = false;
    for part in split_top_level(formula) {
        let trimmed = part.trim();
        let Some((sheet_part, area)) = trimmed.rsplit_once('!') else {
            out.push(trimmed.to_string());
            continue;
        };
        if unquote_sheet(sheet_part) != sheet {
            out.push(trimmed.to_string());
            continue;
        }
        touched = true;
        if let Some(a) = shift_area(area, shift)? {
            out.push(format!("{sheet_part}!{a}"));
        }
    }
    if !touched {
        return Ok(Some(formula.to_string()));
    }
    Ok((!out.is_empty()).then(|| out.join(",")))
}

/// Công thức có nhắc tới sheet `sheet` không (`Sheet1!`, `'Bảng lương'!`).
pub fn formula_mentions_sheet(formula: &str, sheet: &str) -> bool {
    let quoted = format!("'{}'!", sheet.replace('\'', "''"));
    if formula.contains(&quoted) {
        return true;
    }
    let plain = format!("{sheet}!");
    formula.match_indices(&plain).any(|(i, _)| {
        formula[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.'))
    })
}

/// Sheet có công thức không.
pub fn has_formulas(root: &Element) -> bool {
    root.child("sheetData").is_some_and(|d| {
        d.children_named("row")
            .any(|r| r.children_named("c").any(|c| c.child("f").is_some()))
    })
}

/// Mọi công thức của sheet.
pub fn formulas(root: &Element) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(d) = root.child("sheetData") {
        for r in d.children_named("row") {
            for c in r.children_named("c") {
                if let Some(f) = c.child("f") {
                    out.push(f.text());
                }
            }
        }
    }
    out
}

/// Lý do không thể dịch chuyển cấu trúc sheet một cách an toàn (công thức, bảng Excel, công thức của
/// sheet khác trỏ tới sheet này). `None`: an toàn.
pub fn structural_blocker(
    book: &Book,
    sheet: &SheetInfo,
    root: &Element,
) -> Result<Option<String>> {
    if has_formulas(root) {
        return Ok(Some("sheet có công thức".into()));
    }
    if root
        .child("tableParts")
        .is_some_and(|t| t.elements().count() > 0)
    {
        return Ok(Some("sheet có Bảng Excel (Table)".into()));
    }
    for other in &book.sheets {
        if other.part == sheet.part {
            continue;
        }
        let doc = book.pkg.xml(&other.part)?;
        if formulas(&doc.root)
            .iter()
            .any(|f| formula_mentions_sheet(f, &sheet.name))
        {
            return Ok(Some(format!(
                "sheet \"{}\" có công thức trỏ tới sheet này",
                other.name
            )));
        }
    }
    Ok(None)
}

/// Áp phép dịch chuyển lên mọi thứ trong sheet có địa chỉ (ô, độ rộng cột, gộp ô, định dạng có điều
/// kiện, kiểm tra dữ liệu, liên kết, lọc, ngắt trang, vùng chọn). Gọi `normalize_refs` trước.
pub fn apply_shift(root: &mut Element, shift: &Shift) {
    // Ô và dòng.
    if let Some(data) = root.child_mut("sheetData") {
        let mut kept = Vec::with_capacity(data.children.len());
        for node in std::mem::take(&mut data.children) {
            let Node::Element(mut row) = node else {
                kept.push(node);
                continue;
            };
            if row.local() != "row" {
                kept.push(Node::Element(row));
                continue;
            }
            let Some(r) = row_number(&row) else {
                kept.push(Node::Element(row));
                continue;
            };
            let Some(new_r) = shift.map(r, false, None) else {
                continue;
            };
            row.set_attr("r", new_r.to_string());
            row.remove_attr("spans");
            for cell in row.elements_mut().filter(|e| e.local() == "c") {
                if let Some((c, _)) = cell.attr("r").and_then(parse_ref) {
                    let new_c = shift.map(c, true, None).unwrap_or(c);
                    cell.set_attr("r", make_ref(new_c, new_r));
                }
            }
            kept.push(Node::Element(row));
        }
        data.children = kept;
    }
    // Độ rộng cột: chỉ chèn cột mới làm dịch.
    if let (Shift::InsertCols { at, count }, Some(cols)) = (shift, root.child_mut("cols")) {
        for col in cols.elements_mut().filter(|e| e.local() == "col") {
            let lo: u32 = col.attr("min").and_then(|v| v.parse().ok()).unwrap_or(0);
            let hi: u32 = col.attr("max").and_then(|v| v.parse().ok()).unwrap_or(0);
            if lo >= *at {
                col.set_attr("min", (lo + count).to_string());
            }
            if hi >= *at {
                col.set_attr("max", (hi + count).to_string());
            }
        }
    }
    // Gộp ô.
    if let Some(merges) = root.child_mut("mergeCells") {
        merges.children.retain_mut(|n| match n {
            Node::Element(m) if m.local() == "mergeCell" => {
                match m.attr("ref").map(|r| shift_area(r, shift)) {
                    Some(Ok(Some(r))) => {
                        m.set_attr("ref", r);
                        true
                    }
                    Some(Ok(None)) => false,
                    _ => true,
                }
            }
            _ => true,
        });
        crate::excel::set_count(merges);
        if merges.elements().count() == 0 {
            root.remove_children(&["mergeCells"]);
        }
    }
    // Danh sách vùng (sqref) của định dạng có điều kiện, kiểm tra dữ liệu, bỏ qua lỗi.
    for (container, item, attr) in [
        ("conditionalFormatting", "", "sqref"),
        ("dataValidations", "dataValidation", "sqref"),
        ("ignoredErrors", "ignoredError", "sqref"),
        ("hyperlinks", "hyperlink", "ref"),
    ] {
        if item.is_empty() {
            root.children.retain_mut(|n| match n {
                Node::Element(e) if e.local() == container => {
                    match e.attr(attr).map(|s| shift_sqref(s, shift)) {
                        Some(Some(s)) => {
                            e.set_attr(attr, s);
                            true
                        }
                        Some(None) => false,
                        None => true,
                    }
                }
                _ => true,
            });
            continue;
        }
        if let Some(parent) = root.child_mut(container) {
            parent.children.retain_mut(|n| match n {
                Node::Element(e) if e.local() == item => {
                    match e.attr(attr).map(|s| shift_sqref(s, shift)) {
                        Some(Some(s)) => {
                            e.set_attr(attr, s);
                            true
                        }
                        Some(None) => false,
                        None => true,
                    }
                }
                _ => true,
            });
            if parent.attr("count").is_some() {
                crate::excel::set_count(parent);
            }
            if parent.elements().count() == 0 {
                root.remove_children(&[container]);
            }
        }
    }
    if let Some(filter) = root.child_mut("autoFilter") {
        if let Some(Ok(Some(r))) = filter.attr("ref").map(|r| shift_area(r, shift)) {
            filter.set_attr("ref", r);
        }
    }
    // Ngắt trang theo dòng/cột.
    for (container, is_col) in [("rowBreaks", false), ("colBreaks", true)] {
        if let Some(breaks) = root.child_mut(container) {
            breaks.children.retain_mut(|n| match n {
                Node::Element(b) if b.local() == "brk" => {
                    match b
                        .attr("id")
                        .and_then(|v| v.parse::<u32>().ok())
                        .map(|id| shift.map(id, is_col, None))
                    {
                        Some(Some(id)) => {
                            b.set_attr("id", id.to_string());
                            true
                        }
                        Some(None) => false,
                        None => true,
                    }
                }
                _ => true,
            });
        }
    }
    // Vùng chọn và ô hiện hành: dịch, mất thì về A1.
    if let Some(views) = root.child_mut("sheetViews") {
        for view in views.elements_mut().filter(|e| e.local() == "sheetView") {
            for sel in view.elements_mut().filter(|e| e.local() == "selection") {
                let active = sel.attr("activeCell").map(|a| shift_area(a, shift));
                match active {
                    Some(Ok(Some(a))) => sel.set_attr("activeCell", a),
                    Some(_) => sel.set_attr("activeCell", "A1"),
                    None => {}
                }
                if let Some(s) = sel.attr("sqref").map(|s| shift_sqref(s, shift)) {
                    sel.set_attr("sqref", s.unwrap_or_else(|| "A1".into()));
                }
            }
        }
    }
    refresh_dimension(root);
}

/// Dịch các Name của workbook trỏ tới `sheet`. `Err` nếu có Name phức tạp trỏ tới sheet.
pub fn shift_defined_names(
    wb: &mut Element,
    sheet: &str,
    shift: &Shift,
) -> std::result::Result<(), String> {
    let Some(names) = wb.child_mut("definedNames") else {
        return Ok(());
    };
    // Kiểm trước, sửa sau: không để workbook sửa dở.
    let mut updates: Vec<Option<String>> = Vec::new();
    for name in names.children_named("definedName") {
        let formula = name.text();
        match shift_name_formula(&formula, sheet, shift) {
            Ok(v) => updates.push(v),
            Err(NotARef) if formula_mentions_sheet(&formula, sheet) => {
                return Err(format!(
                    "Tên vùng \"{}\" có công thức trỏ tới sheet này",
                    name.attr("name").unwrap_or_default()
                ));
            }
            Err(NotARef) => updates.push(Some(formula)),
        }
    }
    let mut i = 0;
    names.children.retain_mut(|n| match n {
        Node::Element(e) if e.local() == "definedName" => {
            let update = updates[i].take();
            i += 1;
            match update {
                Some(f) => {
                    e.set_text(f);
                    true
                }
                None => false,
            }
        }
        _ => true,
    });
    if names.elements().count() == 0 {
        wb.remove_children(&["definedNames"]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_letters_round_trip() {
        for (n, s) in [
            (1, "A"),
            (26, "Z"),
            (27, "AA"),
            (28, "AB"),
            (702, "ZZ"),
            (703, "AAA"),
            (16_384, "XFD"),
        ] {
            assert_eq!(col_letters(n), s);
            assert_eq!(col_number(s), Some(n));
        }
        assert_eq!(parse_ref("$AB$12"), Some((28, 12)));
        assert_eq!(col_number("A1"), None);
    }

    #[test]
    fn excel_serials_map_to_dates() {
        assert_eq!(serial_to_ymd(1.0, false), Some((1900, 1, 1)));
        assert_eq!(serial_to_ymd(59.0, false), Some((1900, 2, 28)));
        assert_eq!(serial_to_ymd(61.0, false), Some((1900, 3, 1)));
        assert_eq!(serial_to_ymd(45_626.0, false), Some((2024, 11, 30)));
        assert_eq!(serial_to_ymd(0.0, true), Some((1904, 1, 1)));
        assert_eq!(Value::Date(32_874.0).display(false), "01/01/1990");
    }

    #[test]
    fn insert_columns_shift_areas_and_names() {
        let shift = Shift::InsertCols { at: 3, count: 2 };
        assert_eq!(
            shift_area("$B$2:$D$9", &shift),
            Ok(Some("$B$2:$F$9".into()))
        );
        assert_eq!(shift_area("A:A", &shift), Ok(Some("A:A".into())));
        assert_eq!(shift_area("1:1", &shift), Ok(Some("1:1".into())));
        assert_eq!(
            shift_name_formula(
                "'Bảng lương'!$A$1:$D$50,'Bảng lương'!$1:$1",
                "Bảng lương",
                &shift
            ),
            Ok(Some("'Bảng lương'!$A$1:$F$50,'Bảng lương'!$1:$1".into()))
        );
        assert_eq!(
            shift_name_formula("Khac!$C$1", "Bảng lương", &shift),
            Ok(Some("Khac!$C$1".into()))
        );
        assert!(shift_name_formula("OFFSET('Bảng lương'!$A$1,0,0)", "Bảng lương", &shift).is_err());
    }

    #[test]
    fn delete_rows_shrink_or_drop_areas() {
        let shift = Shift::DeleteRows([3, 4, 8].into_iter().collect());
        assert_eq!(shift_area("A2", &shift), Ok(Some("A2".into())));
        assert_eq!(shift_area("A3", &shift), Ok(None));
        assert_eq!(shift_area("A5", &shift), Ok(Some("A3".into())));
        assert_eq!(shift_area("A1:C10", &shift), Ok(Some("A1:C7".into())));
        assert_eq!(shift_area("A3:B4", &shift), Ok(None));
        assert_eq!(shift_area("A3:B5", &shift), Ok(Some("A3:B3".into())));
        assert_eq!(shift_area("C:C", &shift), Ok(Some("C:C".into())));
        assert_eq!(shift_sqref("A3 B9", &shift), Some("B6".into()));
    }

    #[test]
    fn detects_formulas_that_mention_a_sheet() {
        assert!(formula_mentions_sheet(
            "SUM('Bảng lương'!A1:A9)",
            "Bảng lương"
        ));
        assert!(formula_mentions_sheet("Data!A1*2", "Data"));
        assert!(!formula_mentions_sheet("MyData!A1*2", "Data"));
    }

    #[test]
    fn set_cell_keeps_row_and_cell_order() {
        let mut root = Element::new("worksheet").with_child(Element::new("sheetData"));
        set_cell(&mut root, 3, 2, &Value::Text("c".into()), None);
        set_cell(&mut root, 1, 2, &Value::Number(5.0), None);
        set_cell(&mut root, 2, 1, &Value::Bool(true), None);
        let data = root.child("sheetData").unwrap();
        let rows: Vec<_> = data
            .children_named("row")
            .map(|r| r.attr("r").unwrap().to_string())
            .collect();
        assert_eq!(rows, ["1", "2"]);
        let cells: Vec<_> = data
            .children_named("row")
            .nth(1)
            .unwrap()
            .children_named("c")
            .map(|c| c.attr("r").unwrap().to_string())
            .collect();
        assert_eq!(cells, ["A2", "C2"]);
        refresh_dimension(&mut root);
        assert_eq!(root.child("dimension").unwrap().attr("ref"), Some("A1:C2"));
    }
}
