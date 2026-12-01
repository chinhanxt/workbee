//! Đổi tên file hàng loạt theo quy tắc: mẫu tên có biến, tìm/thay, bỏ dấu, hoa/thường, khoảng trắng.
//!
//! Công cụ: `rename_preview`, `rename_apply`, `rename_undo` (xem `tools::run_tool`). Đổi tên chạy hai
//! pha qua tên tạm nên hoán đổi được (a→b, b→a), không bao giờ ghi đè file có sẵn, và lưu nhật ký để
//! hoàn tác lần đổi gần nhất.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::task::CaseMode;
use crate::tools::ToolContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DateFormat {
    /// 2026-12-01 (sắp xếp đúng theo tên).
    #[default]
    Ymd,
    /// 01-12-2026.
    Dmy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpaceMode {
    #[default]
    Keep,
    /// Khoảng trắng → "-".
    Dash,
    /// Khoảng trắng → "_".
    Underscore,
    /// Bỏ hẳn khoảng trắng.
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaseChange {
    #[default]
    Keep,
    Upper,
    Lower,
    Title,
    Sentence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    /// Theo tên, số trong tên so như số (2 trước 10).
    #[default]
    Name,
    /// Theo ngày sửa file, cũ trước.
    Date,
    /// Giữ thứ tự người dùng thêm.
    None,
}

/// Quy tắc đặt tên. Mẫu `template` dùng biến `{ten}` (tên cũ không đuôi), `{stt}`, `{ngay}`,
/// `{thumuc}` (tên thư mục chứa), `{ext}` (đuôi cũ, không dấu chấm). Đuôi file luôn được giữ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RenameRules {
    pub template: String,
    pub start: u64,
    pub step: u64,
    /// Số chữ số của `{stt}` (đệm số 0 bên trái); 0 = không đệm.
    pub pad: usize,
    pub date_format: DateFormat,
    pub find: String,
    pub replace: String,
    /// `find` là biểu thức chính quy (`replace` dùng `$1`...).
    pub regex: bool,
    pub ignore_case: bool,
    pub remove_diacritics: bool,
    pub spaces: SpaceMode,
    pub case: CaseChange,
    pub sort: SortBy,
}

impl Default for RenameRules {
    fn default() -> Self {
        RenameRules {
            template: "{ten}".into(),
            start: 1,
            step: 1,
            pad: 0,
            date_format: DateFormat::Ymd,
            find: String::new(),
            replace: String::new(),
            regex: false,
            ignore_case: false,
            remove_diacritics: false,
            spaces: SpaceMode::Keep,
            case: CaseChange::Keep,
            sort: SortBy::Name,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameArgs {
    pub paths: Vec<PathBuf>,
    #[serde(default)]
    pub rules: RenameRules,
}

/// Trạng thái một dòng xem trước.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Ok,
    /// Tên mới giống tên cũ: bỏ qua.
    Unchanged,
    /// Hai file cùng ra một tên.
    Duplicate,
    Empty,
    /// Có ký tự hoặc tên Windows cấm.
    Invalid,
    /// Đã có file khác mang tên này.
    Exists,
    /// File nguồn không còn.
    Missing,
}

impl ItemStatus {
    fn blocks_apply(self) -> bool {
        !matches!(self, ItemStatus::Ok | ItemStatus::Unchanged)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameItem {
    pub from: PathBuf,
    pub to: PathBuf,
    pub old_name: String,
    pub new_name: String,
    pub status: ItemStatus,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewReply {
    pub items: Vec<RenameItem>,
    /// Số dòng có lỗi (chặn việc đổi tên).
    pub problems: usize,
    /// Số file sẽ đổi tên.
    pub changes: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyReply {
    pub renamed: usize,
    pub items: Vec<RenameItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoReply {
    pub restored: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Journal {
    time: String,
    items: Vec<JournalItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct JournalItem {
    from: PathBuf,
    to: PathBuf,
}

// ---------------------------------------------------------------- đặt tên

/// So sánh tên kiểu tự nhiên: cụm chữ số so theo giá trị ("2" < "10"), còn lại không phân biệt hoa/thường.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ia.peek().copied().filter(char::is_ascii_digit) {
                    na.push(c);
                    ia.next();
                }
                let mut nb = String::new();
                while let Some(c) = ib.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(c);
                    ib.next();
                }
                let ta = na.trim_start_matches('0');
                let tb = nb.trim_start_matches('0');
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                ia.next();
                ib.next();
            }
        }
    }
}

fn split_name(path: &Path) -> (String, Option<String>) {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() && !ext.contains(' ') => {
            (stem.to_string(), Some(ext.to_string()))
        }
        _ => (name, None),
    }
}

fn modified_date(path: &Path, format: DateFormat) -> String {
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let local: chrono::DateTime<chrono::Local> = match time {
        Some(t) => t.into(),
        None => chrono::Local::now(),
    };
    match format {
        DateFormat::Ymd => local.format("%Y-%m-%d").to_string(),
        DateFormat::Dmy => local.format("%d-%m-%Y").to_string(),
    }
}

const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1",
    "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Lý do tên không dùng được trên Windows (đặt chung luật cho mọi hệ điều hành để file chép qua lại không lỗi).
pub fn invalid_reason(name: &str) -> Option<String> {
    if let Some(c) = name.chars().find(|c| r#"<>:"/\|?*"#.contains(*c) || c.is_control()) {
        return Some(format!("có ký tự cấm \"{c}\""));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Some("không được kết thúc bằng dấu chấm hoặc dấu cách".into());
    }
    let stem = name.split('.').next().unwrap_or(name).trim().to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        return Some(format!("{stem} là tên dành riêng của Windows"));
    }
    if name.chars().count() > 240 {
        return Some("tên quá dài".into());
    }
    None
}

/// Tên mới (không đuôi) cho file thứ `index` theo quy tắc.
fn new_stem(rules: &RenameRules, path: &Path, index: usize, find: Option<&regex::Regex>) -> String {
    let (stem, ext) = split_name(path);
    let number = rules.start.saturating_add(rules.step.saturating_mul(index as u64));
    let stt = format!("{number:0width$}", width = rules.pad);
    let folder = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let template = if rules.template.trim().is_empty() { "{ten}" } else { rules.template.as_str() };
    let mut name = template
        .replace("{ten}", &stem)
        .replace("{stt}", &stt)
        .replace("{thumuc}", &folder)
        .replace("{ext}", ext.as_deref().unwrap_or(""));
    if template.contains("{ngay}") {
        name = name.replace("{ngay}", &modified_date(path, rules.date_format));
    }
    if let Some(re) = find {
        let replacement = if rules.regex { rules.replace.clone() } else { rules.replace.replace('$', "$$") };
        name = re.replace_all(&name, replacement.as_str()).into_owned();
    }
    if rules.remove_diacritics {
        name = crate::vn::remove_diacritics(&name);
    }
    let case = match rules.case {
        CaseChange::Keep => None,
        CaseChange::Upper => Some(CaseMode::Upper),
        CaseChange::Lower => Some(CaseMode::Lower),
        CaseChange::Title => Some(CaseMode::Title),
        CaseChange::Sentence => Some(CaseMode::Sentence),
    };
    if let Some(mode) = case {
        name = crate::vn::change_case(&name, mode);
    }
    let sep = match rules.spaces {
        SpaceMode::Keep => None,
        SpaceMode::Dash => Some("-"),
        SpaceMode::Underscore => Some("_"),
        SpaceMode::Remove => Some(""),
    };
    if let Some(sep) = sep {
        name = name.split_whitespace().collect::<Vec<_>>().join(sep);
    }
    name.trim().to_string()
}

fn compile_find(rules: &RenameRules) -> Result<Option<regex::Regex>> {
    if rules.find.is_empty() {
        return Ok(None);
    }
    let pattern = if rules.regex { rules.find.clone() } else { regex::escape(&rules.find) };
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(rules.ignore_case)
        .build()
        .map(Some)
        .map_err(|_| OfficeError::Invalid("Mẫu tìm nâng cao không hợp lệ: kiểm tra lại dấu ngoặc và ký tự đặc biệt.".into()))
}

/// Thứ tự file theo quy tắc sắp xếp (bỏ trùng, giữ thứ tự xuất hiện đầu).
fn ordered(paths: &[PathBuf], sort: SortBy) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut list: Vec<PathBuf> = paths.iter().filter(|p| seen.insert((*p).clone())).cloned().collect();
    match sort {
        SortBy::Name => list.sort_by(|a, b| {
            let na = a.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let nb = b.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            natural_cmp(&na, &nb)
        }),
        SortBy::Date => list.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok()),
        SortBy::None => {}
    }
    list
}

