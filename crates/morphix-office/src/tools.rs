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
    use crate::excel_tools::{columns, combine, inspect};
    match name {
        // Excel nâng cao: theo cột, gộp/tách, hiện sheet ẩn.
        "xl_inspect" => inspect::inspect(args(name, value)?).and_then(reply),
        "xl_column" => columns::run(args(name, value)?).and_then(reply),
        "xl_stack" => combine::stack(args(name, value)?, ctx).and_then(reply),
        "xl_combine_sheets" => combine::combine_sheets(args(name, value)?, ctx).and_then(reply),
        "xl_split_sheets" => combine::split_sheets(args(name, value)?, ctx).and_then(reply),
        "xl_unhide" => combine::unhide(args(name, value)?, ctx).and_then(reply),
        // Nén ảnh trong Word/Excel/PowerPoint.
        "media_compress" => crate::media_compress::run(args(name, value)?, ctx).and_then(reply),
        _ => Err(OfficeError::Invalid(format!("Không có công cụ {name}."))),
    }
}
