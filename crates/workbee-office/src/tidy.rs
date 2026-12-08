//! Dọn thư mục (vd Downloads, Desktop): xếp tệp vào thư mục con theo loại — Tài liệu, Bảng tính, Ảnh,
//! Ảnh chụp màn hình, Hoá đơn (nhận cả hoá đơn điện tử XML theo chuẩn Tổng cục Thuế), Video, Tệp nén, Bộ cài…;
//! tách tệp trùng nội dung vào "Trùng lặp"; có thể chia thêm theo tháng. Xem trước rồi mới dọn, hoàn tác được.
//! Chỉ xếp tệp nằm ngay trong thư mục (không đụng thư mục con), bỏ tệp ẩn và tệp đang tải dở; tệp lạ để nguyên.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{OfficeError, Result};
use crate::tools::ToolContext;
use crate::vn;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TidyArgs {
    pub dir: PathBuf,
    /// Chia thêm theo tháng sửa đổi (yyyy-mm) trong mỗi loại.
    #[serde(default)]
    pub by_month: bool,
    /// Tách tệp trùng nội dung vào "Trùng lặp".
    #[serde(default = "yes")]
    pub duplicates: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
    pub category: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TidyPlan {
    pub moves: Vec<Move>,
    /// (loại, số tệp) theo thứ tự hiển thị.
    pub counts: Vec<(String, usize)>,
    /// Tệp để nguyên (không rõ loại, đang tải dở…).
    pub kept: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Journal {
    time: String,
    dir: PathBuf,
    moves: Vec<Move>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoReply {
    pub restored: usize,
    pub message: String,
}

pub const DUPLICATES: &str = "Trùng lặp";

/// Thứ tự hiển thị các loại.
const ORDER: &[&str] = &["Hoá đơn", "Tài liệu", "Bảng tính", "Trình chiếu", "Ảnh", "Ảnh chụp màn hình", "Video", "Âm thanh", "Tệp nén", "Bộ cài", DUPLICATES];

fn fold(s: &str) -> String {
    vn::remove_diacritics(s).to_lowercase()
}

/// Hoá đơn điện tử Việt Nam (XML theo Quyết định 1450/TT78): có thẻ HDon / TTChung / DLHDon ở phần đầu tệp.
fn is_einvoice_xml(path: &Path) -> bool {
    let mut head = vec![0u8; 8192];
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let n = f.read(&mut head).unwrap_or(0);
    let text = String::from_utf8_lossy(&head[..n]);
    ["<HDon", "<TTChung", "<DLHDon", "<KHMSHDon"].iter().any(|t| text.contains(t))
}

/// Loại của một tệp; `None` = để nguyên.
pub fn category(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_string_lossy().to_string();
    let lower = fold(&name);
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // tệp ẩn, tệp khoá của Office, tệp đang tải dở
    if name.starts_with('.') || name.starts_with("~$") || ["crdownload", "part", "tmp", "partial", "download", "opdownload"].contains(&ext.as_str()) {
        return None;
    }
    let words = lower.replace(['_', '-', '.'], " ");
    let invoice_name = ["hoa don", "hoadon", "invoice", "hddt", "einvoice", "phieu thu"].iter().any(|k| words.contains(k));
    Some(match ext.as_str() {
        "xml" if is_einvoice_xml(path) => "Hoá đơn",
        "pdf" if invoice_name => "Hoá đơn",
        "doc" | "docx" | "docm" | "odt" | "rtf" | "pdf" | "txt" | "md" | "pages" | "epub" => "Tài liệu",
        "xls" | "xlsx" | "xlsm" | "xlsb" | "csv" | "ods" | "numbers" => "Bảng tính",
        "ppt" | "pptx" | "pptm" | "odp" | "key" => "Trình chiếu",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "heif" | "bmp" | "tif" | "tiff" | "svg" | "avif" => {
            let shot = ["screenshot", "screen shot", "anh chup man hinh", "capture", "snip", "screen recording", "zalo screenshot"].iter().any(|k| words.contains(k));
            if shot {
                "Ảnh chụp màn hình"
            } else {
                "Ảnh"
            }
        }
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" | "wmv" | "flv" => "Video",
        "mp3" | "m4a" | "wav" | "aac" | "flac" | "ogg" | "wma" | "opus" => "Âm thanh",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "tgz" => "Tệp nén",
        "exe" | "msi" | "dmg" | "pkg" | "deb" | "rpm" | "apk" | "appimage" | "msix" => "Bộ cài",
        _ => return None,
    })
}

fn month_of(path: &Path) -> String {
    let secs = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let (y, m, _) = crate::excel_tools::model::civil_from_days((secs / 86_400) as i64);
    format!("{y:04}-{m:02}")
}

fn digest(path: &Path) -> Option<[u8; 32]> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().into())
}

/// Tên đích chưa có ai dùng (kể cả các tệp sắp chuyển tới cùng chỗ): "a.pdf", "a (1).pdf"…
fn free_target(dir: &Path, name: &str, taken: &mut std::collections::HashSet<PathBuf>) -> PathBuf {
    let path = Path::new(name);
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut candidate = dir.join(name);
    let mut i = 1;
    while candidate.exists() || taken.contains(&candidate) {
        candidate = dir.join(format!("{stem} ({i}){ext}"));
        i += 1;
    }
    taken.insert(candidate.clone());
    candidate
}

pub fn plan(args: &TidyArgs, ctx: &mut ToolContext<'_>) -> Result<TidyPlan> {
    if !args.dir.is_dir() {
        return Err(OfficeError::Invalid("Chọn một thư mục.".into()));
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&args.dir)
        .map_err(|e| OfficeError::io(&args.dir, e))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    // Tệp trùng: cùng cỡ rồi cùng SHA-256; giữ tệp cũ nhất (tên ngắn nhất nếu bằng nhau).
    let mut dup_of: HashMap<PathBuf, PathBuf> = HashMap::new();
    if args.duplicates {
        let mut by_size: BTreeMap<u64, Vec<PathBuf>> = BTreeMap::new();
        for f in &files {
            if category(f).is_none() {
                continue;
            }
            if let Ok(m) = std::fs::metadata(f) {
                if m.len() > 0 {
                    by_size.entry(m.len()).or_default().push(f.clone());
                }
            }
        }
        let groups: Vec<Vec<PathBuf>> = by_size.into_values().filter(|g| g.len() > 1).collect();
        for (i, group) in groups.iter().enumerate() {
            if (ctx.cancelled)() {
                return Err(OfficeError::Invalid("Đã dừng.".into()));
            }
            (ctx.progress)(i, groups.len());
            let mut by_hash: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
            for f in group {
                if let Some(h) = digest(f) {
                    by_hash.entry(h).or_default().push(f.clone());
                }
            }
            for mut same in by_hash.into_values().filter(|v| v.len() > 1) {
                same.sort_by_key(|p| {
                    let t = std::fs::metadata(p).and_then(|m| m.modified()).ok();
                    (t, p.file_name().map(|n| n.len()).unwrap_or(0))
                });
                let keep = same[0].clone();
                for extra in &same[1..] {
                    dup_of.insert(extra.clone(), keep.clone());
                }
            }
        }
    }
    let mut moves = Vec::new();
    let mut kept = 0usize;
    let mut taken = std::collections::HashSet::new();
    for f in &files {
        let cat = if dup_of.contains_key(f) { Some(DUPLICATES) } else { category(f) };
        let Some(cat) = cat else {
            kept += 1;
            continue;
        };
        let mut target_dir = args.dir.join(cat);
        if args.by_month && cat != DUPLICATES {
            target_dir = target_dir.join(month_of(f));
        }
        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let to = free_target(&target_dir, &name, &mut taken);
        moves.push(Move { from: f.clone(), to, category: cat.to_string() });
    }
    let mut counts: Vec<(String, usize)> = ORDER.iter().map(|c| (c.to_string(), moves.iter().filter(|m| m.category == *c).count())).filter(|(_, n)| *n > 0).collect();
    counts.sort_by_key(|(c, _)| ORDER.iter().position(|o| o == c));
    let message = if moves.is_empty() {
        format!("Không có tệp nào cần xếp ({kept} tệp để nguyên).")
    } else {
        format!(
            "Sẽ xếp {} tệp vào {} thư mục: {}{}.",
            moves.len(),
            counts.len(),
            counts.iter().map(|(c, n)| format!("{c} {n}")).collect::<Vec<_>>().join(", "),
            if kept > 0 { format!("; {kept} tệp để nguyên") } else { String::new() }
        )
    };
    Ok(TidyPlan { moves, counts, kept, message })
}

pub fn journal_path() -> PathBuf {
    crate::rename::journal_path().with_file_name("tidy-undo.json")
}

fn apply_with(args: &TidyArgs, ctx: &mut ToolContext<'_>, journal: &Path) -> Result<TidyPlan> {
    let plan = plan(args, ctx)?;
    let mut done: Vec<Move> = Vec::new();
    for (i, m) in plan.moves.iter().enumerate() {
        if let Some(parent) = m.to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| OfficeError::io(parent, e))?;
        }
        if let Err(e) = std::fs::rename(&m.from, &m.to) {
            // Dừng giữa chừng: trả các tệp đã chuyển về chỗ cũ để thư mục không nửa nọ nửa kia.
            for d in done.iter().rev() {
                let _ = std::fs::rename(&d.to, &d.from);
            }
            return Err(OfficeError::io(&m.from, e));
        }
        done.push(m.clone());
        (ctx.progress)(i + 1, plan.moves.len());
    }
    if !done.is_empty() {
        let record = Journal { time: chrono::Local::now().format("%H:%M %d/%m/%Y").to_string(), dir: args.dir.clone(), moves: done };
        if let Some(dir) = journal.parent() {
            std::fs::create_dir_all(dir).map_err(|e| OfficeError::io(dir, e))?;
        }
        let bytes = serde_json::to_vec_pretty(&record).map_err(|e| OfficeError::Invalid(e.to_string()))?;
        crate::output::atomic_write(journal, &bytes)?;
    }
    Ok(TidyPlan { message: plan.message.replacen("Sẽ xếp", "Đã xếp", 1), ..plan })
}