/// Mở thư mục thành các file ở cấp đầu (bỏ file ẩn), giữ file như cũ.
fn expand(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            let mut files: Vec<PathBuf> = std::fs::read_dir(p)
                .map(|rd| {
                    rd.filter_map(|e| e.ok().map(|e| e.path()))
                        .filter(|f| {
                            f.is_file()
                                && !f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'))
                        })
                        .collect()
                })
                .unwrap_or_default();
            files.sort();
            out.extend(files);
        } else {
            out.push(p.clone());
        }
    }
    out
}

fn key(path: &Path) -> String {
    // WHY không phân biệt hoa/thường: Windows và macOS coi "A.docx" và "a.docx" là một file.
    path.to_string_lossy().to_lowercase()
}

/// Xem trước: tên mới và trạng thái từng file.
pub fn preview(args: &RenameArgs) -> Result<PreviewReply> {
    let rules = &args.rules;
    let find = compile_find(rules)?;
    let files = ordered(&expand(&args.paths), rules.sort);
    let mut items: Vec<RenameItem> = files
        .iter()
        .enumerate()
        .map(|(index, from)| {
            let (_, ext) = split_name(from);
            let stem = new_stem(rules, from, index, find.as_ref());
            let new_name = match &ext {
                Some(ext) if !stem.is_empty() => format!("{stem}.{ext}"),
                _ => stem.clone(),
            };
            let old_name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let to = from.with_file_name(&new_name);
            let (status, message) = if !from.exists() {
                (ItemStatus::Missing, "File không còn ở đây.".to_string())
            } else if stem.is_empty() {
                (ItemStatus::Empty, "Tên mới rỗng.".to_string())
            } else if let Some(reason) = invalid_reason(&new_name) {
                (ItemStatus::Invalid, format!("Tên {reason}."))
            } else if new_name == old_name {
                (ItemStatus::Unchanged, "Giữ nguyên.".to_string())
            } else {
                (ItemStatus::Ok, String::new())
            };
            RenameItem { from: from.clone(), to, old_name, new_name, status, message }
        })
        .collect();
    // Trùng tên trong cùng lô.
    let mut counts: HashMap<String, usize> = HashMap::new();
    for item in &items {
        if item.status != ItemStatus::Missing {
            *counts.entry(key(&item.to)).or_default() += 1;
        }
    }
    let sources: HashSet<String> = items.iter().map(|i| key(&i.from)).collect();
    for item in &mut items {
        if matches!(item.status, ItemStatus::Ok) {
            if counts.get(&key(&item.to)).copied().unwrap_or(0) > 1 {
                item.status = ItemStatus::Duplicate;
                item.message = "Trùng tên với file khác trong danh sách.".into();
            } else if item.to.exists() && !sources.contains(&key(&item.to)) {
                item.status = ItemStatus::Exists;
                item.message = "Đã có file khác mang tên này.".into();
            }
        }
    }
    let problems = items.iter().filter(|i| i.status.blocks_apply()).count();
    let changes = items.iter().filter(|i| i.status == ItemStatus::Ok).count();
    Ok(PreviewReply { items, problems, changes })
}

