//! `xl_audit`: soát lỗi dữ liệu một bảng Excel. Tự nhận kiểu từng cột (điện thoại, email, CCCD, mã số thuế,
//! ngày, số) theo tiêu đề và nội dung, rồi bắt: sai định dạng, số lưu dạng chữ, ngày dạng chữ, mất số 0 đầu,
//! thừa khoảng trắng, ô trống ở cột gần như đủ, trùng mã định danh, dòng trùng hoàn toàn, ô lỗi công thức.
//! Kết quả: bản sao tô vàng ô lỗi + tệp danh sách lỗi (từng ô, lý do, gợi ý sửa). Tệp gốc giữ nguyên.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::excel::{ensure_styles, parse_dmy};
use crate::vn;

use super::columns::{add_yellow_fill, clone_xf_with_fill, normalize_phone};
use super::model::{cell_style, col_letters, make_ref, normalize_refs, serial_to_ymd, Book, Grid, Value};
use super::writer::{build_workbook, NewSheet};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditArgs {
    pub path: PathBuf,
    #[serde(default)]
    pub sheet: String,
    #[serde(default = "super::one")]
    pub header_row: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Phone,
    Email,
    IdCard,
    TaxCode,
    Date,
    Number,
    Text,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Phone => "Số điện thoại",
            Kind::Email => "Email",
            Kind::IdCard => "CCCD/CMND",
            Kind::TaxCode => "Mã số thuế",
            Kind::Date => "Ngày",
            Kind::Number => "Số",
            Kind::Text => "Chữ",
        }
    }

    /// Cột định danh: giá trị không được trùng.
    fn unique(self) -> bool {
        matches!(self, Kind::Phone | Kind::Email | Kind::IdCard | Kind::TaxCode)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub cell: String,
    pub row: u32,
    pub column: String,
    pub header: String,
    pub value: String,
    pub problem: String,
    /// Giá trị gợi ý sửa (trống nếu không tự đoán được).
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ColumnReport {
    pub letter: String,
    pub header: String,
    pub kind: Kind,
    pub kind_label: String,
    pub filled: usize,
    pub issues: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditResult {
    /// Bản sao tô vàng ô lỗi.
    pub marked: Option<PathBuf>,
    /// Tệp danh sách lỗi.
    pub report: Option<PathBuf>,
    pub sheet: String,
    pub rows: usize,
    pub columns: Vec<ColumnReport>,
    pub total: usize,
    /// Tối đa 300 lỗi đầu để hiện ngay trong app (đủ cả trong tệp danh sách).
    pub issues: Vec<Issue>,
    pub message: String,
}

fn fold(s: &str) -> String {
    vn::remove_diacritics(s).to_lowercase()
}

fn by_header(header: &str) -> Option<Kind> {
    // So nguyên từ: "giáo viên" không được khớp "giá".
    let h = format!(" {} ", fold(header).split(|c: char| !c.is_alphanumeric() && c != '-').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    let has = |keys: &[&str]| keys.iter().any(|k| h.contains(&format!(" {k} ")));
    if has(&["dien thoai", "sdt", "so dt", "phone", "di dong", "hotline"]) {
        Some(Kind::Phone)
    } else if has(&["email", "e-mail", "thu dien tu"]) {
        Some(Kind::Email)
    } else if has(&["cccd", "cmnd", "can cuoc", "dinh danh", "chung minh"]) {
        Some(Kind::IdCard)
    } else if has(&["ma so thue", "mst"]) {
        Some(Kind::TaxCode)
    } else if has(&["ngay", "date"]) && !has(&["so ngay", "ngay cong", "ngay nghi"]) {
        Some(Kind::Date)
    } else if has(&["so tien", "thanh tien", "luong", "don gia", "so luong", "tong", "gia", "doanh thu", "chi phi", "phu cap"]) {
        Some(Kind::Number)
    } else {
        None
    }
}

fn digits(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, ' ' | '.' | '-' | '\u{a0}' | '\'')).collect()
}

fn is_email(s: &str) -> bool {
    let s = s.trim();
    let Some((user, domain)) = s.split_once('@') else { return false };
    !user.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !s.contains(char::is_whitespace)
        && !s.contains("..")
}

/// Số viết kiểu Việt ("1.250.000", "3,5") hoặc kiểu Anh ("1,250,000.5") lưu dạng chữ.
pub(crate) fn text_number(s: &str) -> Option<f64> {
    let t: String = s.trim().chars().filter(|c| !c.is_whitespace()).collect();
    let t = t.trim_end_matches(['đ', 'd']).trim_end_matches("vnd").to_string();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')) || !t.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let dots = t.matches('.').count();
    let commas = t.matches(',').count();
    let plain = if dots > 1 || (dots == 1 && commas == 1 && t.find('.') < t.find(',')) {
        t.replace('.', "").replace(',', ".")
    } else if commas > 1 || (commas == 1 && dots == 1) {
        t.replace(',', "")
    } else if commas == 1 {
        t.replace(',', ".")
    } else if dots == 1 && t.split('.').nth(1).is_some_and(|f| f.len() == 3) {
        t.replace('.', "") // "250.000" kiểu Việt
    } else {
        t
    };
    plain.parse().ok()
}

/// Đoán kiểu cột theo nội dung khi tiêu đề không nói gì: ≥ 70% giá trị cùng kiểu.
fn by_content(values: &[&Value], date1904: bool) -> Kind {
    let n = values.len().max(1) as f64;
    let share = |f: &dyn Fn(&Value) -> bool| values.iter().filter(|v| f(v)).count() as f64 / n;
    let shown = |v: &Value| v.display(date1904);
    if share(&|v| matches!(v, Value::Date(_)) || parse_dmy(&shown(v)).is_some()) >= 0.7 {
        Kind::Date
    } else if share(&|v| is_email(&shown(v))) >= 0.7 {
        Kind::Email
    } else if share(&|v| normalize_phone(&shown(v)).is_some()) >= 0.7 {
        Kind::Phone
    } else if share(&|v| {
        let d = digits(&shown(v));
        d.len() == 12 && d.chars().all(|c| c.is_ascii_digit())
    }) >= 0.7
    {
        Kind::IdCard
    } else if share(&|v| matches!(v, Value::Number(_)) || text_number(&shown(v)).is_some()) >= 0.7 {
        Kind::Number
    } else {
        Kind::Text
    }
}

/// Lỗi của một ô theo kiểu cột (không tính trống/trùng).
fn check(kind: Kind, v: &Value, header: &str, date1904: bool, this_year: i64) -> Option<(String, String)> {
    if let Value::Error(e) = v {
        return Some((format!("Ô lỗi công thức ({e})"), String::new()));
    }
    let shown = v.display(date1904);
    let trimmed = vn::clean_spaces(&shown);
    match kind {
        Kind::Phone => {
            if normalize_phone(&shown).is_none() {
                return Some(("Số điện thoại không hợp lệ (phải 10 số, đầu 03/05/07/08/09; hoặc máy bàn 02…)".into(), String::new()));
            }
            if matches!(v, Value::Number(_)) {
                return Some(("Số điện thoại lưu dạng số: mất số 0 đầu".into(), normalize_phone(&shown).unwrap_or_default()));
            }
        }
        Kind::Email => {
            if !is_email(&shown) {
                let fixed: String = shown.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
                return Some(("Email sai định dạng".into(), if is_email(&fixed) { fixed } else { String::new() }));
            }
        }
        Kind::IdCard => {
            let d = digits(&shown);
            if !d.chars().all(|c| c.is_ascii_digit()) {
                return Some(("CCCD/CMND có ký tự không phải số".into(), String::new()));
            }
            // Mã tỉnh 001… làm ô kiểu số mất một hoặc hai số 0 đầu.
            if matches!(v, Value::Number(_)) && (10..12).contains(&d.len()) {
                return Some(("CCCD lưu dạng số: mất số 0 đầu".into(), format!("{d:0>12}")));
            }
            if matches!(v, Value::Number(_)) && (7..9).contains(&d.len()) {
                return Some(("CMND lưu dạng số: mất số 0 đầu".into(), format!("{d:0>9}")));
            }
            if d.len() != 12 && d.len() != 9 {
                return Some((format!("CCCD phải đủ 12 số (CMND cũ 9 số), ô này có {} số", d.len()), String::new()));
            }
        }
        Kind::TaxCode => {
            let d: String = shown.chars().filter(|c| !c.is_whitespace()).collect();
            let ok = (d.len() == 10 && d.chars().all(|c| c.is_ascii_digit()))
                || (d.len() == 14 && d.as_bytes()[10] == b'-' && d.chars().filter(|c| *c != '-').all(|c| c.is_ascii_digit()))
                || (d.len() == 12 && d.chars().all(|c| c.is_ascii_digit()));
            if !ok {
                return Some(("Mã số thuế phải 10 số (đơn vị phụ thuộc: 10 số-3 số; cá nhân từ 7/2025: số CCCD 12 số)".into(), String::new()));
            }
        }
        Kind::Date => {
            let ymd = match v {
                Value::Date(serial) | Value::Number(serial) => serial_to_ymd(*serial, date1904),
                Value::Text(t) => {
                    return Some(match parse_dmy(t) {
                        Some((y, m, d)) => ("Ngày lưu dạng chữ: Excel không sắp xếp, tính tuổi được".into(), format!("{d:02}/{m:02}/{y:04}")),
                        None => ("Không phải ngày hợp lệ (cần dd/mm/yyyy)".into(), String::new()),
                    });
                }
                _ => None,
            };
            if let Some((y, _, _)) = ymd {
                let birth = fold(header).contains("sinh");
                if y < 1900 || y > this_year + 30 || (birth && (y > this_year || this_year - y > 110)) {
                    return Some((format!("Năm {y} bất thường"), String::new()));
                }
            }
        }
        Kind::Number => {
            if let Value::Text(t) = v {
                return Some(match text_number(t) {
                    Some(n) => ("Số lưu dạng chữ: không cộng, tính được".into(), super::model::format_number(n)),
                    None => ("Không phải số".into(), String::new()),
                });
            }
        }
        Kind::Text => {}
    }
    if let Value::Text(t) = v {
        if t != &trimmed && !trimmed.is_empty() {
            return Some(("Thừa khoảng trắng".into(), trimmed));
        }
    }
    None
}

fn this_year() -> i64 {
    let days = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) / 86_400) as i64;
    super::model::civil_from_days(days).0
}

