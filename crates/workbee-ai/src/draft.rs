//! Soạn văn bản hành chính từ ý chính thành tệp Word đúng thể thức NĐ30: AI viết trích yếu, nơi nhận và các
//! đoạn nội dung; khung (quốc hiệu, tên cơ quan, số ký hiệu, nơi nhận, chữ ký, lề, font) do Mẫu văn bản dựng.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use workbee_office::admin::templates::{self, CreateArgs, TemplateValues};
use workbee_office::error::{OfficeError, Result};
use workbee_office::tools::ToolContext;

use crate::engine::{self, Ask};
use crate::text::SYSTEM;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftArgs {
    /// Mã mẫu: cong-van, to-trinh, bao-cao, ke-hoach, thong-bao, quyet-dinh, bien-ban...
    pub kind: String,
    /// Ý chính người dùng gõ.
    pub points: String,
    /// Thông tin khung người dùng đã điền (cơ quan, người ký...); trống thì để "..." cho điền sau.
    #[serde(default)]
    pub values: TemplateValues,
    pub out_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftReply {
    pub output: PathBuf,
    pub paragraphs: usize,
}

fn guidance(kind: &str) -> &'static str {
    match kind {
        "quyet-dinh" => "Nội dung là các điều, mỗi phần tử bắt đầu bằng \"Điều 1. \", \"Điều 2. \"...; điều cuối giao trách nhiệm thi hành.",
        "bao-cao" => "Chia mục \"I. KẾT QUẢ THỰC HIỆN\", \"II. TỒN TẠI, HẠN CHẾ\", \"III. PHƯƠNG HƯỚNG, NHIỆM VỤ\"; mỗi tiêu đề mục là một phần tử riêng.",
        "ke-hoach" => "Chia mục \"I. MỤC ĐÍCH, YÊU CẦU\", \"II. NỘI DUNG\", \"III. TỔ CHỨC THỰC HIỆN\"; mỗi tiêu đề mục là một phần tử riêng.",
        "to-trinh" => "Gồm căn cứ, sự cần thiết, nội dung đề xuất, câu kết \"... kính trình ... xem xét, quyết định./.\".",
        "bien-ban" => "Ghi diễn biến chính, ý kiến, kết luận của cuộc họp theo thứ tự.",
        _ => "Đoạn mở nêu lý do, các đoạn nội dung chính, đoạn kết lịch sự kết thúc bằng \"./.\".",
    }
}

pub fn run(args: DraftArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<DraftReply> {
    if args.points.trim().is_empty() {
        return Err(OfficeError::Invalid("Gõ các ý chính cần soạn trước.".into()));
    }
    let info = templates::list()
        .into_iter()
        .find(|t| t.id == args.kind)
        .ok_or_else(|| OfficeError::Invalid(format!("Không có mẫu văn bản {}.", args.kind)))?;
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    ctx.log_line(&format!("Đang soạn {}…", info.name.to_lowercase()));
    let prompt = format!(
        "Soạn {} theo Nghị định 30/2020/NĐ-CP từ các ý sau:\n{}\n\n{} Không viết quốc hiệu, tên cơ quan, số ký hiệu, nơi nhận, chữ ký (đã có khung). \
TUYỆT ĐỐI không tự viện dẫn căn cứ pháp lý (luật, nghị định, thông tư, quyết định, số hiệu văn bản) nếu ý chính không nêu; \
cần căn cứ thì viết \"Căn cứ ...\" để người dùng tự điền. Chỗ thiếu thông tin để \"...\". Trả JSON {{\"trichYeu\": \"trích yếu ngắn, không có chữ V/v\", \"kinhGui\": \"nơi nhận chính hoặc rỗng\", \"noiDung\": [\"đoạn 1\", \"đoạn 2\", ...]}}.",
        info.name.to_lowercase(),
        args.points.trim(),
        guidance(&args.kind)
    );
    let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 4000, json: true };
    let reply = engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?;
    let data: Json = serde_json::from_str(&reply).map_err(|_| OfficeError::Invalid("Trợ lý trả kết quả sai định dạng, bấm Soạn lại.".into()))?;
    let paragraphs: Vec<String> = data["noiDung"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if paragraphs.is_empty() {
        return Err(OfficeError::Invalid("Trợ lý chưa viết được nội dung, bấm Soạn lại.".into()));
    }
    let mut values = args.values.clone();
    if values.trich_yeu.trim().is_empty() {
        values.trich_yeu = data["trichYeu"].as_str().unwrap_or_default().trim().trim_start_matches("V/v").trim().to_string();
    }
    if values.kinh_gui.trim().is_empty() {
        values.kinh_gui = data["kinhGui"].as_str().unwrap_or_default().trim().to_string();
    }
    for p in &paragraphs {
        token(&format!("{p}\n\n"));
    }
    values.noi_dung = paragraphs.clone();
    let created = templates::create(CreateArgs { id: args.kind.clone(), values, out_path: args.out_path })?;
    Ok(DraftReply { output: created.output, paragraphs: paragraphs.len() })
}
