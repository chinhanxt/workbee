//! Dọn macro virus (bản gốc: FIXOFFICE / Office Macro Cleaner).
//!
//! 1. Thư mục tự chạy của Word/Excel (STARTUP, XLSTART): file có macro mà không phải add-in đi kèm
//!    bị chuyển vào thư mục cách ly của Workbee (không xoá, khôi phục được). Sổ macro cá nhân
//!    PERSONAL.XLSB được giữ vì Excel tạo nó cho người dùng.
//! 2. Các thư mục người dùng chọn (quét cả thư mục con, bỏ qua thư mục BACKUP): mỗi file DOCM/XLSM/DOTM/XLTM
//!    được sao lưu vào `BACKUP/` cạnh nó, gỡ macro thành DOCX/XLSX/DOTX/XLTX, rồi bỏ file gốc —
//!    đúng cách bản gốc làm. Gặp file đích đã có thì bỏ qua để không ghi đè.
//!    File DOC/XLS cũ có macro chỉ được báo (định dạng nhị phân, cần mở bằng Office để lưu lại).

use std::path::{Path, PathBuf};

use super::addins::is_bundled;
use super::{timestamp, Host, OfficeApp, SystemItem, SystemReport};
use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::Outcome;

const MACRO_EXTENSIONS: &[&str] = &["docm", "dotm", "xlsm", "xltm"];
const LEGACY_EXTENSIONS: &[&str] = &["doc", "dot", "xls", "xlt", "xla"];
/// Giới hạn độ sâu khi quét thư mục, phòng vòng lặp liên kết và ổ đĩa quá sâu.
const MAX_DEPTH: usize = 32;

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Mẫu `_VBA_PROJECT` dạng UTF-16LE: tên luồng VBA trong file Office nhị phân (OLE).
fn ole_has_vba(bytes: &[u8]) -> bool {
    const OLE_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    if !bytes.starts_with(&OLE_MAGIC) {
        return false;
    }
    let needle: Vec<u8> = "_VBA_PROJECT"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    bytes.windows(needle.len()).any(|w| w == needle.as_slice())
}

/// File (OOXML hoặc OLE) có chứa macro VBA không.
pub fn file_has_macros(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    if bytes.starts_with(b"PK") {
        return Package::from_bytes(&bytes, path).is_ok_and(|p| crate::macros::has_macros(&p));
    }
    ole_has_vba(&bytes)
}

pub fn clean(host: &Host, folders: &[PathBuf]) -> Result<SystemReport> {
    let mut items = Vec::new();
    let mut quarantined = 0;
    let quarantine = host.quarantine_dir().join(timestamp());
    for app in [OfficeApp::Word, OfficeApp::Excel] {
        let Some(dir) = host.startup_dir(app) else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file())
            .collect();
        files.sort();
        for file in files {
            let name = name_of(&file);
            if is_bundled(&file) {
                items.push(SystemItem::new(name, "Tiện ích gắn thêm của Workbee — giữ", Some(file)));
                continue;
            }
            if !file_has_macros(&file) {
                continue;
            }
            if name.to_ascii_lowercase().starts_with("personal.xls") {
                items.push(SystemItem::new(name, "Sổ mã lệnh tự động cá nhân — giữ", Some(file)));
                continue;
            }
            let dest = quarantine.join(app.label()).join(&name);
            move_file(&file, &dest)?;
            quarantined += 1;
            items.push(SystemItem::new(
                name,
                format!("Đã cách ly khỏi {} (tự chạy, có mã lệnh tự động)", app.label()),
                Some(dest),
            ));
        }
    }

    let mut cleaned = 0;
    let mut skipped = 0;
    for root in folders {
        if !root.is_dir() {
            return Err(OfficeError::Invalid(format!(
                "Thư mục {} không tồn tại hoặc không truy cập được.",
                root.display()
            )));
        }
        let mut files = Vec::new();
        collect(root, 0, &mut files);
        files.sort();
        files.dedup();
        for file in files {
            let ext = ext_lower(&file);
            if LEGACY_EXTENSIONS.contains(&ext.as_str()) {
                if file_has_macros(&file) {
                    items.push(SystemItem::new(
                        name_of(&file),
                        "Định dạng cũ có mã lệnh tự động — mở bằng Office và lưu lại dạng .docx/.xlsx",
                        Some(file),
                    ));
                    skipped += 1;
                }
                continue;
            }
            match clean_file(&file) {
                Ok(Some(dest)) => {
                    cleaned += 1;
                    items.push(SystemItem::new(name_of(&file), "Đã gỡ mã lệnh tự động", Some(dest)));
                }
                Ok(None) => {}
                Err(error) => {
                    skipped += 1;
                    items.push(SystemItem::new(
                        name_of(&file),
                        error.to_string(),
                        Some(file),
                    ));
                }
            }
        }
    }
    let message = format!(
        "Đã cách ly {quarantined} file tự chạy, gỡ mã lệnh tự động ở {cleaned} file, bỏ qua/lỗi {skipped}.{}",
        if quarantined > 0 {
            format!(" File cách ly nằm ở {}.", quarantine.display())
        } else {
            String::new()
        }
    );
    Ok(SystemReport { message, items })
}

