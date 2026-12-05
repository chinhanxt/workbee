//! `xl_summary`: tổng hợp báo cáo từ một hoặc nhiều tệp Excel cùng mẫu — gom theo một (hoặc hai) cột,
//! đếm số dòng và cộng các cột số. Cột ngày tự gom theo tháng. Có dòng tổng cộng và tỉ trọng.
//! Kết quả: tệp Excel "Tổng hợp" cạnh tệp đầu.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::task::FileReport;
use crate::tools::ToolContext;
use crate::vn;

use super::model::{serial_to_ymd, Book, Value};
use super::writer::{build_workbook, NewSheet};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryArgs {
    pub paths: Vec<PathBuf>,
    #[serde(default)]
    pub sheet: String,
    #[serde(default = "super::one")]
    pub header_row: u32,
    /// Tiêu đề cột gom nhóm.
    pub group_by: String,
    /// Gom tầng hai (tuỳ chọn).
    #[serde(default)]
    pub then_by: String,
    /// Cột cần cộng; trống = mọi cột số.
    #[serde(default)]
    pub sum: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryRow {
    pub group: Vec<String>,
    pub count: usize,
    pub sums: Vec<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryResult {
    pub output: PathBuf,
    pub files: usize,
    pub rows: usize,
    pub groups: Vec<String>,
    pub sum_columns: Vec<String>,
    pub table: Vec<SummaryRow>,
    pub totals: Vec<f64>,
    /// Cột dùng tính tỉ trọng (vị trí trong sum_columns): cột tiền nếu có.
    pub share_index: Option<usize>,
    pub warnings: Vec<String>,
    pub message: String,
}

fn fold(s: &str) -> String {
    vn::remove_diacritics(&vn::clean_spaces(s)).to_lowercase()
}

fn as_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => Some(*n),
        Value::Text(t) => super::audit::text_number(t),
        _ => None,
    }
}

/// Nhãn nhóm: ngày → "mm/yyyy" (gom theo tháng); còn lại chữ hiển thị đã gọn khoảng trắng.
fn label(v: &Value, date1904: bool) -> String {
    match v {
        Value::Date(serial) => serial_to_ymd(*serial, date1904).map_or_else(|| v.display(date1904), |(y, m, _)| format!("{m:02}/{y}")),
        Value::Text(t) => match crate::excel::parse_dmy(t) {
            Some((y, m, _)) => format!("{m:02}/{y}"),
            None => {
                let s = vn::clean_spaces(t);
                if s.is_empty() { "(trống)".into() } else { s }
            }
        },
        Value::Empty => "(trống)".into(),
        _ => v.display(date1904),
    }
}

/// Khoá sắp xếp nhóm: tháng theo thời gian, còn lại theo chữ.
fn order_key(label: &str) -> (u8, String) {
    match label.split_once('/') {
        Some((m, y)) if m.len() == 2 && y.len() == 4 && m.chars().chain(y.chars()).all(|c| c.is_ascii_digit()) => (0, format!("{y}{m}")),
        _ if label == "(trống)" => (2, String::new()),
        _ => (1, fold(label)),
    }
}

fn share_column(names: &[String]) -> Option<usize> {
    let money = |n: &String| {
        let f = fold(n);
        ["tien", "doanh thu", "gia tri", "doanh so", "chi phi", "luong co ban", "phu cap"].iter().any(|k| f.contains(k))
    };
    names.iter().position(money).or(if names.is_empty() { None } else { Some(0) })
}

