//! Mở rộng đích (file/thư mục) và đặt tên, ghi file kết quả.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{OfficeError, Result};
use crate::task::FileFamily;

/// Hậu tố file kết quả khi không ghi đè, theo kiểu của Workbee (`-nen`, `-sach`...).
pub const SUFFIX_OFFICE: &str = "-vp";

pub const WORD_EXTENSIONS: &[&str] = &["docx", "docm", "dotx", "dotm"];
pub const EXCEL_EXTENSIONS: &[&str] = &["xlsx", "xlsm", "xltx", "xltm", "xlam"];
pub const TEXT_EXTENSIONS: &[&str] = &["txt", "csv", "md", "srt", "html", "htm"];

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub fn is_word(path: &Path) -> bool {
    WORD_EXTENSIONS.contains(&ext_lower(path).as_str())
}

pub fn is_excel(path: &Path) -> bool {
    EXCEL_EXTENSIONS.contains(&ext_lower(path).as_str())
}

pub fn is_text(path: &Path) -> bool {
    TEXT_EXTENSIONS.contains(&ext_lower(path).as_str())
}

/// File có hợp với nhóm việc không.
pub fn accepts(family: FileFamily, path: &Path) -> bool {
    match family {
        FileFamily::Word => is_word(path),
        FileFamily::Excel => is_excel(path),
        FileFamily::WordExcel => is_word(path) || is_excel(path),
        FileFamily::WordExcelText => is_word(path) || is_excel(path) || is_text(path),
    }
}

/// File khoá tạm của Office (`~$abc.docx`) hoặc file ẩn: bỏ qua khi quét thư mục.
fn is_lock_or_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("~$") || n.starts_with('.'))
}

/// Danh sách file cần xử lý: file giữ nguyên (kể cả khi sai loại, để báo lỗi rõ), thư mục mở
/// thành các file hợp loại ở cấp đầu, sắp theo tên. Bỏ file kết quả `-vp` của lần chạy trước.
pub fn expand_targets(family: FileFamily, targets: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for target in targets {
        if target.is_dir() {
            let mut found: Vec<PathBuf> = std::fs::read_dir(target)
                .map_err(|e| OfficeError::io(target, e))?
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|p| p.is_file() && accepts(family, p) && !is_lock_or_hidden(p))
                .filter(|p| {
                    !p.file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.ends_with(SUFFIX_OFFICE))
                })
                .collect();
            found.sort();
            out.extend(found);
        } else {
            out.push(target.clone());
        }
    }
    Ok(out)
}

/// Đường dẫn kết quả khi ghi file mới: `tên-vp.đuôi`, trùng thì `tên-vp (1).đuôi`...
pub fn new_file_path(input: &Path, extension: &str) -> PathBuf {
    let dir = input.parent().unwrap_or_else(|| Path::new(""));
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "tai-lieu".into());
    let base = format!("{stem}{SUFFIX_OFFICE}");
    let first = dir.join(format!("{base}.{extension}"));
    if !first.exists() {
        return first;
    }
    (1..10_000)
        .map(|n| dir.join(format!("{base} ({n}).{extension}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Ghi bytes vào `path`: ghi file tạm cùng thư mục rồi đổi tên đè lên, để file đích không bao giờ dở dang.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| OfficeError::io(path, e))?;
    temp.write_all(bytes).map_err(|e| OfficeError::io(path, e))?;
    temp.as_file().sync_all().map_err(|e| OfficeError::io(path, e))?;
    set_normal_permissions(temp.as_file(), path).map_err(|e| OfficeError::io(path, e))?;
    temp.persist(path)
        .map_err(|e| OfficeError::io(path, e.error))?;
    Ok(())
}

/// Tệp tạm được tạo với quyền 0600; tệp kết quả phải như tệp thường: ghi đè thì giữ quyền của tệp cũ,
/// tệp mới thì 0644 (người khác đọc được khi chia sẻ thư mục, chép sang USB...).
pub fn set_normal_permissions(file: &std::fs::File, target: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(target)
            .map(|m| m.permissions().mode() & 0o7777)
            .unwrap_or(0o644);
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    {
        let _ = (file, target);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_expansion_filters_by_family_and_skips_lock_files() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.docx", "b.xlsx", "~$a.docx", "c.txt", "a-vp.docx", "d.DOCM"] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        let files = expand_targets(FileFamily::Word, &[dir.path().to_path_buf()]).unwrap();
        let names: Vec<_> = files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.docx", "d.DOCM"]);
    }

    #[cfg(unix)]
    #[test]
    fn written_files_are_readable_like_normal_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let fresh = dir.path().join("moi.docx");
        atomic_write(&fresh, b"x").unwrap();
        assert_eq!(std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777, 0o644);
        let existing = dir.path().join("cu.docx");
        std::fs::write(&existing, b"a").unwrap();
        std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(0o664)).unwrap();
        atomic_write(&existing, b"b").unwrap();
        assert_eq!(std::fs::metadata(&existing).unwrap().permissions().mode() & 0o777, 0o664);
    }

    #[test]
    fn new_file_path_avoids_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("bao cao.docx");
        assert_eq!(new_file_path(&input, "docx"), dir.path().join("bao cao-vp.docx"));
        std::fs::write(dir.path().join("bao cao-vp.docx"), b"x").unwrap();
        assert_eq!(new_file_path(&input, "docx"), dir.path().join("bao cao-vp (1).docx"));
    }
}
