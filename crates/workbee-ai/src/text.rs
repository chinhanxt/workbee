//! Việc trên chữ: tóm tắt, hỏi đáp, viết lại, sửa lỗi, dịch, trả lời công văn, giải thích.
//! Nguồn là chữ dán vào và/hoặc tệp (Word, Excel, PDF, TXT; ảnh/PDF scan thì đọc bằng mắt AI trước).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use workbee_office::error::{OfficeError, Result};
use workbee_office::tools::ToolContext;

use crate::engine::{self, Ask, Lease};
use crate::media;

/// Lời dặn chung cho mọi việc văn bản.
pub const SYSTEM: &str = "Bạn là trợ lý văn phòng cho cán bộ, nhân viên Việt Nam. Viết tiếng Việt chuẩn, có dấu đầy đủ, rõ ràng, \
văn phong hành chính khi phù hợp. Chỉ dựa trên tài liệu được cung cấp; không bịa số liệu, tên người, ngày tháng, số hiệu văn bản. \
Không mở đầu bằng câu kiểu \"Dưới đây là\", đi thẳng vào nội dung.";

/// Lời dặn khi chép trang ảnh thành chữ.
pub const TRANSCRIBE: &str = "Chép lại toàn bộ chữ trên trang này thành Markdown. Giữ đúng thứ tự, đề mục, đoạn văn, danh sách; \
bảng viết thành bảng Markdown đủ hàng, đủ cột; giữ nguyên số, ngày tháng, số hiệu. Không thêm lời giải thích, không bỏ sót dòng nào, \
không sửa chính tả của văn bản gốc.";

/// Văn bản dài hơn thế này thì tóm tắt từng phần rồi gộp (ngữ cảnh máy chủ 32 nghìn token).
const MAX_CHARS: usize = 45_000;
const PART_CHARS: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextTask {
    Summarize,
    Ask,
    Rewrite,
    Proofread,
    Translate,
    Reply,
    Explain,
    Draft,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextArgs {
    pub task: TextTask,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub files: Vec<PathBuf>,
    /// Câu hỏi (hỏi đáp), ý chính (soạn, trả lời công văn).
    #[serde(default)]
    pub question: String,
    /// Viết lại: formal | concise | simple | friendly.
    #[serde(default)]
    pub style: String,
    /// Dịch: en | vi | zh | ja | ko | fr.
    #[serde(default)]
    pub language: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextReply {
    pub text: String,
    /// Đã đọc ảnh/PDF scan bằng mắt AI (để giao diện ghi chú).
    pub read_pages: usize,
}

fn language_name(code: &str) -> &'static str {
    match code {
        "vi" => "tiếng Việt",
        "zh" => "tiếng Trung (giản thể)",
        "ja" => "tiếng Nhật",
        "ko" => "tiếng Hàn",
        "fr" => "tiếng Pháp",
        _ => "tiếng Anh",
    }
}

fn style_hint(style: &str) -> &'static str {
    match style {
        "concise" => "ngắn gọn hơn, bỏ ý lặp, giữ đủ thông tin chính",
        "simple" => "dễ hiểu cho người không chuyên, câu ngắn, tránh thuật ngữ",
        "friendly" => "thân thiện, lịch sự, phù hợp gửi tin nhắn hoặc email",
        _ => "trang trọng, chuẩn văn phong hành chính Nghị định 30/2020/NĐ-CP",
    }
}