// ---------------------------------------------------------------- đổi tên an toàn

fn temp_name(path: &Path, index: usize) -> PathBuf {
    path.with_file_name(format!(".workbee-doi-ten-{}-{index}.tmp", std::process::id()))
}

/// Đổi tên hai pha: mọi nguồn → tên tạm, rồi tên tạm → đích. Lỗi giữa chừng thì trả mọi file về tên cũ.
fn two_phase(pairs: &[(PathBuf, PathBuf)]) -> Result<()> {
    let temps: Vec<PathBuf> = pairs.iter().enumerate().map(|(i, (from, _))| temp_name(from, i)).collect();
    for (i, (from, _)) in pairs.iter().enumerate() {
        if let Err(error) = std::fs::rename(from, &temps[i]) {
            for k in (0..i).rev() {
                let _ = std::fs::rename(&temps[k], &pairs[k].0);
            }
            return Err(OfficeError::io(from, error));
        }
    }
    for (i, (_, to)) in pairs.iter().enumerate() {
        // WHY kiểm lại: giữa lúc xem trước và lúc đổi, có thể có file khác vừa được tạo trùng tên.
        let blocked = to.exists();
        let result = if blocked {
            Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "đã có file mang tên này"))
        } else {
            std::fs::rename(&temps[i], to)
        };
        if let Err(error) = result {
            for k in (0..i).rev() {
                let _ = std::fs::rename(&pairs[k].1, &pairs[k].0);
            }
            for k in i..pairs.len() {
                let _ = std::fs::rename(&temps[k], &pairs[k].0);
            }
            return Err(OfficeError::io(to, error));
        }
    }
    Ok(())
}

