//! `xl_reconcile`: đối chiếu hai bảng Excel theo cột mã (bảng giá cũ ↔ mới, sổ kho ↔ kiểm kê, danh sách A ↔ B).
//! Tự chọn cột mã chung (giá trị không trùng, ưu tiên tên có "mã/ID/SKU/CCCD"), so mọi cột trùng tên,
//! tính chênh lệch số. Kết quả: tệp Excel gồm Tổng quan, Khác nhau, Chỉ có ở A, Chỉ có ở B, Mã trùng.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::vn;

use super::model::{Book, Grid, Value};
use super::writer::{build_workbook, NewSheet};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Side {
    pub path: PathBuf,
    #[serde(default)]
    pub sheet: String,
    #[serde(default = "super::one")]
    pub header_row: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileArgs {
    pub a: Side,
    pub b: Side,
    /// Tiêu đề cột mã; trống = tự chọn.
    #[serde(default)]
    pub key: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub key: String,
    pub column: String,
    pub a: String,
    pub b: String,
    /// B − A khi cả hai là số.
    pub delta: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileResult {
    pub output: PathBuf,
    pub key: String,
    pub compared: Vec<String>,
    pub matched: usize,
    pub changed_rows: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub duplicate_keys: usize,
    /// Tối đa 200 thay đổi đầu để hiện trong app.
    pub changes: Vec<Change>,
    pub message: String,
}

struct Table {
    name: String,
    headers: Vec<String>,
    rows: Vec<Vec<Value>>,
    date1904: bool,
}

fn fold(s: &str) -> String {
    vn::remove_diacritics(&vn::clean_spaces(s)).to_lowercase()
}

fn load(side: &Side) -> Result<Table> {
    let book = Book::open(&side.path)?;
    let sheet = book.sheet(&side.sheet)?;
    let grid: Grid = book.grid(&sheet)?;
    let h = side.header_row.max(1);
    let headers: Vec<String> = (1..=grid.max_col).map(|c| vn::clean_spaces(&grid.get(h, c).display(book.date1904))).collect();
    let rows = (h + 1..=grid.max_row)
        .filter(|r| grid.cells.contains_key(r))
        .map(|r| (1..=grid.max_col).map(|c| grid.get(r, c).clone()).collect())
        .collect();
    let stem = side.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Table { name: format!("{stem} › {}", sheet.name), headers, rows, date1904: book.date1904 })
}

/// Khoá so: bỏ khoảng trắng, không phân biệt hoa thường; số theo giá trị ("001" ≠ "1" vẫn giữ vì là chữ).
fn key_of(v: &Value, date1904: bool) -> String {
    fold(&v.display(date1904)).chars().filter(|c| !c.is_whitespace()).collect()
}

fn number_of(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) | Value::Date(n) => Some(*n),
        Value::Text(t) => super::audit::text_number(t),
        _ => None,
    }
}

/// Cột mã: chung tên ở hai bảng, ≥ 95% ô có và không trùng ở cả hai; ưu tiên tên kiểu mã.
fn pick_key(a: &Table, b: &Table, wanted: &str) -> Result<(usize, usize)> {
    let common: Vec<(usize, usize)> = a
        .headers
        .iter()
        .enumerate()
        .filter(|(_, h)| !h.is_empty())
        .filter_map(|(i, h)| b.headers.iter().position(|x| fold(x) == fold(h)).map(|j| (i, j)))
        .collect();
    if common.is_empty() {
        return Err(OfficeError::Invalid("Hai bảng không có cột nào trùng tên tiêu đề. Kiểm tra dòng tiêu đề.".into()));
    }
    if !wanted.trim().is_empty() {
        return common
            .into_iter()
            .find(|(i, _)| fold(&a.headers[*i]) == fold(wanted))
            .ok_or_else(|| OfficeError::Invalid(format!("Không có cột \"{wanted}\" ở cả hai bảng.")));
    }
    // Tỉ lệ (có dữ liệu, không trùng) theo phần trăm.
    let shares = |t: &Table, col: usize| {
        let keys: Vec<String> = t.rows.iter().map(|r| key_of(r.get(col).unwrap_or(&Value::Empty), t.date1904)).collect();
        let filled = keys.iter().filter(|k| !k.is_empty()).count();
        let distinct = keys.iter().filter(|k| !k.is_empty()).collect::<std::collections::HashSet<_>>().len();
        (filled * 100 / t.rows.len().max(1), distinct * 100 / filled.max(1))
    };
    let named = |h: &str| {
        let f = format!(" {} ", fold(h));
        [" ma ", " id ", " sku ", " cccd ", " cmnd ", " so hieu ", " ma so "].iter().any(|k| f.contains(k)) || f.trim().starts_with("ma ")
    };
    // Cột tên kiểu mã được chấp nhận dù vài mã nhập trùng (≥ 90%) — chính mã trùng là thứ cần báo;
    // cột khác phải gần như không trùng (≥ 98%) mới được dùng làm mã.
    let ok = |t: &Table, col: usize, named: bool| {
        let (filled, distinct) = shares(t, col);
        filled >= 95 && distinct >= if named { 90 } else { 98 }
    };
    let mut good: Vec<(usize, usize)> = common
        .into_iter()
        .filter(|(i, j)| {
            let n = named(&a.headers[*i]);
            ok(a, *i, n) && ok(b, *j, n)
        })
        .collect();
    good.sort_by_key(|(i, _)| (!named(&a.headers[*i]), *i));
    good.first().copied().ok_or_else(|| OfficeError::Invalid("Không tự tìm được cột mã (cột chung có giá trị không trùng). Hãy chọn cột mã.".into()))
}