/// Lời yêu cầu cho việc `task` trên `source`.
pub fn prompt(args: &TextArgs, source: &str) -> String {
    let q = args.question.trim();
    let body = format!("<tai_lieu>\n{source}\n</tai_lieu>");
    match args.task {
        TextTask::Summarize => format!(
            "{body}\n\nTóm tắt tài liệu trên bằng Markdown với các mục:\n## Ý chính\n(3–6 gạch đầu dòng)\n## Việc cần làm\n(ai làm gì, hạn chót)\n## Mốc thời gian và số liệu\nBỏ mục nào tài liệu không có thông tin.{}",
            if q.is_empty() { String::new() } else { format!("\nLưu ý thêm của người dùng: {q}") }
        ),
        TextTask::Ask => format!(
            "{body}\n\nTrả lời câu hỏi chỉ dựa trên tài liệu trên. Sau câu trả lời, xuống dòng ghi \"Trích:\" kèm câu gốc liên quan trong ngoặc kép. \
Nếu tài liệu không có thông tin, trả lời \"Tài liệu không nêu thông tin này.\"\n\nCâu hỏi: {q}"
        ),
        TextTask::Rewrite => format!(
            "{body}\n\nViết lại tài liệu trên cho {}. Giữ nguyên ý, số liệu, tên riêng. Chỉ trả về văn bản đã viết lại.",
            style_hint(&args.style)
        ),
        TextTask::Proofread => format!(
            "{body}\n\nSửa lỗi chính tả, dấu thanh, dấu câu, ngữ pháp và dùng từ trong tài liệu trên. Giữ nguyên ý, cách xuống dòng và trình bày. \
Chỉ trả về văn bản đã sửa, không giải thích."
        ),
        TextTask::Translate => format!(
            "{body}\n\nDịch tài liệu trên sang {}. Giữ nguyên cách xuống dòng, tên riêng, số hiệu văn bản, số liệu. Chỉ trả về bản dịch.",
            language_name(&args.language)
        ),
        TextTask::Reply => format!(
            "{body}\n\nTài liệu trên là công văn đến. Soạn dự thảo công văn trả lời đúng thể thức Nghị định 30/2020/NĐ-CP: dòng trích yếu \"V/v ...\", \
viện dẫn số, ký hiệu, ngày của công văn đến, rồi nội dung trả lời theo ý sau: {}. Chỉ viết phần trích yếu và nội dung, không viết quốc hiệu, nơi nhận, chữ ký.",
            if q.is_empty() { "đồng ý thực hiện và báo cáo đúng hạn" } else { q }
        ),
        TextTask::Explain => format!(
            "{body}\n\nGiải thích tài liệu trên bằng lời dễ hiểu: văn bản này yêu cầu gì, ai phải làm, hạn khi nào, cần chú ý điều gì.{}",
            if q.is_empty() { String::new() } else { format!(" Trả lời thêm: {q}") }
        ),
        TextTask::Draft => format!(
            "Soạn văn bản hành chính đúng văn phong Nghị định 30/2020/NĐ-CP từ các ý sau:\n{q}\n{}\nChỉ viết phần nội dung (các đoạn văn), không viết quốc hiệu, tên cơ quan, nơi nhận, chữ ký. Chỗ thiếu thông tin để dấu \"...\".",
            if source.trim().is_empty() { String::new() } else { format!("\nTài liệu tham khảo:\n{body}\n") }
        ),
    }
}

/// Chữ của mọi nguồn; ảnh/PDF scan được chép bằng mắt AI (trả số trang đã chép).
pub fn gather(args_text: &str, files: &[PathBuf], lease: &Lease, ctx: &mut ToolContext<'_>) -> Result<(String, usize)> {
    let mut parts: Vec<String> = Vec::new();
    if !args_text.trim().is_empty() {
        parts.push(args_text.trim().to_string());
    }
    let mut read_pages = 0;
    for file in files {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match media::document_text(file)? {
            Some(text) => parts.push(format!("[Tệp: {name}]\n{text}")),
            None => {
                let pages = media::page_count(file)?;
                let mut text = String::new();
                for index in 0..pages {
                    if (ctx.cancelled)() {
                        return Err(OfficeError::Invalid("Đã dừng.".into()));
                    }
                    ctx.log_line(&format!("Đang đọc {name}, trang {}/{pages}…", index + 1));
                    let image = media::page_image(file, index)?;
                    let ask = Ask { system: None, prompt: TRANSCRIBE, images: std::slice::from_ref(&image), max_tokens: 4096, json: false };
                    let page = engine::ask(lease, &ask, ctx.cancelled, &mut |_| {})?;
                    text.push_str(page.trim());
                    text.push_str("\n\n");
                    read_pages += 1;
                }
                parts.push(format!("[Tệp: {name}]\n{}", text.trim()));
            }
        }
    }
    Ok((parts.join("\n\n"), read_pages))
}

