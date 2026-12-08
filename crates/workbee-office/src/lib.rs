//! Tiện ích văn phòng của Workbee.
//!
//! Gộp các tính năng của "Tiện ích văn phòng v3.1" (AutoIt + VBA, chỉ chạy Windows với MS Office)
//! vào Workbee bằng cách sửa trực tiếp file DOCX/XLSX, nên chạy được trên Windows, macOS và Linux
//! mà không cần cài Office. Các việc gắn với cấu hình Office trên máy nằm ở `system`.

pub mod admin;
pub mod compare;
pub mod deps;
pub mod error;
pub mod excel;
pub mod excel_tools;
pub mod macros;
pub mod media_compress;
pub mod output;
pub mod package;
pub mod pdf;
pub mod props;
pub mod qr;
pub mod rename;
pub mod system;
pub mod task;
pub mod tidy;
pub mod tools;
pub mod vn;
pub mod word;
pub mod xml;

use std::path::{Path, PathBuf};

pub use error::{OfficeError, Result};
pub use task::*;

use output::{atomic_write, expand_targets, is_excel, is_text, is_word, new_file_path};
use package::Package;

/// Chạy một yêu cầu trên mọi file đích, từng file một. Lỗi của một file không dừng các file khác.
///
/// `progress(done, total)` được gọi trước mỗi file và khi xong; `cancelled()` trả `true` thì dừng
/// trước file kế tiếp.
pub fn run(
    request: &OfficeRequest,
    progress: &mut dyn FnMut(usize, usize),
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<FileReport>> {
    run_streaming(request, progress, &mut |_| {}, cancelled)
}

/// Như `run`, thêm `item` nhận kết quả từng file ngay khi xong để giao diện hiện dần.
pub fn run_streaming(
    request: &OfficeRequest,
    progress: &mut dyn FnMut(usize, usize),
    item: &mut dyn FnMut(&FileReport),
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<FileReport>> {
    let files = expand_targets(request.task.family(), &request.targets)?;
    if files.is_empty() {
        return Err(OfficeError::Invalid(
            "Không có file nào hợp với việc này trong các mục đã chọn.".into(),
        ));
    }
    let total = files.len();
    let mut reports = Vec::with_capacity(total);
    for (index, file) in files.iter().enumerate() {
        if cancelled() {
            break;
        }
        progress(index, total);
        // WHY catch_unwind: file hỏng kiểu lạ có thể làm lộ lỗi lập trình; chỉ file đó báo lỗi, cả lô vẫn chạy tiếp.
        let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            process_file(&request.task, file, request.output)
        }))
        .unwrap_or_else(|panic| {
            let detail = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("không rõ");
            tracing::error!(file = %file.display(), detail, "office task panicked");
            Err(OfficeError::Invalid(format!(
                "Lỗi nội bộ khi xử lý file này ({detail}). File gốc không bị thay đổi."
            )))
        });
        let report = match attempt {
            Ok((output, message)) => FileReport {
                input: file.clone(),
                output,
                ok: true,
                message,
            },
            Err(error) => FileReport {
                input: file.clone(),
                output: None,
                ok: false,
                message: error.to_string(),
            },
        };
        tracing::info!(file = %file.display(), ok = report.ok, message = %report.message, "office task");
        item(&report);
        reports.push(report);
    }
    progress(reports.len(), total);
    Ok(reports)
}

/// Xử lý một file; trả (file đã ghi, thông điệp).
pub fn process_file(
    task: &OfficeTask,
    file: &Path,
    output: OutputMode,
) -> Result<(Option<PathBuf>, String)> {
    if !output::accepts(task.family(), file) {
        return Err(OfficeError::Invalid(format!(
            "{} không phải loại file dùng được cho việc này.",
            file.file_name().unwrap_or_default().to_string_lossy()
        )));
    }
    if is_text(file) {
        return process_text_file(task, file, output);
    }
    let mut pkg = Package::open(file)?;
    let outcome = apply(task, &mut pkg, file)?;
    match outcome {
        Outcome::Unchanged { message } => Ok((None, message)),
        Outcome::Modified {
            message,
            new_extension,
        } => {
            let ext = new_extension
                .map(str::to_string)
                .unwrap_or_else(|| output_extension(file));
            let target = destination(file, &ext, output, new_extension.is_some());
            pkg.save_to(&target)?;
            if output == OutputMode::Overwrite && target != file {
                // WHY: đổi đuôi khi ghi đè (gỡ macro .docm → .docx) thì file cũ chính là thứ cần bỏ.
                std::fs::remove_file(file).map_err(|e| OfficeError::io(file, e))?;
            }
            Ok((Some(target), message))
        }
    }
}