/// Nhật ký hoàn tác: `<thư mục dữ liệu Workbee>/rename-undo.json` (cùng chỗ với workbee-core).
pub fn journal_path() -> PathBuf {
    let dir = match std::env::var_os("WORKBEE_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => directories::ProjectDirs::from("", "", "Workbee")
            .map(|d| d.data_local_dir().to_path_buf())
            .unwrap_or_else(|| std::env::temp_dir().join("workbee")),
    };
    dir.join("rename-undo.json")
}

fn apply_with(args: &RenameArgs, journal: &Path) -> Result<ApplyReply> {
    let preview = preview(args)?;
    if preview.problems > 0 {
        return Err(OfficeError::Invalid(format!(
            "Còn {} tên chưa hợp lệ (trùng, rỗng, ký tự cấm hoặc đã có file). Sửa quy tắc rồi thử lại.",
            preview.problems
        )));
    }
    let pairs: Vec<(PathBuf, PathBuf)> = preview
        .items
        .iter()
        .filter(|i| i.status == ItemStatus::Ok)
        .map(|i| (i.from.clone(), i.to.clone()))
        .collect();
    if pairs.is_empty() {
        return Ok(ApplyReply { renamed: 0, items: preview.items });
    }
    two_phase(&pairs)?;
    let record = Journal {
        time: chrono::Local::now().to_rfc3339(),
        items: pairs.iter().map(|(from, to)| JournalItem { from: from.clone(), to: to.clone() }).collect(),
    };
    if let Some(dir) = journal.parent() {
        std::fs::create_dir_all(dir).map_err(|e| OfficeError::io(dir, e))?;
    }
    let bytes = serde_json::to_vec_pretty(&record).map_err(|e| OfficeError::Invalid(e.to_string()))?;
    crate::output::atomic_write(journal, &bytes)?;
    Ok(ApplyReply { renamed: pairs.len(), items: preview.items })
}

