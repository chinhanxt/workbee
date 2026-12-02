use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

use pdfium_render::prelude::{PdfRenderConfig, Pdfium, PdfiumError, PdfiumInternalError};

use crate::error::{WorkbeeError, Result};
use crate::ops::markdown::pages_to_markdown;
use crate::paths::find_pdfium_dir;

/// WHY: PDFium chỉ nạp một lần cho mỗi tiến trình. Bind lần hai trả lỗi, nên giữ một bản
/// dùng chung và lưu cả lỗi nạp để mọi lần gọi đều thấy cùng một nguyên nhân.
static PDFIUM: OnceLock<std::result::Result<Pdfium, String>> = OnceLock::new();

fn bind() -> std::result::Result<Pdfium, PdfiumError> {
    // WHY: `WORKBEE_PDFIUM_DIR` (cargo đặt sẵn lúc phát triển, xem `.cargo/config.toml`) được
    // đọc trong `find_pdfium_dir`, cùng thứ tự với bản đi kèm.
    let bindings = match find_pdfium_dir() {
        Some(dir) => Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&dir))?,
        None => Pdfium::bind_to_system_library()?,
    };
    Ok(Pdfium::new(bindings))
}

fn pdfium() -> Result<&'static Pdfium> {
    PDFIUM
        .get_or_init(|| bind().map_err(|error| error.to_string()))
        .as_ref()
        .map_err(|reason| {
            WorkbeeError::InvalidInput(format!("không tải được bộ đọc PDF: {reason}"))
        })
}

/// Tệp có chữ ký `%PDF-` trong 1 KB đầu (chuẩn PDF cho phép rác nhỏ trước chữ ký).
fn has_pdf_signature(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 1024];
    let read = std::fs::File::open(path)
        .and_then(|mut file| file.read(&mut head))
        .unwrap_or(0);
    head[..read].windows(5).any(|w| w == b"%PDF-")
}

fn load_error(path: &Path, error: PdfiumError) -> WorkbeeError {
    // WHY kiểm chữ ký trước: bản PDFium cho macOS báo tệp rác là "cần mật khẩu"; tệp không có `%PDF-`
    // thì chắc chắn không phải PDF, báo hỏng cấu trúc trên mọi nền tảng.
    if !matches!(error, PdfiumError::IoError(_)) && !has_pdf_signature(path) {
        return WorkbeeError::Corrupt {
            path: path.to_path_buf(),
            reason: "không đọc được cấu trúc PDF, file có thể bị hỏng".to_string(),
        };
    }
    let reason = match error {
        PdfiumError::IoError(source) => {
            return WorkbeeError::Io {
                path: path.to_path_buf(),
                source,
            }
        }
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            "file được bảo vệ bằng mật khẩu, Workbee chưa đọc được file có mật khẩu".to_string()
        }
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::SecurityError) => {
            "file bị chặn bởi cài đặt bảo mật của PDF".to_string()
        }
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FormatError) => {
            "không đọc được cấu trúc PDF, file có thể bị hỏng".to_string()
        }
        other => format!("bộ đọc PDF không mở được file: {other:?}"),
    };
    WorkbeeError::Corrupt {
        path: path.to_path_buf(),
        reason,
    }
}

/// Ghi lớp văn bản có sẵn của mọi trang PDF ra `out`. Không OCR.
pub fn pdf_to_text(path: &Path, out: &mut impl Write) -> Result<()> {
    let mut text = String::new();
    for page in pdf_pages_text(path)? {
        text.push_str(&page);
        text.push('\n');
    }
    write_all(path, out, &text)
}

/// Lớp văn bản ra Markdown: mỗi trang một mục `## Trang N`, không đoán cấu trúc trong trang.
pub fn pdf_to_markdown(path: &Path, out: &mut impl Write) -> Result<()> {
    write_all(path, out, &pages_to_markdown(&pdf_pages_text(path)?))
}

fn write_all(path: &Path, out: &mut impl Write, text: &str) -> Result<()> {
    out.write_all(text.as_bytes())
        .map_err(|source| WorkbeeError::Io {
            path: path.to_path_buf(),
            source,
        })
}

/// Chữ của từng trang. WHY: đọc hết mọi trang trước khi ghi byte nào. Nếu trang N không có chữ thì
/// cả file báo lỗi và `out` không nhận gì, để người gọi không bao giờ có file đầu ra cụt.
pub fn pdf_pages_text(path: &Path) -> Result<Vec<String>> {
    let pdfium = pdfium()?;
    let document = pdfium
        .load_pdf_from_file(path, None)
        .map_err(|error| load_error(path, error))?;

    let mut pages = Vec::new();
    for (index, page) in document.pages().iter().enumerate() {
        let number = index + 1;
        let text_layer = page.text().map_err(|error| WorkbeeError::Corrupt {
            path: path.to_path_buf(),
            reason: format!("không đọc được chữ của trang {number}: {error:?}"),
        })?;
        let text = text_layer.all();
        if text.trim().is_empty() {
            // WHY không dùng Corrupt: bản scan là file lành, chỉ chưa có lớp chữ; báo "bị hỏng" làm người dùng hiểu sai.
            // CLI và giao diện tự thêm tên file vào đầu thông báo InvalidInput.
            return Err(WorkbeeError::InvalidInput(format!(
                "trang {number} không có chữ có thể chọn (bản scan), hãy dùng Đọc chữ trong ảnh"
            )));
        }
        pages.push(text);
    }
    Ok(pages)
}

/// Số trang của PDF (để báo tiến độ trước khi dựng ảnh).
pub fn page_count(path: &Path) -> Result<usize> {
    let document = pdfium()?
        .load_pdf_from_file(path, None)
        .map_err(|error| load_error(path, error))?;
    Ok(document.pages().len() as usize)
}

/// Dựng trang `index` (từ 0) thành ảnh có cạnh dài nhất không quá `max_side` điểm ảnh, dùng cho bộ đọc
/// giấy tờ bằng AI. WHY từng trang: PDF scan dày trăm trang mà dựng hết một lúc thì tốn hàng GB RAM.
pub fn render_page(path: &Path, index: usize, max_side: u32) -> Result<image::DynamicImage> {
    let document = pdfium()?
        .load_pdf_from_file(path, None)
        .map_err(|error| load_error(path, error))?;
    let pages = document.pages();
    let page = pages.get(std::os::raw::c_int::try_from(index).unwrap_or(std::os::raw::c_int::MAX)).map_err(|error| WorkbeeError::Corrupt {
        path: path.to_path_buf(),
        reason: format!("không mở được trang {}: {error:?}", index + 1),
    })?;
    let side = i32::try_from(max_side).unwrap_or(i32::MAX);
    let config = PdfRenderConfig::new()
        .set_target_width(side)
        .set_maximum_width(side)
        .set_maximum_height(side);
    page.render_with_config(&config)
        .and_then(|bitmap| bitmap.as_image())
        .map_err(|error| WorkbeeError::Corrupt {
            path: path.to_path_buf(),
            reason: format!("không dựng được ảnh trang {}: {error:?}", index + 1),
        })
}

