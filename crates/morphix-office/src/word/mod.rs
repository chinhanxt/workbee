//! Xử lý tài liệu Word (WordprocessingML) trực tiếp trên gói DOCX.
//!
//! Mỗi hàm `pub` tương ứng một nút của bản Tiện ích văn phòng v3.1 (vốn điều khiển Word qua COM);
//! ở đây sửa thẳng XML nên chạy được khi máy không có Word.

mod common;
mod fix;
mod format;
mod page_numbers;
mod pages;
pub mod schema;
mod sections;
mod security;
mod text;
mod toc;
pub mod watermark;

use crate::error::Result;
use crate::package::Package;
use crate::task::*;

pub use pages::parse_page_list;
pub use text::transform_text;
pub use watermark::{add_watermark, remove_watermark, WatermarkStyle};

/// Font, cỡ chữ, khổ giấy, lề, giãn dòng, cách đoạn, thụt lề.
pub fn format(pkg: &mut Package, o: &WordFormatOptions) -> Result<Outcome> {
    format::format(pkg, o)
}

/// Đánh số trang.
pub fn page_numbers(pkg: &mut Package, o: &WordPageNumberOptions) -> Result<Outcome> {
    page_numbers::page_numbers(pkg, o)
}

/// Xoá mọi trường số trang ở header/footer.
pub fn remove_page_numbers(pkg: &mut Package) -> Result<Outcome> {
    page_numbers::remove_page_numbers(pkg)
}

/// Gộp mọi section thành một.
pub fn remove_sections(pkg: &mut Package) -> Result<Outcome> {
    sections::remove_sections(pkg)
}

/// Đếm section, không sửa file.
pub fn count_sections(pkg: &mut Package) -> Result<Outcome> {
    sections::count_sections(pkg)
}

/// Đổi hướng giấy và lề cho mọi section.
pub fn orientation(pkg: &mut Package, o: &WordOrientationOptions) -> Result<Outcome> {
    sections::orientation(pkg, o)
}

/// Xoay một số trang (tạo section riêng cho chúng).
pub fn rotate_pages(pkg: &mut Package, o: &WordRotatePagesOptions) -> Result<Outcome> {
    sections::rotate_pages(pkg, o)
}

/// Về khổ dọc và xoá Section Break.
pub fn reset_orientation(pkg: &mut Package) -> Result<Outcome> {
    sections::reset_orientation(pkg)
}

/// Chữ đầu trang/chân trang và mục lục.
pub fn header_toc(pkg: &mut Package, o: &WordHeaderTocOptions) -> Result<Outcome> {
    toc::header_toc(pkg, o)
}

/// Đánh dấu cập nhật mục lục khi mở file.
pub fn update_toc(pkg: &mut Package) -> Result<Outcome> {
    toc::update_toc(pkg)
}

/// Style Heading 1–4 theo Nghị định 30.
pub fn nd30_headings(pkg: &mut Package) -> Result<Outcome> {
    format::nd30_headings(pkg)
}

/// Sửa lỗi định dạng nhanh.
pub fn fix(pkg: &mut Package, o: &WordFixOptions) -> Result<Outcome> {
    fix::fix(pkg, o)
}

/// Đổi ngoặc kép.
pub fn quotes(pkg: &mut Package, o: &QuoteOptions) -> Result<Outcome> {
    fix::quotes(pkg, o)
}

/// Tác giả, tiêu đề, xoá thông tin cá nhân, khoá/mở khoá.
pub fn security(pkg: &mut Package, o: &SecurityOptions) -> Result<Outcome> {
    security::security(pkg, o)
}

/// Đổi bảng mã tiếng Việt cho mọi chữ (kèm đổi font).
pub fn convert_encoding(pkg: &mut Package, o: &EncodingOptions) -> Result<Outcome> {
    text::convert_encoding(pkg, o)
}

/// Đổi chữ hoa/thường cho mọi chữ.
pub fn change_case(pkg: &mut Package, o: &CaseOptions) -> Result<Outcome> {
    text::change_case(pkg, o)
}

/// Áp font/khổ/lề/giãn dòng mặc định vào một template (Normal.dotm) — dùng bởi `system`.
pub fn apply_defaults_to_template(pkg: &mut Package, o: &WordFormatOptions) -> Result<Outcome> {
    format::apply_defaults_to_template(pkg, o)
}