fn undo_with(journal: &Path) -> Result<UndoReply> {
    let bytes = match std::fs::read(journal) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(OfficeError::Invalid("Chưa có lần đổi tên nào để hoàn tác.".into()))
        }
        Err(e) => return Err(OfficeError::io(journal, e)),
    };
    let record: Journal = serde_json::from_slice(&bytes)
        .map_err(|e| OfficeError::Invalid(format!("Nhật ký đổi tên hỏng: {e}")))?;
    let sources: HashSet<String> = record.items.iter().map(|i| key(&i.to)).collect();
    for item in &record.items {
        if !item.to.exists() {
            return Err(OfficeError::Invalid(format!(
                "Không hoàn tác được: {} đã bị đổi tên hoặc xoá sau lần đổi trước.",
                item.to.display()
            )));
        }
        if item.from.exists() && !sources.contains(&key(&item.from)) {
            return Err(OfficeError::Invalid(format!(
                "Không hoàn tác được: đã có file khác tên {}.",
                item.from.display()
            )));
        }
    }
    let pairs: Vec<(PathBuf, PathBuf)> = record.items.iter().map(|i| (i.to.clone(), i.from.clone())).collect();
    two_phase(&pairs)?;
    std::fs::remove_file(journal).map_err(|e| OfficeError::io(journal, e))?;
    Ok(UndoReply {
        restored: pairs.len(),
        message: format!("Đã trả {} file về tên cũ (lần đổi lúc {}).", pairs.len(), record.time),
    })
}

/// `rename_preview`.
pub fn run_preview(args: RenameArgs, _ctx: &mut ToolContext<'_>) -> Result<PreviewReply> {
    preview(&args)
}

/// `rename_apply`.
pub fn run_apply(args: RenameArgs, _ctx: &mut ToolContext<'_>) -> Result<ApplyReply> {
    apply_with(&args, &journal_path())
}

