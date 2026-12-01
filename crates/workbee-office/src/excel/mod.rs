//! Xử lý bảng tính Excel (SpreadsheetML) trực tiếp trên gói XLSX.
//!
//! Thay phần Excel của Tiện ích văn phòng v3.1 (điều khiển Excel qua COM) và một số lệnh dọn file
//! của add-in VnTools; chạy được trên mọi hệ điều hành, không cần cài Excel.

mod cleanup;
mod dates;
mod header_footer;
mod print;
mod schema;
mod security;
mod sheets;
mod styles;
mod text;

use crate::error::Result;
use crate::package::Package;
use crate::task::*;

pub use dates::{excel_serial, is_date_format, parse_dmy};
pub use header_footer::{page_code, strip_page_numbers, Sections};
pub use print::parse_title_rows;
pub use security::{hash_password, PasswordHash};
pub use print::column_index;
pub use schema::{STYLESHEET, WORKSHEET, XF};
pub use sheets::{
    default_column_width, ensure_min_column_width, list_sheets, num, quote_sheet_name, truthy,
    workbook_part, SheetInfo,
};
pub use styles::{ensure_styles, push_counted, set_count, shared_strings_part, string_item_text, styles_part};
pub use text::{transform_item, transform_strings, FontFn, TextFn};

/// Thêm hoặc xoá số trang ở header/footer.
pub fn page_numbers(pkg: &mut Package, o: &ExcelPageNumberOptions) -> Result<Outcome> {
    header_footer::page_numbers(pkg, o)
}

/// Thiết lập trang in.
pub fn print_setup(pkg: &mut Package, o: &ExcelPrintOptions) -> Result<Outcome> {
    print::print_setup(pkg, o)
}

/// Khôi phục trang in mặc định.
pub fn reset_print(pkg: &mut Package, all_sheets: bool) -> Result<Outcome> {
    print::reset_print(pkg, all_sheets)
}

/// Chuẩn hoá ngày tháng sang dd/mm/yyyy.
pub fn normalize_dates(pkg: &mut Package) -> Result<Outcome> {
    dates::normalize_dates(pkg)
}

/// Tác giả/tiêu đề, xoá thông tin cá nhân, khoá/mở khoá.
pub fn security(pkg: &mut Package, o: &SecurityOptions) -> Result<Outcome> {
    security::security(pkg, o)
}

/// Xoá Name ẩn, Name lỗi, style thừa.
pub fn cleanup(pkg: &mut Package, o: &ExcelCleanupOptions) -> Result<Outcome> {
    cleanup::cleanup(pkg, o)
}

/// Đổi bảng mã tiếng Việt cho mọi chữ trong workbook.
pub fn convert_encoding(pkg: &mut Package, o: &EncodingOptions) -> Result<Outcome> {
    text::convert_encoding(pkg, o)
}

/// Đổi hoa/thường cho mọi chữ trong workbook.
pub fn change_case(pkg: &mut Package, o: &CaseOptions) -> Result<Outcome> {
    text::change_case(pkg, o)
}