fn index(t: &Table, col: usize) -> (BTreeMap<String, usize>, Vec<String>) {
    let mut map = BTreeMap::new();
    let mut dups = Vec::new();
    for (r, row) in t.rows.iter().enumerate() {
        let k = key_of(row.get(col).unwrap_or(&Value::Empty), t.date1904);
        if k.is_empty() {
            continue;
        }
        // Mã trùng: giữ dòng đầu để so, các dòng sau ghi vào danh sách mã trùng.
        match map.entry(k) {
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(r);
            }
            std::collections::btree_map::Entry::Occupied(_) => dups.push(row[col].display(t.date1904)),
        }
    }
    (map, dups)
}

fn same(a: &Value, b: &Value, a1904: bool, b1904: bool) -> (bool, Option<f64>) {
    match (number_of(a), number_of(b)) {
        (Some(x), Some(y)) => ((x - y).abs() < 1e-9 * x.abs().max(1.0), Some(y - x)),
        _ => (fold(&a.display(a1904)) == fold(&b.display(b1904)), None),
    }
}

pub fn run(args: ReconcileArgs) -> Result<ReconcileResult> {
    let a = load(&args.a)?;
    let b = load(&args.b)?;
    let (ka, kb) = pick_key(&a, &b, &args.key)?;
    let key_name = a.headers[ka].clone();
    let pairs: Vec<(usize, usize, String)> = a
        .headers
        .iter()
        .enumerate()
        .filter(|(i, h)| *i != ka && !h.is_empty())
        .filter_map(|(i, h)| b.headers.iter().position(|x| fold(x) == fold(h)).map(|j| (i, j, h.clone())))
        .collect();
    let (ia, dup_a) = index(&a, ka);
    let (ib, dup_b) = index(&b, kb);
    let mut changes: Vec<Change> = Vec::new();
    let mut changed_rows = 0usize;
    let mut matched = 0usize;
    for (k, &ra) in &ia {
        let Some(&rb) = ib.get(k) else { continue };
        matched += 1;
        let (row_a, row_b) = (&a.rows[ra], &b.rows[rb]);
        let before = changes.len();
        for (ca, cb, name) in &pairs {
            let (va, vb) = (row_a.get(*ca).unwrap_or(&Value::Empty), row_b.get(*cb).unwrap_or(&Value::Empty));
            let (equal, delta) = same(va, vb, a.date1904, b.date1904);
            if !equal {
                changes.push(Change { key: row_a[ka].display(a.date1904), column: name.clone(), a: va.display(a.date1904), b: vb.display(b.date1904), delta });
            }
        }
        changed_rows += usize::from(changes.len() > before);
    }
    let only = |from: &Table, mine: &BTreeMap<String, usize>, other: &BTreeMap<String, usize>| -> Vec<Vec<Value>> {
        let mut rows = vec![from.headers.iter().map(|h| Value::Text(h.clone())).collect::<Vec<_>>()];
        rows.extend(mine.iter().filter(|(k, _)| !other.contains_key(*k)).map(|(_, &r)| from.rows[r].clone()));
        rows
    };
    let only_a = only(&a, &ia, &ib);
    let only_b = only(&b, &ib, &ia);
    let (n_only_a, n_only_b) = (only_a.len() - 1, only_b.len() - 1);
    let text = |s: &str| Value::Text(s.to_string());
    let mut diff = vec![vec![text(&key_name), text("Cột"), text("Bảng A"), text("Bảng B"), text("Chênh lệch (B − A)")]];
    for c in &changes {
        diff.push(vec![text(&c.key), text(&c.column), text(&c.a), text(&c.b), c.delta.map_or(Value::Empty, Value::Number)]);
    }
    let mut overview = vec![
        vec![text("Bảng A"), text(&a.name)],
        vec![text("Bảng B"), text(&b.name)],
        vec![text("Cột mã"), text(&key_name)],
        vec![text("Các cột so"), text(&pairs.iter().map(|p| p.2.as_str()).collect::<Vec<_>>().join(", "))],
        vec![text("Mã có ở cả hai"), Value::Number(matched as f64)],
        vec![text("Mã có thay đổi"), Value::Number(changed_rows as f64)],
        vec![text("Ô khác nhau"), Value::Number(changes.len() as f64)],
        vec![text("Chỉ có ở A"), Value::Number(n_only_a as f64)],
        vec![text("Chỉ có ở B"), Value::Number(n_only_b as f64)],
    ];
    // Tổng chênh lệch từng cột số.
    let mut sums: BTreeMap<String, f64> = BTreeMap::new();
    for c in &changes {
        if let Some(d) = c.delta {
            *sums.entry(c.column.clone()).or_default() += d;
        }
    }
    for (col, s) in &sums {
        overview.push(vec![text(&format!("Tổng chênh lệch {col}")), Value::Number(*s)]);
    }
    let mut sheets = vec![
        NewSheet { name: "Tổng quan".into(), rows: overview, widths: vec![(1, 26.0), (2, 60.0)], ..NewSheet::default() },
        NewSheet { name: "Khác nhau".into(), rows: diff, bold_rows: vec![1], freeze_header: true, ..NewSheet::default() },
        NewSheet { name: "Chỉ có ở A".into(), rows: only_a, bold_rows: vec![1], freeze_header: true, ..NewSheet::default() },
        NewSheet { name: "Chỉ có ở B".into(), rows: only_b, bold_rows: vec![1], freeze_header: true, ..NewSheet::default() },
    ];
    let duplicate_keys = dup_a.len() + dup_b.len();
    if duplicate_keys > 0 {
        let mut rows = vec![vec![text("Bảng"), text(&key_name)]];
        rows.extend(dup_a.iter().map(|k| vec![text("A"), text(k)]));
        rows.extend(dup_b.iter().map(|k| vec![text("B"), text(k)]));
        sheets.push(NewSheet { name: "Mã trùng".into(), rows, bold_rows: vec![1], ..NewSheet::default() });
    }
    let bytes = build_workbook(&sheets)?;
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let output = super::free_path(&args.a.path.with_file_name(format!("doi-chieu-{}-{}.xlsx", stem(&args.a.path), stem(&args.b.path))));
    crate::output::atomic_write(&output, &bytes)?;
    let mut message = format!("{matched} mã có ở cả hai, {changed_rows} mã có thay đổi ({} ô); {n_only_a} chỉ có ở A, {n_only_b} chỉ có ở B.", changes.len());
    if duplicate_keys > 0 {
        message.push_str(&format!(" Có {duplicate_keys} mã bị trùng (chỉ so dòng đầu)."));
    }
    Ok(ReconcileResult {
        output,
        key: key_name,
        compared: pairs.into_iter().map(|p| p.2).collect(),
        matched,
        changed_rows,
        only_a: n_only_a,
        only_b: n_only_b,
        duplicate_keys,
        changes: changes.into_iter().take(200).collect(),
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Value {
        Value::Text(s.into())
    }

    fn table(headers: &[&str], rows: Vec<Vec<Value>>) -> Table {
        Table { name: "x".into(), headers: headers.iter().map(|h| h.to_string()).collect(), rows, date1904: false }
    }

    #[test]
    fn picks_the_code_column_not_the_name() {
        let a = table(&["Tên hàng", "Mã hàng", "Giá"], vec![vec![t("Bút"), t("SP01"), Value::Number(5000.0)], vec![t("Vở"), t("SP02"), Value::Number(12000.0)]]);
        let b = table(&["Mã hàng", "Tên hàng", "Giá"], vec![vec![t("sp01 "), t("Bút"), Value::Number(5500.0)], vec![t("SP03"), t("Thước"), Value::Number(3000.0)]]);
        assert_eq!(pick_key(&a, &b, "").unwrap(), (1, 0));
    }

    #[test]
    fn code_column_wins_even_with_a_duplicate_code() {
        let mut ra = Vec::new();
        let mut rb = Vec::new();
        for i in 0..20 {
            ra.push(vec![t(&format!("SP{i:02}")), t(&format!("Hàng {i}"))]);
            rb.push(vec![t(&format!("SP{i:02}")), t(&format!("Hàng {i}"))]);
        }
        rb.push(vec![t("SP01"), t("Hàng nhập trùng")]);
        let a = table(&["Mã hàng", "Tên hàng"], ra);
        let b = table(&["Mã hàng", "Tên hàng"], rb);
        assert_eq!(pick_key(&a, &b, "").unwrap(), (0, 0));
    }

    #[test]
    fn numbers_compare_by_value_text_by_folded_words() {
        assert!(same(&Value::Number(1_250_000.0), &t("1.250.000"), false, false).0);
        assert_eq!(same(&Value::Number(5000.0), &Value::Number(5500.0), false, false), (false, Some(500.0)));
        assert!(same(&t("Hà Nội "), &t("hà nội"), false, false).0);
        assert!(!same(&t("Hà Nội"), &t("Hải Phòng"), false, false).0);
    }
}