/// Tìm file có thể chứa macro trong `dir` (đệ quy), bỏ thư mục BACKUP, thư mục ẩn, liên kết và file khoá `~$`.
fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = name_of(&path);
        if kind.is_symlink() || name.starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            if !name.eq_ignore_ascii_case("BACKUP") {
                collect(&path, depth + 1, out);
            }
        } else if kind.is_file() && !name.starts_with("~$") {
            let ext = ext_lower(&path);
            if MACRO_EXTENSIONS.contains(&ext.as_str()) || LEGACY_EXTENSIONS.contains(&ext.as_str())
            {
                out.push(path);
            }
        }
    }
}

/// Gỡ macro một file: sao lưu vào BACKUP/, ghi file không macro cạnh nó, xoá file gốc.
/// Trả `None` khi file không có gì để gỡ.
pub fn clean_file(file: &Path) -> Result<Option<PathBuf>> {
    let mut pkg = Package::open(file)?;
    let (message, new_ext) = match crate::macros::remove_macros(&mut pkg)? {
        Outcome::Unchanged { .. } => return Ok(None),
        Outcome::Modified {
            message,
            new_extension,
        } => (message, new_extension),
    };
    let ext = new_ext
        .map(str::to_string)
        .unwrap_or_else(|| ext_lower(file));
    let dest = file.with_extension(&ext);
    if dest != file && dest.exists() {
        return Err(OfficeError::Invalid(format!(
            "Bỏ qua: đã có {} (tránh ghi đè).",
            name_of(&dest)
        )));
    }
    let dir = file.parent().unwrap_or_else(|| Path::new("."));
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let backup = dir
        .join("BACKUP")
        .join(format!("{stem}_{}.{}.BAK", timestamp(), ext_lower(file)));
    std::fs::create_dir_all(backup.parent().unwrap_or(dir))
        .map_err(|e| OfficeError::io(&backup, e))?;
    std::fs::copy(file, &backup).map_err(|e| OfficeError::io(&backup, e))?;
    pkg.save_to(&dest)?;
    if dest != file {
        std::fs::remove_file(file).map_err(|e| OfficeError::io(file, e))?;
    }
    tracing::info!(file = %file.display(), %message, "đã gỡ macro");
    Ok(Some(dest))
}

fn move_file(from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| OfficeError::io(parent, e))?;
    }
    if std::fs::rename(from, to).is_err() {
        // WHY chép rồi xoá: thư mục cách ly có thể nằm trên ổ khác (rename không qua được ổ).
        std::fs::copy(from, to).map_err(|e| OfficeError::io(to, e))?;
        std::fs::remove_file(from).map_err(|e| OfficeError::io(from, e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_vba_stream_in_ole_files() {
        let mut bytes = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0];
        assert!(!ole_has_vba(&bytes));
        bytes.extend("_VBA_PROJECT".encode_utf16().flat_map(u16::to_le_bytes));
        assert!(ole_has_vba(&bytes));
        assert!(!ole_has_vba(b"PK\x03\x04"));
    }
}