/// Soát một bảng đã đọc. Trả các cột và lỗi theo thứ tự dòng.
pub fn audit_grid(grid: &Grid, header_row: u32, date1904: bool) -> (Vec<ColumnReport>, Vec<Issue>) {
    let first = header_row + 1;
    let rows: Vec<u32> = (first..=grid.max_row).filter(|r| grid.cells.contains_key(r)).collect();
    let year = this_year();
    let mut columns = Vec::new();
    let mut issues: Vec<Issue> = Vec::new();
    for col in 1..=grid.max_col {
        let header = if header_row > 0 { vn::clean_spaces(&grid.get(header_row, col).display(date1904)) } else { String::new() };
        let values: Vec<(u32, &Value)> = rows.iter().map(|&r| (r, grid.get(r, col))).collect();
        let filled: Vec<&Value> = values.iter().filter(|(_, v)| !v.is_empty()).map(|(_, v)| *v).collect();
        if filled.is_empty() && header.is_empty() {
            continue;
        }
        let kind = by_header(&header).unwrap_or_else(|| by_content(&filled, date1904));
        let letter = col_letters(col);
        let name = if header.is_empty() { format!("Cột {letter}") } else { header.clone() };
        let mut col_issues = 0usize;
        let mut push = |row: u32, v: &Value, problem: String, hint: String| {
            issues.push(Issue {
                cell: make_ref(col, row),
                row,
                column: letter.clone(),
                header: name.clone(),
                value: v.display(date1904),
                problem,
                hint,
            });
            col_issues += 1;
        };
        // Ô trống ở cột gần như đủ (≥ 90% có dữ liệu, ít nhất 5 dòng).
        let nearly_full = rows.len() >= 5 && filled.len() * 10 >= rows.len() * 9 && filled.len() < rows.len();
        let mut seen: HashMap<String, u32> = HashMap::new();
        for &(r, v) in &values {
            if v.is_empty() {
                if nearly_full {
                    push(r, v, "Ô trống (các dòng khác đều có)".into(), String::new());
                }
                continue;
            }
            if let Some((problem, hint)) = check(kind, v, &header, date1904, year) {
                push(r, v, problem, hint);
                continue;
            }
            if kind.unique() || fold(&header).starts_with("ma ") {
                let key: String = match kind {
                    Kind::Phone => normalize_phone(&v.display(date1904)).unwrap_or_default(),
                    _ => fold(&v.display(date1904)).chars().filter(|c| !c.is_whitespace()).collect(),
                };
                if key.is_empty() {
                    continue;
                }
                if let Some(&first_row) = seen.get(&key) {
                    push(r, v, format!("Trùng với dòng {first_row}"), String::new());
                } else {
                    seen.insert(key, r);
                }
            }
        }
        columns.push(ColumnReport { letter: letter.clone(), header: name, kind, kind_label: kind.label().into(), filled: filled.len(), issues: col_issues });
    }
    // Dòng trùng hoàn toàn.
    let mut row_seen: HashMap<String, u32> = HashMap::new();
    for &r in &rows {
        let key: String = (1..=grid.max_col).map(|c| fold(&grid.get(r, c).display(date1904)).trim().to_string()).collect::<Vec<_>>().join("\u{1f}");
        if key.chars().all(|c| c == '\u{1f}') {
            continue;
        }
        if let Some(&first_row) = row_seen.get(&key) {
            issues.push(Issue {
                cell: format!("{r}:{r}"),
                row: r,
                column: String::new(),
                header: "Cả dòng".into(),
                value: String::new(),
                problem: format!("Dòng trùng hoàn toàn với dòng {first_row}"),
                hint: "Xoá dòng này nếu nhập hai lần".into(),
            });
        } else {
            row_seen.insert(key, r);
        }
    }
    // Dòng đã báo trùng hoàn toàn: bỏ các báo trùng từng ô trên dòng đó (thừa).
    let whole: std::collections::HashSet<u32> = issues.iter().filter(|i| i.column.is_empty()).map(|i| i.row).collect();
    issues.retain(|i| i.column.is_empty() || !whole.contains(&i.row) || !i.problem.starts_with("Trùng với dòng"));
    issues.sort_by_key(|i| (i.row, i.column.len(), i.column.clone()));
    // Đếm lại sau khi bỏ báo trùng thừa.
    for c in &mut columns {
        c.issues = issues.iter().filter(|i| i.column == c.letter).count();
    }
    (columns, issues)
}

