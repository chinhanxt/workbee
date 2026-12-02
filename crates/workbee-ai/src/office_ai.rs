//! Rút việc cần làm từ nhiều văn bản thành bảng theo dõi Excel (việc, người làm, hạn, trích dẫn), xếp theo hạn.
//! (Viết công thức Excel đã đo và bỏ: model trên máy chỉ đúng 1–5/8 câu, xem docs/AI.md.)

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use workbee_office::error::{OfficeError, Result};
use workbee_office::excel_tools::model::Value;
use workbee_office::excel_tools::writer::{build_workbook, NewSheet};
use workbee_office::output::atomic_write;
use workbee_office::pdf::doc::unique_path;
use workbee_office::tools::ToolContext;

use crate::engine::{self, Ask};
use crate::text::{gather, split_parts, SYSTEM};

// ------------------------------------------------------------------ việc cần làm

#[derive(Debug, Clone, Deserialize)]
pub struct TasksArgs {
    pub files: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub viec: String,
    pub nguoi_lam: String,
    /// dd/mm/yyyy hoặc rỗng.
    pub han: String,
    pub van_ban: String,
    pub trich: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TasksReply {
    pub output: PathBuf,
    pub tasks: Vec<Task>,
}

/// Khoá sắp xếp theo hạn (yyyymmdd); việc không có hạn xếp cuối.
pub fn deadline_key(han: &str) -> u32 {
    let parts: Vec<u32> = han.split('/').filter_map(|p| p.trim().parse().ok()).collect();
    match parts.as_slice() {
        [d, m, y] if *y > 1900 && (1..=12).contains(m) && (1..=31).contains(d) => y * 10_000 + m * 100 + d,
        _ => u32::MAX,
    }
}

pub fn tasks(args: TasksArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<TasksReply> {
    if args.files.is_empty() {
        return Err(OfficeError::Invalid("Chọn một hoặc nhiều văn bản trước.".into()));
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    let mut all: Vec<Task> = Vec::new();
    for (i, file) in args.files.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(OfficeError::Invalid("Đã dừng.".into()));
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        ctx.log_line(&format!("Đang đọc {name} ({}/{})…", i + 1, args.files.len()));
        let (text, _) = gather("", std::slice::from_ref(file), &lease, ctx)?;
        for part in split_parts(&text, 20_000) {
            let prompt = format!(
                "<tai_lieu>\n{part}\n</tai_lieu>\n\nLiệt kê MỌI việc tài liệu trên yêu cầu phải làm. Trả JSON {{\"viec\": [{{\"viec\": \"việc cần làm, ngắn gọn\", \
\"nguoi_lam\": \"đơn vị/người thực hiện, rỗng nếu không nêu\", \"han\": \"dd/mm/yyyy hoặc rỗng nếu không nêu\", \"trich\": \"câu gốc nêu việc này\"}}]}}. \
Mỗi việc là một hành động cụ thể có kết quả kiểm được (\"nộp dự toán 2027\", không phải \"nghiêm túc thực hiện\", \"triển khai\"). \
Gộp các ý cùng một việc làm một dòng. Chỉ lấy việc có trong tài liệu, không bịa hạn chót. Không có việc nào thì mảng rỗng."
            );
            let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 3000, json: true };
            let reply = engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?;
            let items = serde_json::from_str::<Json>(&reply).ok().and_then(|v| v["viec"].as_array().cloned()).unwrap_or_default();
            for item in items {
                let get = |k: &str| item[k].as_str().unwrap_or_default().trim().to_string();
                let task = Task { viec: get("viec"), nguoi_lam: get("nguoi_lam"), han: get("han"), van_ban: name.clone(), trich: get("trich") };
                let key = task.viec.to_lowercase();
                let core = key.trim_end_matches('.').trim();
                let vague = ["nghiêm túc thực hiện", "triển khai", "thực hiện", "báo cáo", "phối hợp", "triển khai thực hiện"].contains(&core);
                let dup = all.iter().any(|t| t.van_ban == task.van_ban && t.viec.to_lowercase() == key);
                if !task.viec.is_empty() && !vague && !dup {
                    let han = if task.han.is_empty() { String::new() } else { format!(" — hạn {}", task.han) };
                    let who = if task.nguoi_lam.is_empty() { String::new() } else { format!(" ({})", task.nguoi_lam) };
                    token(&format!("- **{}**{han}{who}\n", task.viec));
                    all.push(task);
                }
            }
        }
        (ctx.progress)(i + 1, args.files.len());
    }
    if all.is_empty() {
        return Err(OfficeError::Invalid("Không thấy việc nào cần làm trong các văn bản đã chọn.".into()));
    }
    all.sort_by_key(|t| deadline_key(&t.han));
    let mut rows: Vec<Vec<Value>> = vec![["STT", "Việc cần làm", "Đơn vị / người thực hiện", "Hạn", "Văn bản", "Trích dẫn", "Tình trạng"]
        .iter()
        .map(|h| Value::Text((*h).into()))
        .collect()];
    for (i, t) in all.iter().enumerate() {
        rows.push(vec![
            Value::Number((i + 1) as f64),
            Value::Text(t.viec.clone()),
            Value::Text(t.nguoi_lam.clone()),
            Value::Text(t.han.clone()),
            Value::Text(t.van_ban.clone()),
            Value::Text(t.trich.clone()),
            Value::Text("Chưa làm".into()),
        ]);
    }
    let sheet = NewSheet {
        name: "Việc cần làm".into(),
        rows,
        widths: vec![(1, 6.0), (2, 48.0), (3, 26.0), (4, 12.0), (5, 24.0), (6, 60.0), (7, 12.0)],
        merges: Vec::new(),
        bold_rows: vec![1],
        freeze_header: true,
    };
    let dir = args.files[0].parent().unwrap_or_else(|| Path::new("."));
    let out = unique_path(dir, "theo-doi-cong-viec", "xlsx");
    atomic_write(&out, &build_workbook(&[sheet])?)?;
    Ok(TasksReply { output: out, tasks: all })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadlines_sort_with_unknown_last() {
        assert!(deadline_key("10/12/2026") < deadline_key("20/12/2026"));
        assert!(deadline_key("01/01/2027") > deadline_key("31/12/2026"));
        assert_eq!(deadline_key(""), u32::MAX);
        assert_eq!(deadline_key("cuối tháng"), u32::MAX);
    }
}