fn undo_with(journal: &Path) -> Result<UndoReply> {
    let bytes = std::fs::read(journal).map_err(|_| OfficeError::Invalid("Chưa có lần dọn nào để hoàn tác.".into()))?;
    let record: Journal = serde_json::from_slice(&bytes).map_err(|e| OfficeError::Invalid(format!("Nhật ký dọn hỏng: {e}")))?;
    let mut restored = 0usize;
    let mut missing = 0usize;
    for m in record.moves.iter().rev() {
        if m.to.exists() && !m.from.exists() {
            std::fs::rename(&m.to, &m.from).map_err(|e| OfficeError::io(&m.to, e))?;
            restored += 1;
        } else {
            missing += 1;
        }
    }
    // Xoá các thư mục loại đã trống (không xoá thư mục có tệp người dùng tự để vào).
    let mut dirs: Vec<PathBuf> = record.moves.iter().filter_map(|m| m.to.parent().map(Path::to_path_buf)).collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    dirs.dedup();
    for d in dirs {
        let _ = std::fs::remove_dir(&d);
        if let Some(p) = d.parent().filter(|p| *p != record.dir) {
            let _ = std::fs::remove_dir(p);
        }
    }
    std::fs::remove_file(journal).map_err(|e| OfficeError::io(journal, e))?;
    let mut message = format!("Đã trả {restored} tệp về chỗ cũ trong {} (lần dọn lúc {}).", record.dir.display(), record.time);
    if missing > 0 {
        message.push_str(&format!(" {missing} tệp đã bị chuyển/xoá sau đó nên để nguyên."));
    }
    Ok(UndoReply { restored, message })
}

