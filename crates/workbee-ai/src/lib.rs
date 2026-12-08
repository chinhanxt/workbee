//! Trợ lý AI chạy trên máy của Workbee (xem docs/AI.md). Mọi việc gọi qua `run_tool(tên, tham số, …)`
//! giống công cụ văn phòng; chữ model viết ra đổ dần qua `token` để giao diện hiện ngay.

pub mod catalog;
pub mod command;
pub mod cv;
pub mod docscan;
pub mod draft;
pub mod engine;
pub mod http;
pub mod idphoto;
pub mod images;
pub mod media;
pub mod more_ai;
pub mod office_ai;
pub mod scan;
pub mod slides;
pub mod speech;
pub mod store;
pub mod text;
pub mod vi_number;
pub mod word;

use workbee_office::error::{OfficeError, Result};
use workbee_office::tools::{args, reply, ToolContext};

#[derive(serde::Deserialize)]
struct PackArgs {
    pack: catalog::PackId,
}

/// Lưu chữ trợ lý viết (Markdown) thành Word/Markdown/TXT theo đuôi của `path`.
#[derive(serde::Deserialize)]
struct SaveArgs {
    markdown: String,
    path: std::path::PathBuf,
}

fn save(a: SaveArgs) -> Result<std::path::PathBuf> {
    let ext = a.path.extension().and_then(|e| e.to_str()).unwrap_or("docx").to_ascii_lowercase();
    let bytes = match ext.as_str() {
        "md" => a.markdown.into_bytes(),
        "txt" => workbee_core::ops::markdown::markdown_to_plain(&a.markdown).into_bytes(),
        _ => scan::markdown_to_docx(&a.markdown)?,
    };
    workbee_office::output::atomic_write(&a.path, &bytes)?;
    Ok(a.path)
}

/// Chạy việc AI `name`. `token` nhận từng mẩu chữ model viết ra (luồng).
pub fn run_tool(name: &str, value: serde_json::Value, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<serde_json::Value> {
    match name {
        "ai_status" => reply(store::status()),
        "ai_install" => store::install(args::<PackArgs>(name, value)?.pack, ctx).and_then(reply),
        "ai_remove" => store::remove(args::<PackArgs>(name, value)?.pack).and_then(reply),
        "ai_text" => text::run(args(name, value)?, ctx, token).and_then(reply),
        "ai_read" => scan::read(args(name, value)?, ctx, token).and_then(reply),
        "ai_extract" => scan::extract(args(name, value)?, ctx, token).and_then(reply),
        "ai_save" => save(args(name, value)?).and_then(reply),
        "ai_draft" => draft::run(args(name, value)?, ctx, token).and_then(reply),
        "ai_tasks" => office_ai::tasks(args(name, value)?, ctx, token).and_then(reply),
        "ai_slides" => slides::run(args(name, value)?, ctx, token).and_then(reply),
        "ai_diff" => more_ai::explain_diff(args(name, value)?, ctx, token).and_then(reply),
        "ai_library" => more_ai::library(args(name, value)?, ctx, token).and_then(reply),
        "ai_classify" => more_ai::classify(args(name, value)?, ctx, token).and_then(reply),
        "ai_word" => word::run(args(name, value)?, ctx, token).and_then(reply),
        "ai_describe" => images::describe(args(name, value)?, ctx, token).and_then(reply),
        "ai_name_images" => images::suggest_names(args(name, value)?, ctx, token).and_then(reply),
        "ai_rename_apply" => images::apply_names(args(name, value)?).and_then(reply),
        "ai_find_images" => images::find(args(name, value)?, ctx, token).and_then(reply),
        "ai_cv_criteria" => cv::criteria(args(name, value)?, ctx).and_then(reply),
        "ai_cv_screen" => cv::screen(args(name, value)?, ctx).and_then(reply),
        "ai_command_plan" => command::plan(args(name, value)?, ctx).and_then(reply),
        "ai_command_run" => command::run(args(name, value)?, ctx).and_then(reply),
        "id_photo" => idphoto::make(args(name, value)?, ctx).and_then(reply),
        "scan_clean" => docscan::clean(args(name, value)?, ctx).and_then(reply),
        "ai_transcribe" => speech::transcribe(args(name, value)?, ctx, token).and_then(reply),
        _ => Err(OfficeError::Invalid(format!("Không có việc AI {name}."))),
    }
}

/// Tắt máy chủ AI (gọi khi app thoát).
pub fn shutdown() {
    engine::stop();
}
