//! Chuẩn bị đầu vào cho trợ lý: ảnh/PDF scan → từng trang JPEG thu nhỏ; Word/Excel/PDF/TXT → chữ.

use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat};
use workbee_office::error::{OfficeError, Result};

use crate::engine::Image;

/// Cạnh dài nhất của ảnh gửi model. WHY 1600: đủ nét cho chữ cỡ 10–12 trên trang A4 chụp điện thoại;
/// lớn hơn thì số "mẩu ảnh" model phải đọc tăng bình phương, chậm hẳn trên máy không có card rời.
pub const MAX_SIDE: u32 = 1600;

pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif", "heic", "avif"];

fn ext(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

pub fn is_image(path: &Path) -> bool {
    IMAGE_EXT.contains(&ext(path).as_str())
}

pub fn is_pdf(path: &Path) -> bool {
    ext(path) == "pdf"
}

/// Số trang ảnh của tệp (ảnh = 1, PDF = số trang).
pub fn page_count(path: &Path) -> Result<usize> {
    if is_pdf(path) {
        workbee_core::ops::pdf_text::page_count(path).map_err(|e| OfficeError::Invalid(e.to_string()))
    } else if is_image(path) {
        Ok(1)
    } else {
        Err(OfficeError::Invalid(format!(
            "{} không phải ảnh hay PDF.",
            path.file_name().unwrap_or_default().to_string_lossy()
        )))
    }
}

/// Trang `index` (từ 0) của ảnh/PDF thành JPEG đã thu nhỏ.
pub fn page_image(path: &Path, index: usize) -> Result<Image> {
    let picture: DynamicImage = if is_pdf(path) {
        workbee_core::ops::pdf_text::render_page(path, index, MAX_SIDE).map_err(|e| OfficeError::Invalid(e.to_string()))?
    } else {
        // WHY load_oriented: ảnh chụp điện thoại thường lưu xoay bằng EXIF; đọc thẳng thì chữ nằm ngang.
        workbee_core::load_oriented(path).map_err(|e| OfficeError::Invalid(e.to_string()))?
    };
    Ok(Image { jpeg: to_jpeg(&picture)? })
}

pub fn to_jpeg(picture: &DynamicImage) -> Result<Vec<u8>> {
    let scaled = if picture.width().max(picture.height()) > MAX_SIDE {
        picture.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Lanczos3)
    } else {
        picture.clone()
    };
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(scaled.to_rgb8())
        .write_to(&mut bytes, ImageFormat::Jpeg)
        .map_err(|e| OfficeError::Invalid(format!("Không chuẩn bị được ảnh: {e}")))?;
    Ok(bytes.into_inner())
}

/// Chữ của tài liệu (Word, Excel, PDF có lớp chữ, TXT/MD). `None` khi là ảnh/PDF scan (cần đọc bằng mắt AI).
pub fn document_text(path: &Path) -> Result<Option<String>> {
    if is_image(path) {
        return Ok(None);
    }
    if is_pdf(path) {
        return match workbee_core::ops::pdf_text::pdf_pages_text(path) {
            Ok(pages) => Ok(Some(pages.join("\n\n"))),
            // PDF scan (không có lớp chữ): đọc bằng mắt AI.
            Err(workbee_core::WorkbeeError::InvalidInput(_)) => Ok(None),
            Err(e) => Err(OfficeError::Invalid(e.to_string())),
        };
    }
    let paragraphs = workbee_office::compare::extract::paragraphs(path)?;
    Ok(Some(paragraphs.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_photo_is_scaled_down_to_max_side() {
        let photo = DynamicImage::new_rgb8(4000, 3000);
        let jpeg = to_jpeg(&photo).unwrap();
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!(back.width(), MAX_SIDE);
        assert_eq!(back.height(), 1200);
    }

    #[test]
    fn small_image_keeps_size() {
        let jpeg = to_jpeg(&DynamicImage::new_rgb8(800, 600)).unwrap();
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), (800, 600));
    }

    #[test]
    fn text_file_is_read_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "Dòng một\nDòng hai").unwrap();
        assert_eq!(document_text(&file).unwrap().unwrap(), "Dòng một\nDòng hai");
        assert!(document_text(&dir.path().join("x.png")).unwrap().is_none());
    }
}
