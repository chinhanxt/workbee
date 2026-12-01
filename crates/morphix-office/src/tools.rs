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
}

/// Đọc tham số JSON thành kiểu của công cụ, lỗi thì báo rõ tên công cụ.
pub fn args<T: DeserializeOwned>(name: &str, value: serde_json::Value) -> Result<T> {
    serde_json::from_value(value)
        .map_err(|error| OfficeError::Invalid(format!("Tham số của công cụ {name} không hợp lệ: {error}")))
}

/// Ghi kết quả của công cụ ra JSON.
pub fn reply<T: Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|error| OfficeError::Invalid(format!("Không ghi được kết quả: {error}")))
}

/// Chạy công cụ `name`. Thêm công cụ mới: thêm một nhánh `"tên" => module::run(args(name, value)?, ctx).and_then(reply)`.
pub fn run_tool(name: &str, value: serde_json::Value, ctx: &mut ToolContext<'_>) -> Result<serde_json::Value> {
    use crate::admin::{mail_merge, nd30_check, templates};
    match name {
        "merge_inspect" => mail_merge::inspect(args(name, value)?).and_then(reply),
        "merge_fields" => mail_merge::fields(args(name, value)?).and_then(reply),
        "merge_run" => mail_merge::run(args(name, value)?, ctx).and_then(reply),
        "nd30_check" => nd30_check::check(args(name, value)?).and_then(reply),
        "nd30_fix" => nd30_check::fix(args(name, value)?, ctx).and_then(reply),
        "template_list" => reply(templates::list()),
        "template_create" => templates::create(args(name, value)?).and_then(reply),
        _ => Err(OfficeError::Invalid(format!("Không có công cụ {name}."))),
    }
}
