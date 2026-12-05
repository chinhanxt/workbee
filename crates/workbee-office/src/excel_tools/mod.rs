//! Công cụ Excel nâng cao (thay các lệnh tương tác của add-in VnTools, chạy không cần Excel):
//! xử lý theo cột, gộp/tách workbook, hiện sheet ẩn.

pub mod audit;
pub mod columns;
pub mod combine;
pub mod inspect;
pub mod model;
pub mod reconcile;
pub mod summary;
pub mod writer;

use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::output::new_file_path;
use crate::package::Package;
use crate::task::OutputMode;

pub(crate) fn one() -> u32 {
    1
}

/// Nơi ghi kết quả cho một file nguồn theo chế độ ghi.
pub(crate) fn destination(input: &Path, output: OutputMode) -> PathBuf {
    match output {
        OutputMode::Overwrite => input.to_path_buf(),
        OutputMode::NewFile => {
            let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("xlsx");
            new_file_path(input, ext)
        }
    }
}

/// Ghi gói ra đích theo chế độ ghi, trả đường dẫn đã ghi.
pub(crate) fn save(pkg: &Package, input: &Path, output: OutputMode) -> Result<PathBuf> {
    let target = destination(input, output);
    pkg.save_to(&target)?;
    Ok(target)
}

/// Đường dẫn không trùng file có sẵn (`tên.xlsx`, `tên (1).xlsx`...).
pub(crate) fn free_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let dir = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    (1..10_000)
        .map(|n| {
            dir.join(if ext.is_empty() {
                format!("{stem} ({n})")
            } else {
                format!("{stem} ({n}).{ext}")
            })
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| path.to_path_buf())
}
