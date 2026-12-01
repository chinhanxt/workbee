//! Công cụ PDF và OCR: chuyển Word/Excel/PowerPoint sang PDF, gộp/tách/xoay/xoá/trích trang,
//! đánh số trang, nén, chữ chìm (PDF và Word), nhận dạng chữ tiếng Việt.
//!
//! Các việc chuyển định dạng và OCR dùng chương trình có sẵn trên máy (LibreOffice hoặc Microsoft
//! Office, Tesseract, Poppler/Ghostscript); các việc trên PDF tự làm bằng `lopdf`.

pub mod convert;
pub mod doc;
pub mod engine;
pub mod font;
pub mod ocr;
pub mod ops;
pub mod watermark;