/// `rename_undo`.
pub fn run_undo(_args: serde_json::Value, _ctx: &mut ToolContext<'_>) -> Result<UndoReply> {
    undo_with(&journal_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, name.as_bytes()).unwrap();
        p
    }

    fn names(items: &[RenameItem]) -> Vec<String> {
        items.iter().map(|i| i.new_name.clone()).collect()
    }

    #[test]
    fn natural_order_puts_2_before_10() {
        let mut v = vec!["File 10.docx", "file 2.docx", "File 1.docx"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["File 1.docx", "file 2.docx", "File 10.docx"]);
    }

    #[test]
    fn template_numbering_and_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Hồ sơ");
        std::fs::create_dir(&folder).unwrap();
        for n in ["Quyết định 10.docx", "Quyết định 2.docx", "Báo cáo tháng.xlsx"] {
            touch(&folder, n);
        }
        let rules = RenameRules {
            template: "{stt} {thumuc} {ten}".into(),
            pad: 3,
            remove_diacritics: true,
            spaces: SpaceMode::Dash,
            case: CaseChange::Lower,
            ..Default::default()
        };
        let reply = preview(&RenameArgs { paths: vec![folder.clone()], rules }).unwrap();
        assert_eq!(
            names(&reply.items),
            ["001-ho-so-bao-cao-thang.xlsx", "002-ho-so-quyet-dinh-2.docx", "003-ho-so-quyet-dinh-10.docx"]
        );
        assert_eq!(reply.problems, 0);
        assert_eq!(reply.changes, 3);
    }

    #[test]
    fn find_replace_plain_and_regex() {
        let dir = tempfile::tempdir().unwrap();
        let a = touch(dir.path(), "scan (1).pdf");
        let plain = RenameRules { find: "(1)".into(), replace: "$bản 1".into(), ..Default::default() };
        let r = preview(&RenameArgs { paths: vec![a.clone()], rules: plain }).unwrap();
        assert_eq!(r.items[0].new_name, "scan $bản 1.pdf");
        let re = RenameRules { find: r"scan \((\d+)\)".into(), replace: "trang-$1".into(), regex: true, ..Default::default() };
        let r = preview(&RenameArgs { paths: vec![a], rules: re }).unwrap();
        assert_eq!(r.items[0].new_name, "trang-1.pdf");
        let bad = RenameRules { find: "(".into(), regex: true, ..Default::default() };
        assert!(preview(&RenameArgs { paths: vec![], rules: bad }).is_err());
    }

    #[test]
    fn flags_duplicates_invalid_and_existing() {
        let dir = tempfile::tempdir().unwrap();
        let a = touch(dir.path(), "a.txt");
        let b = touch(dir.path(), "b.txt");
        touch(dir.path(), "khac.txt");
        let same = RenameRules { template: "x".into(), ..Default::default() };
        let r = preview(&RenameArgs { paths: vec![a.clone(), b.clone()], rules: same }).unwrap();
        assert!(r.items.iter().all(|i| i.status == ItemStatus::Duplicate));
        let invalid = RenameRules { template: "a:b".into(), ..Default::default() };
        let r = preview(&RenameArgs { paths: vec![a.clone()], rules: invalid }).unwrap();
        assert_eq!(r.items[0].status, ItemStatus::Invalid);
        let reserved = RenameRules { template: "con".into(), ..Default::default() };
        assert_eq!(preview(&RenameArgs { paths: vec![a.clone()], rules: reserved }).unwrap().items[0].status, ItemStatus::Invalid);
        let exists = RenameRules { template: "khac".into(), ..Default::default() };
        let r = preview(&RenameArgs { paths: vec![a], rules: exists }).unwrap();
        assert_eq!(r.items[0].status, ItemStatus::Exists);
    }

    #[test]
    fn swap_names_apply_and_undo() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("data/rename-undo.json");
        let one = touch(dir.path(), "1.txt");
        let two = touch(dir.path(), "2.txt");
        // Giữ thứ tự [2.txt, 1.txt] và đánh số lại từ 1: hai file hoán đổi tên cho nhau.
        let rules = RenameRules { template: "{stt}".into(), sort: SortBy::None, ..Default::default() };
        let args = RenameArgs { paths: vec![two.clone(), one.clone()], rules };
        let r = preview(&args).unwrap();
        assert_eq!(r.problems, 0, "{:?}", r.items);
        let reply = apply_with(&args, &journal).unwrap();
        assert_eq!(reply.renamed, 2);
        assert_eq!(std::fs::read_to_string(&one).unwrap(), "2.txt");
        assert_eq!(std::fs::read_to_string(&two).unwrap(), "1.txt");
        let undo = undo_with(&journal).unwrap();
        assert_eq!(undo.restored, 2);
        assert_eq!(std::fs::read_to_string(&one).unwrap(), "1.txt");
        assert_eq!(std::fs::read_to_string(&two).unwrap(), "2.txt");
        assert!(undo_with(&journal).is_err());
        // Bước 0 làm mọi file trùng một tên: bị chặn, không file nào đổi.
        let dup = RenameRules { template: "{stt}".into(), step: 0, ..Default::default() };
        assert!(apply_with(&RenameArgs { paths: vec![one.clone(), two.clone()], rules: dup }, &journal).is_err());
        assert!(one.exists() && two.exists());
    }

    #[test]
    fn true_swap_through_temp_names() {
        let dir = tempfile::tempdir().unwrap();
        let a = touch(dir.path(), "a.txt");
        let b = touch(dir.path(), "b.txt");
        two_phase(&[(a.clone(), b.clone()), (b.clone(), a.clone())]).unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "b.txt");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "a.txt");
        // Đích bị chiếm giữa chừng → mọi file trở về tên cũ.
        let c = touch(dir.path(), "c.txt");
        let busy = touch(dir.path(), "busy.txt");
        assert!(two_phase(&[(a.clone(), dir.path().join("moi.txt")), (c.clone(), busy.clone())]).is_err());
        assert!(a.exists() && c.exists() && !dir.path().join("moi.txt").exists());
    }
}