/// Chia văn bản dài thành phần theo đoạn, mỗi phần không quá `limit` ký tự.
pub fn split_parts(text: &str, limit: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for paragraph in text.split('\n') {
        if current.chars().count() + paragraph.chars().count() > limit && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
        current.push_str(paragraph);
        current.push('\n');
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}

pub fn run(args: TextArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<TextReply> {
    if args.text.trim().is_empty() && args.files.is_empty() && args.task != TextTask::Draft {
        return Err(OfficeError::Invalid("Dán chữ hoặc chọn tệp trước.".into()));
    }
    if matches!(args.task, TextTask::Ask | TextTask::Draft) && args.question.trim().is_empty() {
        return Err(OfficeError::Invalid(if args.task == TextTask::Ask {
            "Gõ câu hỏi trước.".into()
        } else {
            "Gõ các ý chính cần soạn trước.".into()
        }));
    }
    let pack = engine::require_assistant()?;
    ctx.log_line("Đang chuẩn bị trợ lý AI…");
    let lease = engine::acquire(pack, ctx.cancelled)?;
    let (source, read_pages) = gather(&args.text, &args.files, &lease, ctx)?;
    // Văn bản quá dài: tóm tắt/giải thích từng phần rồi gộp; việc khác giữ nguyên (người dùng chia nhỏ).
    let source = if source.chars().count() > MAX_CHARS {
        if !matches!(args.task, TextTask::Summarize | TextTask::Explain | TextTask::Ask | TextTask::Reply) {
            return Err(OfficeError::Invalid(
                "Văn bản quá dài cho một lần (trên khoảng 30 trang). Chia thành nhiều phần rồi làm từng phần.".into(),
            ));
        }
        let parts = split_parts(&source, PART_CHARS);
        let mut notes = String::new();
        for (i, part) in parts.iter().enumerate() {
            ctx.log_line(&format!("Văn bản dài, đang đọc phần {}/{}…", i + 1, parts.len()));
            let ask = Ask {
                system: Some(SYSTEM),
                prompt: &format!("<tai_lieu>\n{part}\n</tai_lieu>\n\nGhi lại đầy đủ các ý, số liệu, mốc thời gian, việc phải làm của phần tài liệu trên dưới dạng gạch đầu dòng ngắn."),
                images: &[],
                max_tokens: 1500,
                json: false,
            };
            notes.push_str(&engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?);
            notes.push('\n');
        }
        notes
    } else {
        source
    };
    ctx.log_line("Đang viết…");
    let prompt = prompt(&args, &source);
    let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 4096, json: false };
    let text = engine::ask(&lease, &ask, ctx.cancelled, token)?;
    Ok(TextReply { text: text.trim().to_string(), read_pages })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(task: TextTask) -> TextArgs {
        TextArgs { task, text: String::new(), files: vec![], question: "hạn nộp?".into(), style: String::new(), language: "en".into() }
    }

    #[test]
    fn prompts_carry_source_and_question() {
        let p = prompt(&args(TextTask::Ask), "Nộp trước 20/12.");
        assert!(p.contains("Nộp trước 20/12.") && p.contains("hạn nộp?") && p.contains("Trích:"));
        assert!(prompt(&args(TextTask::Translate), "x").contains("tiếng Anh"));
    }

    #[test]
    fn long_text_is_split_on_paragraphs() {
        let text = (0..10).map(|i| format!("Đoạn {i} {}", "x".repeat(30))).collect::<Vec<_>>().join("\n");
        let parts = split_parts(&text, 100);
        assert!(parts.len() > 1);
        assert!(parts.iter().all(|p| p.chars().count() <= 100 + 40));
        assert_eq!(parts.concat().replace('\n', ""), text.replace('\n', ""));
    }
}
