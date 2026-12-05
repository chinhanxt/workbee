//! `xl_column`: xử lý một cột của sheet (thay các lệnh theo vùng chọn của add-in VnTools):
//! tách họ tên, ghép cột, đọc số thành chữ, chuẩn hoá họ tên / số điện thoại, tính tuổi,
//! tô ô trùng, xoá dòng trống.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::excel::{
    ensure_min_column_width, ensure_styles, parse_dmy, push_counted, workbook_part,
};
use crate::task::{CaseMode, OutputMode};
use crate::vn;
use crate::xml::Element;

use super::model::{
    apply_shift, cell_style, col_letters, col_number, format_number, normalize_refs, serial_to_ymd,
    set_cell, shift_defined_names, structural_blocker, Book, Grid, Shift, Value,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnOp {
    /// Thêm 3 cột Họ | Đệm | Tên ngay sau cột.
    SplitName,
    /// Ghép các cột `options.columns` vào một cột mới sau cột.
    Join,
    /// Cột mới: số đọc thành chữ.
    NumberWords,
    /// Chuẩn hoá họ tên tại chỗ: bỏ khoảng trắng thừa, Hoa Đầu Mỗi Từ.
    ProperName,
    /// Chuẩn hoá số điện thoại Việt Nam tại chỗ.
    Phone,
    /// Cột mới: tuổi / thâm niên (năm tròn) tính từ cột ngày.
    Age,
    /// Tô nền vàng các ô trùng giá trị.
    Duplicates,
    /// Xoá các dòng trống hoàn toàn trong vùng dữ liệu.
    RemoveEmptyRows,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ColumnOptions {
    /// Cột cần ghép (chữ cái), theo thứ tự.
    pub columns: Vec<String>,
    /// Dấu nối khi ghép (mặc định một khoảng trắng).
    pub separator: Option<String>,
    /// Đọc số: thêm "đồng".
    pub currency: bool,
    /// Đọc số: thêm "chẵn".
    pub chan: bool,
    /// Tính tuổi đến ngày này (dd/mm/yyyy); trống = hôm nay.
    pub at: Option<String>,
    /// Tiêu đề cột mới (để trống dùng tên mặc định).
    pub header: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnArgs {
    pub path: PathBuf,
    /// Tên sheet; trống = sheet đầu.
    #[serde(default)]
    pub sheet: String,
    /// Cột (chữ cái, ví dụ `B`).
    #[serde(default)]
    pub column: String,
    /// Dòng tiêu đề (0 = không có).
    #[serde(default = "super::one")]
    pub header_row: u32,
    pub op: ColumnOp,
    #[serde(default)]
    pub options: ColumnOptions,
    #[serde(default)]
    pub output: OutputMode,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Duplicate {
    pub value: String,
    pub rows: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ColumnResult {
    /// File đã ghi; `None` khi không có gì để sửa.
    pub output: Option<PathBuf>,
    pub message: String,
    pub warnings: Vec<String>,
    pub duplicates: Vec<Duplicate>,
    /// Ô không xử lý được (`dòng 5: ...`).
    pub invalid: Vec<String>,
}

/// Một cột mới cần ghi: tiêu đề và giá trị theo dòng.
struct NewColumn {
    header: String,
    values: BTreeMap<u32, Value>,
    width: f64,
}

pub fn run(args: ColumnArgs) -> Result<ColumnResult> {
    let book = Book::open(&args.path)?;
    let sheet = book.sheet(&args.sheet)?;
    let mut doc = book.pkg.xml(&sheet.part)?;
    normalize_refs(&mut doc.root);
    let grid = book.grid_of(&doc.root);
    let column = if args.op == ColumnOp::RemoveEmptyRows {
        col_number(&args.column).unwrap_or(1)
    } else {
        col_number(&args.column).ok_or_else(|| {
            OfficeError::Invalid(format!(
                "\"{}\" không phải tên cột (A, B, AB...).",
                args.column
            ))
        })?
    };
    let first = args.header_row + 1;
    let data_rows: Vec<u32> = (first..=grid.max_row).collect();
    let mut result = ColumnResult {
        output: None,
        message: String::new(),
        warnings: Vec::new(),
        duplicates: Vec::new(),
        invalid: Vec::new(),
    };
    let date1904 = book.date1904;
    let o = &args.options;

    // Các việc thêm cột mới.
    let new_columns: Option<Vec<NewColumn>> = match args.op {
        ColumnOp::SplitName => {
            let mut cols: Vec<NewColumn> = ["Họ", "Đệm", "Tên"]
                .iter()
                .map(|h| NewColumn {
                    header: h.to_string(),
                    values: BTreeMap::new(),
                    width: 12.0,
                })
                .collect();
            for &r in &data_rows {
                let text = vn::clean_spaces(&grid.get(r, column).display(date1904));
                if text.is_empty() {
                    continue;
                }
                let (h, d, t) = vn::split_name(&text);
                for (c, part) in cols.iter_mut().zip([h, d, t]) {
                    if !part.is_empty() {
                        c.values.insert(r, Value::Text(part));
                    }
                }
            }
            Some(cols)
        }
        ColumnOp::Join => {
            let sources: Vec<u32> = if o.columns.is_empty() {
                return Err(OfficeError::Invalid(
                    "Chọn ít nhất hai cột cần ghép.".into(),
                ));
            } else {
                o.columns
                    .iter()
                    .map(|c| {
                        col_number(c).ok_or_else(|| {
                            OfficeError::Invalid(format!("\"{c}\" không phải tên cột."))
                        })
                    })
                    .collect::<Result<_>>()?
            };
            let sep = o.separator.clone().unwrap_or_else(|| " ".into());
            let mut values = BTreeMap::new();
            for &r in &data_rows {
                let parts: Vec<String> = sources
                    .iter()
                    .map(|c| vn::clean_spaces(&grid.get(r, *c).display(date1904)))
                    .filter(|s| !s.is_empty())
                    .collect();
                if !parts.is_empty() {
                    values.insert(r, Value::Text(parts.join(&sep)));
                }
            }
            Some(vec![NewColumn {
                header: o
                    .header
                    .clone()
                    .filter(|h| !h.trim().is_empty())
                    .unwrap_or_else(|| "Ghép".into()),
                values,
                width: 30.0,
            }])
        }
        ColumnOp::NumberWords => {
            let mut values = BTreeMap::new();
            for &r in &data_rows {
                let raw = match grid.get(r, column) {
                    Value::Number(n) => format_number(*n),
                    Value::Text(t) => t.trim().to_string(),
                    Value::Empty => continue,
                    other => other.display(date1904),
                };
                match vn::number_to_words(
                    &raw,
                    vn::NumberWords {
                        currency: o.currency,
                        chan: o.chan,
                    },
                ) {
                    Ok(words) => {
                        values.insert(r, Value::Text(words));
                    }
                    Err(e) => result.invalid.push(format!("dòng {r}: {raw} ({e})")),
                }
            }
            Some(vec![NewColumn {
                header: o
                    .header
                    .clone()
                    .filter(|h| !h.trim().is_empty())
                    .unwrap_or_else(|| "Bằng chữ".into()),
                values,
                width: 45.0,
            }])
        }
        ColumnOp::Age => {
            let at = match o.at.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(s) => parse_dmy(s).ok_or_else(|| {
                    OfficeError::Invalid(format!("Ngày tính \"{s}\" không đúng dạng dd/mm/yyyy."))
                })?,
                None => {
                    let (d, m, y) = vn::today_vietnam();
                    (y, i64::from(m), i64::from(d))
                }
            };
            let mut values = BTreeMap::new();
            for &r in &data_rows {
                let value = grid.get(r, column);
                let ymd = match value {
                    Value::Date(n) | Value::Number(n) => {
                        serial_to_ymd(*n, date1904).map(|(y, m, d)| (y, i64::from(m), i64::from(d)))
                    }
                    Value::Text(t) => parse_dmy(t.trim()),
                    _ => continue,
                };
                let Some((y, m, d)) = ymd else {
                    result.invalid.push(format!(
                        "dòng {r}: \"{}\" không phải ngày",
                        value.display(date1904)
                    ));
                    continue;
                };
                let mut years = at.0 - y;
                if (at.1, at.2) < (m, d) {
                    years -= 1;
                }
                if years < 0 {
                    result.invalid.push(format!("dòng {r}: ngày sau ngày tính"));
                    continue;
                }
                values.insert(r, Value::Number(years as f64));
            }
            Some(vec![NewColumn {
                header: o
                    .header
                    .clone()
                    .filter(|h| !h.trim().is_empty())
                    .unwrap_or_else(|| "Tuổi".into()),
                values,
                width: 8.0,
            }])
        }
        _ => None,
    };

    let Book { mut pkg, .. } = book;
    let wb_part = workbook_part(&pkg)?;
    let mut wb = pkg.xml(&wb_part)?;
    let mut wb_changed = false;

    match (args.op, new_columns) {
        (_, Some(cols)) => {
            let count = cols.len() as u32;
            let check_book = Book::from_package(pkg.clone())?;
            let blocker = structural_blocker(&check_book, &sheet, &doc.root)?;
            let shift = Shift::InsertCols {
                at: column + 1,
                count,
            };
            let mut wb_try = wb.clone();
            let names = shift_defined_names(&mut wb_try.root, &sheet.name, &shift);
            let start = match (blocker, names) {
                (None, Ok(())) => {
                    apply_shift(&mut doc.root, &shift);
                    wb = wb_try;
                    wb_changed = true;
                    column + 1
                }
                (reason, names) => {
                    let reason = reason.unwrap_or_else(|| names.err().unwrap_or_default());
                    // WHY tính cả vùng gộp: cột trống ngay sau dữ liệu có thể nằm trong ô gộp (tiêu đề) và bị che.
                    let start = grid.max_col.max(max_merged_col(&doc.root)) + 1;
                    result.warnings.push(format!(
                        "Không chèn cột vì {reason}; kết quả ghi vào cột trống {}{}.",
                        col_letters(start),
                        if count > 1 {
                            format!("–{}", col_letters(start + count - 1))
                        } else {
                            String::new()
                        }
                    ));
                    start
                }
            };
            let text_style = matches!(args.op, ColumnOp::SplitName | ColumnOp::Join);
            let mut written = 0usize;
            let mut targets = BTreeSet::new();
            for (i, c) in cols.iter().enumerate() {
                let target = start + i as u32;
                targets.insert(target);
                if args.header_row > 0 {
                    let style = cell_style(&doc.root, column, args.header_row);
                    set_cell(
                        &mut doc.root,
                        target,
                        args.header_row,
                        &Value::Text(c.header.clone()),
                        style,
                    );
                }
                for (&r, v) in &c.values {
                    let style = if text_style {
                        cell_style(&doc.root, column, r)
                    } else {
                        None
                    };
                    set_cell(&mut doc.root, target, r, v, style);
                    written += 1;
                }
                ensure_min_column_width(&mut doc.root, &[target].into_iter().collect(), c.width);
            }
            super::model::refresh_dimension(&mut doc.root);
            let letters: Vec<String> = targets.iter().map(|c| col_letters(*c)).collect();
            result.message = format!(
                "Đã ghi {written} ô vào cột {} của sheet \"{}\".",
                letters.join(", "),
                sheet.name
            );
        }
        (ColumnOp::ProperName | ColumnOp::Phone, None) => {
            let mut changed = 0usize;
            for &r in &data_rows {
                let value = grid.get(r, column).clone();
                let new = match args.op {
                    ColumnOp::ProperName => match &value {
                        Value::Text(t) => {
                            let fixed = vn::change_case(&vn::clean_spaces(t), CaseMode::Title);
                            (fixed != *t).then_some(fixed)
                        }
                        _ => None,
                    },
                    _ => {
                        let raw = match &value {
                            Value::Number(n) => format_number(*n),
                            Value::Text(t) => t.clone(),
                            Value::Empty => continue,
                            other => other.display(date1904),
                        };
                        match normalize_phone(&raw) {
                            Some(p) if Value::Text(p.clone()) != value => Some(p),
                            Some(_) => None,
                            None => {
                                result.invalid.push(format!("dòng {r}: {raw}"));
                                None
                            }
                        }
                    }
                };
                if let Some(text) = new {
                    set_cell(&mut doc.root, column, r, &Value::Text(text), None);
                    changed += 1;
                }
            }
            result.message = format!(
                "Đã sửa {changed} ô ở cột {} của sheet \"{}\".",
                col_letters(column),
                sheet.name
            );
            if changed == 0 {
                return Ok(result);
            }
        }
        (ColumnOp::Duplicates, None) => {
            result.duplicates = find_duplicates(&grid, column, &data_rows, date1904);
            if result.duplicates.is_empty() {
                result.message = format!("Cột {} không có giá trị trùng.", col_letters(column));
                return Ok(result);
            }
            let styles_name = ensure_styles(&mut pkg)?;
            let mut styles = pkg.xml(&styles_name)?;
            let mut mapping: HashMap<u32, u32> = HashMap::new();
            let fill_id = add_yellow_fill(&mut styles.root);
            let mut painted = 0usize;
            for dup in &result.duplicates {
                for &r in &dup.rows {
                    let old = cell_style(&doc.root, column, r).unwrap_or(0);
                    let new = *mapping
                        .entry(old)
                        .or_insert_with(|| clone_xf_with_fill(&mut styles.root, old, fill_id));
                    let cell = super::model::cell_mut(&mut doc.root, column, r);
                    cell.set_attr("s", new.to_string());
                    painted += 1;
                }
            }
            pkg.set_xml(&styles_name, &styles);
            result.message = format!(
                "Tô vàng {painted} ô thuộc {} giá trị trùng ở cột {}.",
                result.duplicates.len(),
                col_letters(column)
            );
        }
        (ColumnOp::RemoveEmptyRows, None) => {
            let check_book = Book::from_package(pkg.clone())?;
            if let Some(reason) = structural_blocker(&check_book, &sheet, &doc.root)? {
                return Err(OfficeError::Invalid(format!(
                    "Không xoá dòng trống vì {reason}: xoá dòng sẽ làm lệch địa chỉ trong công thức. Hãy xoá bằng Excel."
                )));
            }
            let first_row = grid.cells.keys().next().copied().unwrap_or(1);
            let merged = merged_rows(&doc.root);
            let empty: BTreeSet<u32> = (first_row..=grid.max_row)
                .filter(|r| !grid.cells.contains_key(r) && !merged.contains(r))
                .collect();
            if empty.is_empty() {
                result.message = format!(
                    "Sheet \"{}\" không có dòng trống trong vùng dữ liệu.",
                    sheet.name
                );
                return Ok(result);
            }
            let shift = Shift::DeleteRows(empty.clone());
            shift_defined_names(&mut wb.root, &sheet.name, &shift).map_err(|reason| {
                OfficeError::Invalid(format!("Không xoá dòng trống vì {reason}."))
            })?;
            wb_changed = true;
            apply_shift(&mut doc.root, &shift);
            if doc.root.child("drawing").is_some() || doc.root.child("legacyDrawing").is_some() {
                result
                    .warnings
                    .push("Sheet có hình/biểu đồ/bình luận: vị trí của chúng không dịch theo dòng đã xoá.".into());
            }
            result.message = format!(
                "Đã xoá {} dòng trống ở sheet \"{}\".",
                empty.len(),
                sheet.name
            );
        }
        (op, None) => {
            return Err(OfficeError::Invalid(format!(
                "Thao tác {op:?} cần tạo cột mới."
            )));
        }
    }

    pkg.set_xml(&sheet.part, &doc);
    if wb_changed {
        pkg.set_xml(&wb_part, &wb);
    }
    // WHY bỏ calcChain: chuỗi tính toán ghi địa chỉ ô; dịch cột/dòng làm nó lệch và Excel báo "sửa file".
    drop_calc_chain(&mut pkg, &wb_part)?;
    result.output = Some(super::save(&pkg, &args.path, args.output)?);
    Ok(result)
}

/// Số điện thoại Việt Nam chuẩn (`0xxxxxxxxx`); `None` nếu không hợp lệ.
pub fn normalize_phone(raw: &str) -> Option<String> {
    let mut s: String = raw
        .chars()
        .filter(|c| !matches!(c, ' ' | '.' | '-' | '(' | ')' | '\u{a0}' | '\''))
        .collect();
    if let Some(rest) = s.strip_prefix("+84") {
        s = format!("0{rest}");
    } else if s.starts_with("84") && s.len() == 11 {
        s = format!("0{}", &s[2..]);
    } else if s.len() == 9 && !s.starts_with('0') {
        // Ô kiểu số làm mất số 0 đầu.
        s = format!("0{s}");
    }
    if !s.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mobile = s.len() == 10
        && s.starts_with('0')
        && matches!(s.as_bytes()[1], b'3' | b'5' | b'7' | b'8' | b'9');
    let landline = s.len() == 11 && s.starts_with("02");
    (mobile || landline).then_some(s)
}

/// Nhóm các dòng có cùng giá trị (bỏ khoảng trắng, không phân biệt hoa/thường).
fn find_duplicates(grid: &Grid, column: u32, rows: &[u32], date1904: bool) -> Vec<Duplicate> {
    let mut groups: BTreeMap<String, (String, Vec<u32>)> = BTreeMap::new();
    for &r in rows {
        let shown = grid.get(r, column).display(date1904);
        let key: String = shown
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_lowercase();
        if key.is_empty() {
            continue;
        }
        groups
            .entry(key)
            .or_insert_with(|| (shown.trim().to_string(), Vec::new()))
            .1
            .push(r);
    }
    let mut out: Vec<Duplicate> = groups
        .into_values()
        .filter(|(_, rows)| rows.len() > 1)
        .map(|(value, rows)| Duplicate { value, rows })
        .collect();
    out.sort_by_key(|d| d.rows[0]);
    out
}

/// Thêm nền vàng đặc vào `fills`, trả id.
pub(crate) fn add_yellow_fill(styles: &mut Element) -> u32 {
    let fills = styles.child_or_insert_ordered("fills", crate::excel::STYLESHEET);
    let p = fills.prefix().to_string();
    let q = |n: &str| {
        if p.is_empty() {
            n.to_string()
        } else {
            format!("{p}:{n}")
        }
    };
    let fill = Element::new(q("fill")).with_child(
        Element::new(q("patternFill"))
            .with_attr("patternType", "solid")
            .with_child(Element::new(q("fgColor")).with_attr("rgb", "FFFFFF00"))
            .with_child(Element::new(q("bgColor")).with_attr("indexed", "64")),
    );
    push_counted(fills, fill) as u32
}

/// Nhân bản xf `index` của `cellXfs` với nền `fill_id`, trả chỉ số xf mới.
pub(crate) fn clone_xf_with_fill(styles: &mut Element, index: u32, fill_id: u32) -> u32 {
    let xfs = styles.child_or_insert_ordered("cellXfs", crate::excel::STYLESHEET);
    let name = xfs.sibling_name("xf");
    let mut xf = xfs
        .children_named("xf")
        .nth(index as usize)
        .cloned()
        .unwrap_or_else(|| {
            Element::new(name)
                .with_attr("numFmtId", "0")
                .with_attr("fontId", "0")
                .with_attr("fillId", "0")
                .with_attr("borderId", "0")
                .with_attr("xfId", "0")
        });
    xf.set_attr("fillId", fill_id.to_string());
    xf.set_attr("applyFill", "1");
    push_counted(xfs, xf) as u32
}

/// Các dòng nằm trong vùng gộp ô (không coi là dòng trống).
fn merged_rows(root: &Element) -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    if let Some(merges) = root.child("mergeCells") {
        for m in merges.children_named("mergeCell") {
            if let Some((a, b)) = m.attr("ref").and_then(|r| r.split_once(':')) {
                if let (Some((_, r1)), Some((_, r2))) =
                    (super::model::parse_ref(a), super::model::parse_ref(b))
                {
                    out.extend(r1..=r2);
                }
            }
        }
    }
    out
}

/// Cột cuối cùng thuộc một vùng gộp ô.
fn max_merged_col(root: &Element) -> u32 {
    root.child("mergeCells")
        .map(|m| {
            m.children_named("mergeCell")
                .filter_map(|c| {
                    c.attr("ref")?
                        .split(':')
                        .next_back()
                        .and_then(super::model::parse_ref)
                })
                .map(|(c, _)| c)
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
}

/// Bỏ calcChain (Excel tự dựng lại khi mở).
pub(crate) fn drop_calc_chain(pkg: &mut crate::package::Package, wb_part: &str) -> Result<()> {
    let rels = pkg.relationships(wb_part)?;
    for rel in rels.iter().filter(|r| r.rel_type.ends_with("/calcChain")) {
        pkg.remove(&rel.target);
        pkg.remove_override(&rel.target)?;
        pkg.remove_relationship(wb_part, &rel.id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_are_normalized() {
        assert_eq!(
            normalize_phone("0912 345 678").as_deref(),
            Some("0912345678")
        );
        assert_eq!(
            normalize_phone("+84 912.345.678").as_deref(),
            Some("0912345678")
        );
        assert_eq!(
            normalize_phone("84912345678").as_deref(),
            Some("0912345678")
        );
        assert_eq!(normalize_phone("912345678").as_deref(), Some("0912345678"));
        assert_eq!(
            normalize_phone("028 3829 1234").as_deref(),
            Some("02838291234")
        );
        assert_eq!(normalize_phone("0123"), None);
        assert_eq!(normalize_phone("0912abc678"), None);
    }
}