pub fn run(args: SummaryArgs, ctx: &mut ToolContext<'_>) -> Result<SummaryResult> {
    if args.paths.is_empty() {
        return Err(OfficeError::Invalid("Chọn ít nhất một tệp Excel.".into()));
    }
    if args.group_by.trim().is_empty() {
        return Err(OfficeError::Invalid("Chọn cột để gom nhóm.".into()));
    }
    let h = args.header_row.max(1);
    let mut warnings = Vec::new();
    let mut sum_names: Vec<String> = args.sum.iter().map(|s| vn::clean_spaces(s)).filter(|s| !s.is_empty()).collect();
    let auto_sum = sum_names.is_empty();
    // (nhóm1, nhóm2) → (số dòng, tổng theo tên cột)
    let mut acc: BTreeMap<(String, String), (usize, BTreeMap<String, f64>)> = BTreeMap::new();
    let mut files = 0usize;
    let mut rows = 0usize;
    for (i, path) in args.paths.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(OfficeError::Invalid("Đã dừng.".into()));
        }
        (ctx.progress)(i, args.paths.len());
        let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let opened = Book::open(path).and_then(|book| {
            let sheet = book.sheet(&args.sheet)?;
            let grid = book.grid(&sheet)?;
            Ok((book.date1904, grid))
        });
        let (date1904, grid) = match opened {
            Ok(x) => x,
            Err(e) => {
                warnings.push(format!("{name}: bỏ qua ({e})"));
                continue;
            }
        };
        let headers: Vec<String> = (1..=grid.max_col).map(|c| vn::clean_spaces(&grid.get(h, c).display(date1904))).collect();
        let find = |wanted: &str| headers.iter().position(|x| fold(x) == fold(wanted)).map(|p| p as u32 + 1);
        let Some(g1) = find(&args.group_by) else {
            warnings.push(format!("{name}: không có cột \"{}\", bỏ qua", args.group_by));
            continue;
        };
        let g2 = if args.then_by.trim().is_empty() { None } else { find(&args.then_by) };
        if !args.then_by.trim().is_empty() && g2.is_none() {
            warnings.push(format!("{name}: không có cột \"{}\"", args.then_by));
        }
        let data: Vec<u32> = (h + 1..=grid.max_row).filter(|r| grid.cells.contains_key(r)).collect();
        if auto_sum {
            // Cột số: ≥ 80% ô có dữ liệu là số, không phải cột gom nhóm, không phải cột mã/STT.
            for (c, header) in headers.iter().enumerate() {
                let col = c as u32 + 1;
                if header.is_empty() || Some(col) == Some(g1) || Some(col) == g2 || sum_names.contains(header) {
                    continue;
                }
                let f = fold(header);
                if f == "stt" || f.starts_with("ma ") || f.contains("so dien thoai") || f.contains("nam sinh") {
                    continue;
                }
                let filled: Vec<&Value> = data.iter().map(|&r| grid.get(r, col)).filter(|v| !v.is_empty()).collect();
                let numeric = filled.iter().filter(|v| matches!(v, Value::Number(_))).count();
                if !filled.is_empty() && numeric * 10 >= filled.len() * 8 {
                    sum_names.push(header.clone());
                }
            }
        }
        let sum_cols: Vec<(String, Option<u32>)> = sum_names.iter().map(|n| (n.clone(), find(n))).collect();
        for &r in &data {
            let k1 = label(grid.get(r, g1), date1904);
            let k2 = g2.map(|c| label(grid.get(r, c), date1904)).unwrap_or_default();
            let entry = acc.entry((k1, k2)).or_default();
            entry.0 += 1;
            for (n, col) in &sum_cols {
                if let Some(v) = col.and_then(|c| as_number(grid.get(r, c))) {
                    *entry.1.entry(n.clone()).or_default() += v;
                }
            }
            rows += 1;
        }
        files += 1;
    }
    if files == 0 {
        return Err(OfficeError::Invalid(warnings.first().cloned().unwrap_or_else(|| "Không đọc được tệp nào.".into())));
    }
    let two = !args.then_by.trim().is_empty();
    let mut keys: Vec<(String, String)> = acc.keys().cloned().collect();
    keys.sort_by_key(|(a, b)| (order_key(a), order_key(b)));
    let table: Vec<SummaryRow> = keys
        .iter()
        .map(|k| {
            let (count, sums) = &acc[k];
            let mut group = vec![k.0.clone()];
            if two {
                group.push(k.1.clone());
            }
            SummaryRow { group, count: *count, sums: sum_names.iter().map(|n| sums.get(n).copied().unwrap_or(0.0)).collect() }
        })
        .collect();
    let totals: Vec<f64> = (0..sum_names.len()).map(|i| table.iter().map(|r| r.sums[i]).sum()).collect();
    // Tỉ trọng theo cột tiền (doanh thu, thành tiền…) nếu có, không thì cột cộng đầu tiên.
    let share = share_column(&sum_names);
    // Sheet kết quả.
    let text = |s: &str| Value::Text(s.to_string());
    let mut header = vec![text(&vn::clean_spaces(&args.group_by))];
    if two {
        header.push(text(&vn::clean_spaces(&args.then_by)));
    }
    header.push(text("Số dòng"));
    for n in &sum_names {
        header.push(text(&format!("Tổng {n}")));
    }
    if let Some(i) = share {
        header.push(text(&format!("Tỉ trọng {} (%)", sum_names[i])));
    }
    let mut out = vec![header];
    for r in &table {
        let mut row: Vec<Value> = r.group.iter().map(|g| text(g)).collect();
        row.push(Value::Number(r.count as f64));
        row.extend(r.sums.iter().map(|s| Value::Number(*s)));
        if let (Some(s), Some(t)) = (share.map(|i| r.sums[i]), share.map(|i| totals[i])) {
            row.push(Value::Number(if t != 0.0 { (s / t * 1000.0).round() / 10.0 } else { 0.0 }));
        }
        out.push(row);
    }
    let mut total_row = vec![text("Tổng cộng")];
    if two {
        total_row.push(Value::Empty);
    }
    total_row.push(Value::Number(rows as f64));
    total_row.extend(totals.iter().map(|t| Value::Number(*t)));
    if !totals.is_empty() {
        total_row.push(Value::Number(100.0));
    }
    out.push(total_row);
    let last = out.len() as u32;
    let mut sheets = vec![NewSheet { name: "Tổng hợp".into(), rows: out, bold_rows: vec![1, last], freeze_header: true, ..NewSheet::default() }];
    if !warnings.is_empty() {
        sheets.push(NewSheet { name: "Ghi chú".into(), rows: warnings.iter().map(|w| vec![text(w)]).collect(), ..NewSheet::default() });
    }
    let bytes = build_workbook(&sheets)?;
    let group_name = vn::remove_diacritics(&args.group_by).to_lowercase().split_whitespace().collect::<Vec<_>>().join("-");
    let output = super::free_path(&args.paths[0].with_file_name(format!("tong-hop-theo-{group_name}.xlsx")));
    crate::output::atomic_write(&output, &bytes)?;
    ctx.emit(&FileReport { input: args.paths[0].clone(), output: Some(output.clone()), ok: true, message: format!("{} nhóm từ {rows} dòng", table.len()) });
    (ctx.progress)(args.paths.len(), args.paths.len());
    Ok(SummaryResult {
        output,
        files,
        rows,
        groups: keys.iter().map(|k| k.0.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect(),
        message: format!("{} nhóm, {rows} dòng từ {files} tệp{}.", table.len(), if sum_names.is_empty() { String::new() } else { format!("; cộng {}", sum_names.join(", ")) }),
        sum_columns: sum_names,
        table,
        totals,
        share_index: share,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_group_by_month_and_sort_in_time() {
        assert_eq!(label(&Value::Text("05/03/2026".into()), false), "03/2026");
        assert_eq!(label(&Value::Text("  Hà   Nội ".into()), false), "Hà Nội");
        assert_eq!(label(&Value::Empty, false), "(trống)");
        let mut v = vec!["12/2025", "(trống)", "02/2026", "Kho B", "01/2026"];
        v.sort_by_key(|l| order_key(l));
        assert_eq!(v, vec!["12/2025", "01/2026", "02/2026", "Kho B", "(trống)"]);
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(share_column(&names(&["Số lượng", "Doanh thu"])), Some(1));
        assert_eq!(share_column(&names(&["Số lượng", "Số khách"])), Some(0));
        assert_eq!(share_column(&names(&["Số lượng", "Lương cơ bản"])), Some(1), "số lượng ≠ lương");
        assert_eq!(share_column(&[]), None);
    }
}