fn output_extension(file: &Path) -> String {
    file.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("docx")
        .to_string()
}

fn destination(file: &Path, ext: &str, output: OutputMode, ext_changed: bool) -> PathBuf {
    match output {
        OutputMode::Overwrite if !ext_changed => file.to_path_buf(),
        OutputMode::Overwrite => {
            let plain = file.with_extension(ext);
            if plain.exists() {
                new_file_path(file, ext)
            } else {
                plain
            }
        }
        OutputMode::NewFile => new_file_path(file, ext),
    }
}

/// Áp một việc lên gói trong bộ nhớ.
pub fn apply(task: &OfficeTask, pkg: &mut Package, file: &Path) -> Result<Outcome> {
    use OfficeTask::*;
    let word = is_word(file);
    let excel = is_excel(file);
    match task {
        WordFormat(o) => word::format(pkg, o),
        WordPageNumbers(o) => word::page_numbers(pkg, o),
        WordRemovePageNumbers => word::remove_page_numbers(pkg),
        WordRemoveSections => word::remove_sections(pkg),
        WordCountSections => word::count_sections(pkg),
        WordOrientation(o) => word::orientation(pkg, o),
        WordRotatePages(o) => word::rotate_pages(pkg, o),
        WordResetOrientation => word::reset_orientation(pkg),
        WordHeaderToc(o) => word::header_toc(pkg, o),
        WordUpdateToc => word::update_toc(pkg),
        WordNd30Headings => word::nd30_headings(pkg),
        WordFix(o) => word::fix(pkg, o),
        WordQuotes(o) => word::quotes(pkg, o),
        WordSecurity(o) => word::security(pkg, o),
        ExcelPageNumbers(o) => excel::page_numbers(pkg, o),
        ExcelPrintSetup(o) => excel::print_setup(pkg, o),
        ExcelResetPrint { all_sheets } => excel::reset_print(pkg, *all_sheets),
        ExcelNormalizeDates => excel::normalize_dates(pkg),
        ExcelSecurity(o) => excel::security(pkg, o),
        ExcelCleanup(o) => excel::cleanup(pkg, o),
        ConvertEncoding(o) if word => word::convert_encoding(pkg, o),
        ConvertEncoding(o) if excel => excel::convert_encoding(pkg, o),
        ChangeCase(o) if word => word::change_case(pkg, o),
        ChangeCase(o) if excel => excel::change_case(pkg, o),
        RemoveMacros => macros::remove_macros(pkg),
        ConvertEncoding(_) | ChangeCase(_) => Err(OfficeError::Invalid(
            "Loại file không hỗ trợ việc này.".into(),
        )),
    }
}

/// File chữ thuần: chỉ đổi bảng mã hoặc hoa/thường.
fn process_text_file(
    task: &OfficeTask,
    file: &Path,
    output: OutputMode,
) -> Result<(Option<PathBuf>, String)> {
    let bytes = std::fs::read(file).map_err(|e| OfficeError::io(file, e))?;
    let had_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let text = match std::str::from_utf8(if had_bom { &bytes[3..] } else { &bytes }) {
        Ok(s) => s.to_string(),
        // WHY cp1252: file TCVN3/VNI cũ lưu một byte mỗi ký tự; font legacy hiển thị chúng theo bảng 1252.
        Err(_) => vn::decode_cp1252(&bytes),
    };
    let (converted, message, legacy_out) = match task {
        OfficeTask::ConvertEncoding(o) => (
            vn::convert(&text, o.from, o.to),
            format!("Đã đổi bảng mã {} → {}.", o.from.label(), o.to.label()),
            vn::is_single_byte(o.to),
        ),
        OfficeTask::ChangeCase(o) => (
            vn::change_case(&text, o.mode),
            "Đã đổi chữ hoa/thường.".to_string(),
            false,
        ),
        _ => {
            return Err(OfficeError::Invalid(
                "File chữ chỉ dùng được cho đổi bảng mã hoặc hoa/thường.".into(),
            ))
        }
    };
    let out_bytes = if legacy_out {
        vn::encode_cp1252(&converted).unwrap_or_else(|| converted.clone().into_bytes())
    } else if had_bom {
        let mut v = vec![0xEF, 0xBB, 0xBF];
        v.extend_from_slice(converted.as_bytes());
        v
    } else {
        converted.into_bytes()
    };
    let target = destination(file, &output_extension(file), output, false);
    atomic_write(&target, &out_bytes)?;
    Ok((Some(target), message))
}
