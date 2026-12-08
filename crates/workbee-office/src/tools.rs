//! Công cụ mở rộng gọi theo tên: giao diện gửi `office_tool(name, args)` với `args` là JSON riêng
//! của từng công cụ; kết quả trả JSON. Mỗi công cụ tự định nghĩa kiểu tham số/kết quả trong module
//! của nó và đăng ký một nhánh trong `run_tool`.

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::error::{OfficeError, Result};

/// Ngữ cảnh chạy: báo tiến trình `(xong, tổng)` và hỏi người dùng đã bấm Dừng chưa.
pub struct ToolContext<'a> {
    pub progress: &'a mut dyn FnMut(usize, usize),
    pub cancelled: &'a dyn Fn() -> bool,
    /// Nhận kết quả từng file ngay khi xong (giao diện hiện dần, không chờ cả lô). `None`: không cần.
    pub item: Option<&'a mut dyn FnMut(&crate::task::FileReport)>,
    /// Nhận từng dòng nhật ký của việc dài (cài thành phần...). `None`: không cần.
    pub log: Option<&'a mut dyn FnMut(&str)>,
}

impl ToolContext<'_> {
    /// Gửi một dòng nhật ký cho giao diện (nếu có người nghe).
    pub fn log_line(&mut self, line: &str) {
        if let Some(sink) = self.log.as_mut() {
            sink(line);
        }
    }

    /// Báo kết quả một file cho giao diện (nếu có người nghe).
    pub fn emit(&mut self, report: &crate::task::FileReport) {
        if let Some(sink) = self.item.as_mut() {
            sink(report);
        }
    }
}

/// Đọc tham số JSON thành kiểu của công cụ, lỗi thì báo rõ tên công cụ.
pub fn args<T: DeserializeOwned>(name: &str, value: serde_json::Value) -> Result<T> {
    serde_json::from_value(value).map_err(|error| {
        OfficeError::Invalid(format!("Tham số của công cụ {name} không hợp lệ: {error}"))
    })
}

/// Ghi kết quả của công cụ ra JSON.
pub fn reply<T: Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value)
        .map_err(|error| OfficeError::Invalid(format!("Không ghi được kết quả: {error}")))
}

/// Chạy công cụ `name`. Thêm công cụ mới: thêm một nhánh `"tên" => module::run(args(name, value)?, ctx).and_then(reply)`.
pub fn run_tool(
    name: &str,
    value: serde_json::Value,
    ctx: &mut ToolContext<'_>,
) -> Result<serde_json::Value> {
    use crate::admin::{mail_merge, nd30_check, templates};
    use crate::excel_tools::{columns, combine, inspect};
    use crate::pdf;
    match name {
        // Văn bản hành chính
        "merge_inspect" => mail_merge::inspect(args(name, value)?).and_then(reply),
        "merge_fields" => mail_merge::fields(args(name, value)?).and_then(reply),
        "merge_run" => mail_merge::run(args(name, value)?, ctx).and_then(reply),
        "nd30_check" => nd30_check::check(args(name, value)?).and_then(reply),
        "nd30_fix" => nd30_check::fix(args(name, value)?, ctx).and_then(reply),
        "template_list" => reply(templates::list()),
        "template_create" => templates::create(args(name, value)?).and_then(reply),
        // PDF, chữ chìm, OCR
        "pdf_engines" => reply(pdf::engine::detect().status()),
        "pdf_convert" => pdf::convert::convert(args(name, value)?, ctx).and_then(reply),
        "pdf_merge" => pdf::ops::merge(args(name, value)?, ctx).and_then(reply),
        "pdf_split" => pdf::ops::split(args(name, value)?, ctx).and_then(reply),
        "pdf_pages" => pdf::ops::pages(args(name, value)?, ctx).and_then(reply),
        "pdf_number" => pdf::ops::number(args(name, value)?, ctx).and_then(reply),
        "pdf_compress" => pdf::ops::compress(args(name, value)?, ctx).and_then(reply),
        "watermark_add" => pdf::watermark::add(args(name, value)?, ctx).and_then(reply),
        "watermark_remove" => pdf::watermark::remove(args(name, value)?, ctx).and_then(reply),
        "ocr_status" => reply(pdf::ocr::status()),
        "ocr_run" => pdf::ocr::run(args(name, value)?, ctx).and_then(reply),
        // Excel nâng cao: theo cột, gộp/tách, hiện sheet ẩn.
        "xl_inspect" => inspect::inspect(args(name, value)?).and_then(reply),
        "xl_column" => columns::run(args(name, value)?).and_then(reply),
        "xl_audit" => crate::excel_tools::audit::run(args(name, value)?).and_then(reply),
        "xl_reconcile" => crate::excel_tools::reconcile::run(args(name, value)?).and_then(reply),
        "xl_summary" => crate::excel_tools::summary::run(args(name, value)?, ctx).and_then(reply),
        "qr_make" => crate::qr::make(args(name, value)?).and_then(reply),
        "qr_banks" => reply(crate::qr::banks()),
        "tidy_preview" => crate::tidy::run_preview(args(name, value)?, ctx).and_then(reply),
        "tidy_apply" => crate::tidy::run_apply(args(name, value)?, ctx).and_then(reply),
        "tidy_undo" => crate::tidy::run_undo(value, ctx).and_then(reply),
        "xl_stack" => combine::stack(args(name, value)?, ctx).and_then(reply),
        "xl_combine_sheets" => combine::combine_sheets(args(name, value)?, ctx).and_then(reply),
        "xl_split_sheets" => combine::split_sheets(args(name, value)?, ctx).and_then(reply),
        "xl_unhide" => combine::unhide(args(name, value)?, ctx).and_then(reply),
        // Nén ảnh trong Word/Excel/PowerPoint.
        "media_compress" => crate::media_compress::run(args(name, value)?, ctx).and_then(reply),
        // So sánh, đếm từ, đổi tên hàng loạt
        "compare_run" => crate::compare::run(args(name, value)?, ctx).and_then(reply),
        "compare_export" => crate::compare::export(args(name, value)?, ctx).and_then(reply),
        "count_run" => crate::compare::count(args(name, value)?, ctx).and_then(reply),
        "rename_preview" => crate::rename::run_preview(args(name, value)?, ctx).and_then(reply),
        "rename_apply" => crate::rename::run_apply(args(name, value)?, ctx).and_then(reply),
        "rename_undo" => crate::rename::run_undo(value, ctx).and_then(reply),
        // Thành phần bổ sung: dò và cài bằng một nút
        "deps_status" => reply(crate::deps::status()),
        "deps_install" => crate::deps::install(args(name, value)?, ctx).and_then(reply),
        _ => Err(OfficeError::Invalid(format!("Không có công cụ {name}."))),
    }
}