/// Viết thường chữ đầu, trừ chữ viết tắt ("CCCD lưu dạng số" giữ nguyên, "Email sai" → "email sai").
fn lower_first(s: &str) -> String {
    let first_word = s.split_whitespace().next().unwrap_or_default();
    if first_word.chars().filter(|c| c.is_alphabetic()).count() > 1 && first_word.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase) {
        return s.to_string();
    }
    let mut chars = s.chars();
    chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

fn named(input: &Path, suffix: &str) -> PathBuf {
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "bang".into());
    super::free_path(&input.with_file_name(format!("{stem}{suffix}.xlsx")))
}

pub fn run(args: AuditArgs) -> Result<AuditResult> {
    let book = Book::open(&args.path)?;
    let sheet = book.sheet(&args.sheet)?;
    let mut doc = book.pkg.xml(&sheet.part)?;
    normalize_refs(&mut doc.root);
    let grid = book.grid_of(&doc.root);
    let (columns, issues) = audit_grid(&grid, args.header_row, book.date1904);
    let rows = (args.header_row + 1..=grid.max_row).filter(|r| grid.cells.contains_key(r)).count();
    let total = issues.len();
    if total == 0 {
        return Ok(AuditResult {
            marked: None,
            report: None,
            sheet: sheet.name.clone(),
            rows,
            columns,
            total,
            issues,
            message: format!("Không thấy lỗi nào trong {rows} dòng của sheet \"{}\".", sheet.name),
        });
    }
    // Bản sao tô vàng các ô lỗi.
    let mut pkg = book.pkg.clone();
    let styles_name = ensure_styles(&mut pkg)?;
    let mut styles = pkg.xml(&styles_name)?;
    let fill = add_yellow_fill(&mut styles.root);
    let mut mapping: HashMap<u32, u32> = HashMap::new();
    let col_of = |letters: &str| super::model::col_number(letters);
    for issue in &issues {
        let cols: Vec<u32> = match col_of(&issue.column) {
            Some(c) => vec![c],
            None => (1..=grid.max_col).collect(), // cả dòng
        };
        for c in cols {
            let old = cell_style(&doc.root, c, issue.row).unwrap_or(0);
            let new = *mapping.entry(old).or_insert_with(|| clone_xf_with_fill(&mut styles.root, old, fill));
            super::model::cell_mut(&mut doc.root, c, issue.row).set_attr("s", new.to_string());
        }
    }
    pkg.set_xml(&styles_name, &styles);
    pkg.set_xml(&sheet.part, &doc);
    let marked = named(&args.path, "-soat-loi");
    pkg.save_to(&marked)?;
    // Tệp danh sách lỗi.
    let mut list = vec![["Ô", "Dòng", "Cột", "Giá trị", "Lỗi", "Gợi ý sửa"].map(|h| Value::Text(h.into())).to_vec()];
    for i in &issues {
        list.push(vec![
            Value::Text(i.cell.clone()),
            Value::Number(i.row as f64),
            Value::Text(i.header.clone()),
            Value::Text(i.value.clone()),
            Value::Text(i.problem.clone()),
            Value::Text(i.hint.clone()),
        ]);
    }
    let mut overview = vec![["Cột", "Tiêu đề", "Kiểu nhận ra", "Ô có dữ liệu", "Số lỗi"].map(|h| Value::Text(h.into())).to_vec()];
    for c in &columns {
        overview.push(vec![
            Value::Text(c.letter.clone()),
            Value::Text(c.header.clone()),
            Value::Text(c.kind_label.clone()),
            Value::Number(c.filled as f64),
            Value::Number(c.issues as f64),
        ]);
    }
    let bytes = build_workbook(&[
        NewSheet { name: "Lỗi dữ liệu".into(), rows: list, bold_rows: vec![1], freeze_header: true, widths: vec![(4, 28.0), (5, 48.0), (6, 22.0)], ..NewSheet::default() },
        NewSheet { name: "Tổng quan cột".into(), rows: overview, bold_rows: vec![1], freeze_header: true, ..NewSheet::default() },
    ])?;
    let report = named(&args.path, "-danh-sach-loi");
    crate::output::atomic_write(&report, &bytes)?;
    let by_problem: BTreeMap<String, usize> = issues.iter().fold(BTreeMap::new(), |mut m, i| {
        let key = i.problem.split(['(', ':']).next().unwrap_or(&i.problem).trim().to_string();
        let key = if key.starts_with("Trùng với dòng") { "Trùng".into() } else if key.starts_with("Dòng trùng") { "Dòng trùng".into() } else { key };
        *m.entry(key).or_default() += 1;
        m
    });
    let mut top: Vec<(String, usize)> = by_problem.into_iter().collect();
    top.sort_by_key(|a| std::cmp::Reverse(a.1));
    let summary = top.iter().take(4).map(|(k, n)| format!("{n} {}", lower_first(k))).collect::<Vec<_>>().join(", ");
    Ok(AuditResult {
        marked: Some(marked),
        report: Some(report),
        sheet: sheet.name.clone(),
        rows,
        columns,
        total,
        issues: issues.into_iter().take(300).collect(),
        message: format!("{total} lỗi trong {rows} dòng: {summary}."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(rows: &[&[Value]]) -> Grid {
        let mut g = Grid::default();
        for (r, row) in rows.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                if !v.is_empty() {
                    g.cells.entry(r as u32 + 1).or_default().insert(c as u32 + 1, v.clone());
                }
            }
            g.max_row = g.max_row.max(r as u32 + 1);
            g.max_col = g.max_col.max(row.len() as u32);
        }
        g
    }

    fn t(s: &str) -> Value {
        Value::Text(s.into())
    }

    #[test]
    fn finds_typical_hr_sheet_mistakes() {
        let g = grid(&[
            &[t("Họ tên"), t("SĐT"), t("Email"), t("Số CCCD"), t("Ngày sinh"), t("Lương")],
            &[t("Nguyễn Văn A"), t("0912345678"), t("a@congty.vn"), t("001099012345"), t("15/08/1995"), Value::Number(12_000_000.0)],
            &[t("Trần Thị B "), Value::Number(912345679.0), t("b@congty"), Value::Number(1099012346.0), t("31/02/1990"), t("8.500.000")],
            &[t("Lê C"), t("0912345678"), t("c@congty.vn"), t("00109901234"), Value::Date(36_000.0), Value::Number(9e6)],
            &[t("Phạm D"), t("12345"), t("d @congty.vn"), t("001099012347"), Value::Date(36_100.0), t("chín triệu")],
            &[t("Nguyễn Văn A"), t("0912345678"), t("a@congty.vn"), t("001099012345"), t("15/08/1995"), Value::Number(12_000_000.0)],
        ]);
        let (cols, issues) = audit_grid(&g, 1, false);
        let kinds: Vec<Kind> = cols.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, vec![Kind::Text, Kind::Phone, Kind::Email, Kind::IdCard, Kind::Date, Kind::Number]);
        let has = |cell: &str, needle: &str| issues.iter().any(|i| i.cell == cell && i.problem.contains(needle));
        assert!(has("A3", "Thừa khoảng trắng"), "{issues:#?}");
        assert!(has("B3", "mất số 0"));
        assert!(has("B4", "Trùng với dòng 2"));
        assert!(has("B5", "không hợp lệ"));
        assert!(has("C3", "Email sai"));
        assert!(has("C5", "Email sai") && issues.iter().any(|i| i.cell == "C5" && i.hint == "d@congty.vn"));
        assert!(has("D3", "mất số 0") && issues.iter().any(|i| i.cell == "D3" && i.hint == "001099012346"));
        assert!(has("D4", "12 số"));
        assert!(has("E2", "dạng chữ") && has("E3", "Không phải ngày"));
        assert!(has("F3", "Số lưu dạng chữ") && issues.iter().any(|i| i.cell == "F3" && i.hint == "8500000"));
        assert!(has("F5", "Không phải số"));
        assert!(issues.iter().any(|i| i.row == 6 && i.problem.contains("Dòng trùng hoàn toàn với dòng 2")));
        assert!(!issues.iter().any(|i| i.row == 2 && i.cell != "E2"), "dòng 2 chỉ sai ngày dạng chữ: {issues:#?}");
        let phone = cols.iter().find(|c| c.letter == "B").unwrap();
        assert_eq!(phone.issues, issues.iter().filter(|i| i.column == "B").count());
        assert_eq!(lower_first("CCCD lưu dạng số"), "CCCD lưu dạng số");
        assert_eq!(lower_first("Email sai định dạng"), "email sai định dạng");
    }

    #[test]
    fn header_words_match_whole_words() {
        assert_eq!(by_header("Giáo viên chủ nhiệm"), None);
        assert_eq!(by_header("Đơn giá"), Some(Kind::Number));
        assert_eq!(by_header("SĐT liên hệ"), Some(Kind::Phone));
        assert_eq!(by_header("Ngày công"), None);
    }

    #[test]
    fn text_numbers_in_vietnamese_and_english_style() {
        assert_eq!(text_number("1.250.000"), Some(1_250_000.0));
        assert_eq!(text_number("250.000 đ"), Some(250_000.0));
        assert_eq!(text_number("3,5"), Some(3.5));
        assert_eq!(text_number("1,250,000.5"), Some(1_250_000.5));
        assert_eq!(text_number("abc"), None);
    }

    #[test]
    fn empty_cell_only_flagged_in_nearly_full_column() {
        let mut rows: Vec<Vec<Value>> = vec![vec![t("Mã NV"), t("Ghi chú")]];
        for i in 0..12 {
            rows.push(vec![if i == 6 { Value::Empty } else { t(&format!("NV{i:03}")) }, if i % 3 == 0 { t("x") } else { Value::Empty }]);
        }
        let refs: Vec<&[Value]> = rows.iter().map(|r| r.as_slice()).collect();
        let (_, issues) = audit_grid(&grid(&refs), 1, false);
        assert!(issues.iter().any(|i| i.cell == "A8" && i.problem.starts_with("Ô trống")), "{issues:#?}");
        assert!(!issues.iter().any(|i| i.column == "B"), "cột ghi chú thưa: không báo trống");
    }
}