pub fn run_preview(args: TidyArgs, ctx: &mut ToolContext<'_>) -> Result<TidyPlan> {
    plan(&args, ctx)
}

pub fn run_apply(args: TidyArgs, ctx: &mut ToolContext<'_>) -> Result<TidyPlan> {
    apply_with(&args, ctx, &journal_path())
}

pub fn run_undo(_args: serde_json::Value, _ctx: &mut ToolContext<'_>) -> Result<UndoReply> {
    undo_with(&journal_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_run<T>(f: impl FnOnce(&mut ToolContext<'_>) -> T) -> T {
        let mut progress = |_: usize, _: usize| {};
        let cancelled = || false;
        let mut ctx = ToolContext { progress: &mut progress, cancelled: &cancelled, item: None, log: None };
        f(&mut ctx)
    }

    #[test]
    fn categories_by_type_name_and_content() {
        let dir = tempfile::tempdir().unwrap();
        let w = |n: &str, b: &[u8]| {
            let p = dir.path().join(n);
            std::fs::write(&p, b).unwrap();
            p
        };
        assert_eq!(category(&w("Báo cáo quý 3.docx", b"x")), Some("Tài liệu"));
        assert_eq!(category(&w("Screenshot 2026-12-01 at 10.15.png", b"x")), Some("Ảnh chụp màn hình"));
        assert_eq!(category(&w("Ảnh chụp màn hình 2026-12-02.png", b"x")), Some("Ảnh chụp màn hình"));
        assert_eq!(category(&w("IMG_2031.JPG", b"x")), Some("Ảnh"));
        assert_eq!(category(&w("0312345678_1C26TAA_123.xml", b"<?xml?><HDon><DLHDon><TTChung>")), Some("Hoá đơn"));
        assert_eq!(category(&w("cau-hinh.xml", b"<config/>")), None);
        assert_eq!(category(&w("Hoa_don_GTGT_thang_11.pdf", b"x")), Some("Hoá đơn"));
        assert_eq!(category(&w("setup.exe", b"x")), Some("Bộ cài"));
        assert_eq!(category(&w("phim.mp4.crdownload", b"x")), None);
        assert_eq!(category(&w("~$bao-cao.docx", b"x")), None);
        assert_eq!(category(&w("ghi-chu.xyz", b"x")), None);
    }

    #[test]
    fn duplicates_apply_and_undo_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("Downloads");
        std::fs::create_dir(&d).unwrap();
        std::fs::write(d.join("hop-dong.pdf"), b"same content").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(d.join("hop-dong (1).pdf"), b"same content").unwrap();
        std::fs::write(d.join("bang-luong.xlsx"), b"other").unwrap();
        std::fs::write(d.join("la.xyz"), b"?").unwrap();
        std::fs::create_dir(d.join("Tài liệu")).unwrap();
        std::fs::write(d.join("Tài liệu").join("hop-dong.pdf"), b"older different").unwrap();
        let journal = dir.path().join("data/tidy-undo.json");
        let args = TidyArgs { dir: d.clone(), by_month: false, duplicates: true };
        let plan = ctx_run(|c| apply_with(&args, c, &journal)).unwrap();
        assert_eq!(plan.kept, 1);
        assert!(d.join("Trùng lặp/hop-dong (1).pdf").exists(), "bản sau là bản trùng");
        assert!(d.join("Tài liệu/hop-dong (1).pdf").exists(), "trùng tên với tệp có sẵn → thêm (1), không đè");
        assert_eq!(std::fs::read(d.join("Tài liệu/hop-dong.pdf")).unwrap(), b"older different");
        assert!(d.join("Bảng tính/bang-luong.xlsx").exists());
        assert!(d.join("la.xyz").exists(), "tệp lạ để nguyên");
        let undo = undo_with(&journal).unwrap();
        assert_eq!(undo.restored, 3);
        assert!(d.join("hop-dong.pdf").exists() && d.join("hop-dong (1).pdf").exists() && d.join("bang-luong.xlsx").exists());
        assert!(!d.join("Trùng lặp").exists() && !d.join("Bảng tính").exists(), "thư mục tạo ra đã dọn");
        assert!(d.join("Tài liệu/hop-dong.pdf").exists(), "thư mục có sẵn của người dùng giữ nguyên");
    }
}
