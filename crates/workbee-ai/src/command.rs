//! Trợ lý ra lệnh bằng lời: "chuyển các file Word này sang PDF rồi gộp lại, đánh số trang".
//! AI chỉ chọn hành động trong danh sách trắng + tuỳ chọn; đường dẫn tệp do app cấp, không để AI bịa.
//! Hai bước: lập kế hoạch (AI) → người dùng xem từng bước → chạy (không AI, gọi thẳng công cụ sẵn có).
//! Đầu ra bước trước là đầu vào bước sau; tệp trung gian xoá khi xong.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use workbee_office::error::{OfficeError, Result};
use workbee_office::pdf::convert::{EXCEL_EXT, SLIDE_EXT, WORD_EXT};
use workbee_office::task::FileReport;
use workbee_office::tools::ToolContext;

use crate::engine::{self, Ask};
use crate::media::IMAGE_EXT;
use crate::text::SYSTEM;

/// Loại tệp chảy giữa các bước.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Office,
    Pdf,
    Image,
    Excel,
    /// Kết quả cuối (Word/TXT từ nhận dạng chữ): không nối tiếp được.
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    ToPdf,
    ImagesToPdf,
    ScanToPdf,
    MergePdf,
    SplitPdf,
    NumberPages,
    CompressPdf,
    Watermark,
    RotatePages,
    DeletePages,
    ExtractPages,
    Ocr,
    CompressImages,
    StackExcel,
}

impl Action {
    pub const ALL: [Action; 14] = [
        Action::ToPdf,
        Action::ImagesToPdf,
        Action::ScanToPdf,
        Action::MergePdf,
        Action::SplitPdf,
        Action::NumberPages,
        Action::CompressPdf,
        Action::Watermark,
        Action::RotatePages,
        Action::DeletePages,
        Action::ExtractPages,
        Action::Ocr,
        Action::CompressImages,
        Action::StackExcel,
    ];

    fn id(self) -> &'static str {
        match self {
            Action::ToPdf => "to_pdf",
            Action::ImagesToPdf => "images_to_pdf",
            Action::ScanToPdf => "scan_to_pdf",
            Action::MergePdf => "merge_pdf",
            Action::SplitPdf => "split_pdf",
            Action::NumberPages => "number_pages",
            Action::CompressPdf => "compress_pdf",
            Action::Watermark => "watermark",
            Action::RotatePages => "rotate_pages",
            Action::DeletePages => "delete_pages",
            Action::ExtractPages => "extract_pages",
            Action::Ocr => "ocr",
            Action::CompressImages => "compress_images",
            Action::StackExcel => "stack_excel",
        }
    }

    /// Mô tả cho AI: việc làm + tuỳ chọn hợp lệ.
    fn guide(self) -> &'static str {
        match self {
            Action::ToPdf => "Word/Excel/PowerPoint → PDF (mỗi tệp một PDF). Không tuỳ chọn.",
            Action::ImagesToPdf => "Gộp nhiều ảnh (ảnh chụp màn hình, ảnh thường) thành MỘT PDF. Không tuỳ chọn.",
            Action::ScanToPdf => "Ảnh CHỤP giấy tờ bằng điện thoại → cắt tờ giấy, nắn thẳng, khử bóng, gộp thành MỘT PDF như bản scan. tuỳ chọn: tone = color|gray|bw.",
            Action::MergePdf => "Gộp nhiều PDF thành MỘT PDF. Không tuỳ chọn.",
            Action::SplitPdf => "Tách PDF. tuỳ chọn: ranges = \"1-3,4-6\" (mỗi phần một tệp; bỏ trống = mỗi trang một tệp).",
            Action::NumberPages => "Đánh số trang PDF. tuỳ chọn: position = bottom_center|bottom_right|bottom_left|top_center|top_right|top_left; \
format: \"trang_x_y\" in chữ \"Trang 1/10\", \"trang_x\" in \"Trang 1\", \"x_y\" in đúng \"1/10\" (không có chữ Trang), \"x\" in \"1\"; \
skip_first = số trang đầu không đánh số (bỏ bìa = 1).",
            Action::CompressPdf => "Nén PDF cho nhẹ. tuỳ chọn: level = light|medium|strong. Chỉ đặt strong khi người dùng nói nén mạnh/thật nhẹ/gửi email, Zalo; không nói thì bỏ trống.",
            Action::Watermark => "Đóng chữ chìm lên mọi trang PDF. tuỳ chọn: text = chữ chìm (bắt buộc, vd \"BẢN NHÁP\", \"MẬT\").",
            Action::RotatePages => "Xoay trang PDF. tuỳ chọn: pages = \"1-3,5\" (trống = mọi trang); angle = 90|180|270 (theo chiều kim đồng hồ).",
            Action::DeletePages => "Xoá trang khỏi PDF. tuỳ chọn: pages = \"2,5-7\" (bắt buộc).",
            Action::ExtractPages => "Lấy riêng vài trang PDF ra tệp mới. tuỳ chọn: pages = \"1-3\" (bắt buộc).",
            Action::Ocr => "Nhận dạng chữ trong ảnh/PDF scan. tuỳ chọn: output = docx (Word)|pdf (PDF tìm được chữ)|txt.",
            Action::CompressImages => "Nén, thu nhỏ ảnh. tuỳ chọn: max_pixels = cạnh dài tối đa (vd 1920, 1280); quality = 1-100.",
            Action::StackExcel => "Gộp dữ liệu nhiều tệp Excel cùng mẫu thành MỘT bảng. Không tuỳ chọn.",
        }
    }

    pub fn input(self) -> Kind {
        match self {
            Action::ToPdf => Kind::Office,
            Action::ImagesToPdf | Action::ScanToPdf | Action::CompressImages => Kind::Image,
            Action::StackExcel => Kind::Excel,
            // OCR nhận cả ảnh và PDF scan; xếp vào PDF khi nối tiếp, ảnh lấy theo đuôi lúc lọc tệp.
            Action::Ocr => Kind::Pdf,
            _ => Kind::Pdf,
        }
    }

    pub fn output(self, options: &Options) -> Kind {
        match self {
            Action::CompressImages => Kind::Image,
            Action::StackExcel => Kind::Excel,
            Action::Ocr if options.output.as_deref() == Some("pdf") => Kind::Pdf,
            Action::Ocr => Kind::Done,
            _ => Kind::Pdf,
        }
    }

    /// Đuôi tệp nhận ở bước đầu.
    fn accepts(self, path: &Path) -> bool {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        let ext = ext.as_str();
        match self {
            Action::ToPdf => WORD_EXT.contains(&ext) || EXCEL_EXT.contains(&ext) || SLIDE_EXT.contains(&ext),
            Action::ImagesToPdf | Action::ScanToPdf | Action::CompressImages => IMAGE_EXT.contains(&ext),
            Action::StackExcel => ["xlsx", "xlsm"].contains(&ext),
            Action::Ocr => ext == "pdf" || IMAGE_EXT.contains(&ext),
            _ => ext == "pdf",
        }
    }

    fn from_id(id: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() == id.trim())
    }
}

/// Tuỳ chọn đã lọc (chỉ giá trị hợp lệ mới giữ).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip_first: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ranges: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_pixels: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<u8>,
}

fn pick(v: &Json, key: &str, allowed: &[&str]) -> Option<String> {
    let s = v[key].as_str()?.trim().to_lowercase();
    allowed.contains(&s.as_str()).then_some(s)
}

/// Chuỗi trang "1-3, 5" chỉ gồm số, phẩy, gạch.
fn page_list(v: &Json, key: &str) -> Option<String> {
    let s = match &v[key] {
        Json::String(s) => s.trim().to_string(),
        Json::Number(n) => n.to_string(),
        _ => return None,
    };
    let ok = !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | '-' | ' ')) && s.chars().any(|c| c.is_ascii_digit());
    ok.then(|| s.replace(' ', ""))
}

fn number<T: TryFrom<u64>>(v: &Json, key: &str) -> Option<T> {
    let n = match &v[key] {
        Json::Number(n) => n.as_u64(),
        Json::String(s) => s.trim().parse().ok(),
        _ => None,
    }?;
    T::try_from(n).ok()
}

impl Options {
    /// Lọc tuỳ chọn AI đưa theo đúng hành động; giá trị lạ bị bỏ (dùng mặc định).
    pub fn sanitize(action: Action, v: &Json) -> Options {
        let mut o = Options::default();
        match action {
            Action::NumberPages => {
                o.position = pick(v, "position", &["bottom_center", "bottom_right", "bottom_left", "top_center", "top_right", "top_left"]);
                o.format = pick(v, "format", &["trang_x_y", "trang_x", "x_y", "x"]);
                o.skip_first = number::<u32>(v, "skip_first").filter(|n| *n <= 20).filter(|n| *n > 0);
            }
            Action::CompressPdf => o.level = pick(v, "level", &["light", "medium", "strong"]),
            Action::Watermark => o.text = v["text"].as_str().map(|s| s.trim().chars().take(60).collect::<String>()).filter(|s| !s.is_empty()),
            Action::RotatePages => {
                o.pages = page_list(v, "pages");
                o.angle = number::<u32>(v, "angle").map(i64::from).filter(|a| [90, 180, 270].contains(a));
            }
            Action::DeletePages | Action::ExtractPages => o.pages = page_list(v, "pages"),
            Action::SplitPdf => o.ranges = page_list(v, "ranges"),
            Action::Ocr => o.output = pick(v, "output", &["docx", "pdf", "txt"]),
            Action::ScanToPdf => o.tone = pick(v, "tone", &["color", "gray", "bw"]),
            Action::CompressImages => {
                o.max_pixels = number::<u32>(v, "max_pixels").filter(|n| (320..=8000).contains(n));
                o.quality = number::<u8>(v, "quality").filter(|n| (20..=100).contains(n));
            }
            Action::ToPdf | Action::ImagesToPdf | Action::MergePdf | Action::StackExcel => {}
        }
        o
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub action: Action,
    #[serde(default)]
    pub options: Options,
    /// Mô tả tiếng Việt (app tự viết, không lấy chữ của AI).
    #[serde(default)]
    pub label: String,
}

fn position_label(p: &str) -> &'static str {
    match p {
        "bottom_right" => "góc dưới phải",
        "bottom_left" => "góc dưới trái",
        "top_center" => "giữa đầu trang",
        "top_right" => "góc trên phải",
        "top_left" => "góc trên trái",
        _ => "giữa chân trang",
    }
}

fn format_label(f: &str) -> &'static str {
    match f {
        "trang_x" => "“Trang 1”",
        "x_y" => "“1/10”",
        "x" => "“1”",
        _ => "“Trang 1/10”",
    }
}

pub fn label(action: Action, o: &Options) -> String {
    match action {
        Action::ToPdf => "Chuyển Word, Excel, PowerPoint sang PDF".into(),
        Action::ImagesToPdf => "Gộp các ảnh thành một tệp PDF".into(),
        Action::ScanToPdf => {
            let tone = match o.tone.as_deref() {
                Some("bw") => "đen trắng",
                Some("gray") => "xám",
                _ => "màu",
            };
            format!("Làm sạch ảnh chụp giấy tờ thành một PDF như bản scan ({tone})")
        }
        Action::MergePdf => "Gộp các PDF thành một tệp".into(),
        Action::SplitPdf => match &o.ranges {
            Some(r) => format!("Tách PDF theo các phần trang {r}"),
            None => "Tách PDF, mỗi trang một tệp".into(),
        },
        Action::NumberPages => {
            let skip = o.skip_first.map(|n| format!(", bỏ {n} trang đầu")).unwrap_or_default();
            format!(
                "Đánh số trang {} ở {}{skip}",
                format_label(o.format.as_deref().unwrap_or_default()),
                position_label(o.position.as_deref().unwrap_or_default())
            )
        }
        Action::CompressPdf => {
            let level = match o.level.as_deref() {
                Some("light") => "nhẹ, giữ nét ảnh",
                Some("strong") => "mạnh, để gửi email/Zalo",
                _ => "vừa",
            };
            format!("Nén PDF (mức {level})")
        }
        Action::Watermark => format!("Đóng chữ chìm “{}” lên mọi trang", o.text.as_deref().unwrap_or("?")),
        Action::RotatePages => format!(
            "Xoay {} {}° theo chiều kim đồng hồ",
            o.pages.as_deref().map_or("mọi trang".to_string(), |p| format!("trang {p}")),
            o.angle.unwrap_or(90)
        ),
        Action::DeletePages => format!("Xoá trang {}", o.pages.as_deref().unwrap_or("?")),
        Action::ExtractPages => format!("Lấy riêng trang {} ra tệp mới", o.pages.as_deref().unwrap_or("?")),
        Action::Ocr => match o.output.as_deref() {
            Some("pdf") => "Nhận dạng chữ → PDF tìm và chép được chữ".into(),
            Some("txt") => "Nhận dạng chữ → tệp chữ (.txt)".into(),
            _ => "Nhận dạng chữ → Word".into(),
        },
        Action::CompressImages => format!("Nén ảnh (cạnh dài tối đa {} điểm ảnh)", o.max_pixels.unwrap_or(1920)),
        Action::StackExcel => "Gộp dữ liệu các tệp Excel thành một bảng".into(),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanArgs {
    pub text: String,
    /// Tệp hoặc thư mục người dùng chọn.
    #[serde(default)]
    pub files: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Tệp sẽ đưa vào bước đầu (đã mở thư mục, lọc đúng loại).
    pub files: Vec<PathBuf>,
    /// Lời AI (giải thích ngắn hoặc vì sao không làm được).
    pub reply: String,
    /// Vấn đề app tự phát hiện (bước nối không hợp, thiếu tuỳ chọn bắt buộc…). Có thì không cho chạy.
    pub problems: Vec<String>,
}

/// Mở thư mục (tối đa 2 tầng), bỏ tệp ẩn; giữ thứ tự người dùng chọn, trong thư mục xếp theo tên.
pub fn expand(paths: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                if depth > 0 {
                    walk(&p, depth - 1, out);
                }
            } else {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            walk(p, 1, &mut out);
        } else {
            out.push(p.clone());
        }
    }
    out
}

/// Kiểm chuỗi bước: loại tệp nối tiếp, tuỳ chọn bắt buộc, tệp đầu vào đủ.
pub fn check(steps: &[Step], files: &[PathBuf]) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(first) = steps.first() else {
        return problems;
    };
    if files.iter().all(|f| !first.action.accepts(f)) {
        problems.push(format!("Chưa có tệp hợp với bước đầu ({}). Chọn đúng loại tệp rồi thử lại.", first.label.to_lowercase()));
    }
    for pair in steps.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let out = a.action.output(&a.options);
        let ok = out == b.action.input() || (b.action == Action::Ocr && out == Kind::Image);
        if !ok {
            problems.push(format!("Không nối được: “{}” rồi “{}”.", a.label, b.label.to_lowercase()));
        }
    }
    for s in steps {
        let missing = match s.action {
            Action::Watermark => s.options.text.is_none(),
            Action::DeletePages | Action::ExtractPages => s.options.pages.is_none(),
            _ => false,
        };
        if missing {
            problems.push(format!("Bước “{}” thiếu thông tin: nói rõ hơn (chữ chìm là gì, trang nào…).", s.label));
        }
    }
    problems
}

fn guide_text() -> String {
    Action::ALL.iter().map(|a| format!("- {}: {}", a.id(), a.guide())).collect::<Vec<_>>().join("\n")
}

fn files_summary(files: &[PathBuf]) -> String {
    if files.is_empty() {
        return "(chưa chọn tệp nào)".into();
    }
    let mut counts: Vec<(String, usize)> = Vec::new();
    for f in files {
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("không đuôi").to_ascii_lowercase();
        match counts.iter_mut().find(|(e, _)| *e == ext) {
            Some((_, n)) => *n += 1,
            None => counts.push((ext, 1)),
        }
    }
    let names: Vec<String> = files.iter().take(25).map(|f| f.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
    format!(
        "{} tệp: {}. Tên: {}{}",
        files.len(),
        counts.iter().map(|(e, n)| format!("{n} .{e}")).collect::<Vec<_>>().join(", "),
        names.join(", "),
        if files.len() > 25 { ", …" } else { "" }
    )
}

/// Kiểu số trang người dùng gõ mẫu ngay trong lệnh ("kiểu 1/10", "Trang 1/10", "trang 1"): tin mẫu hơn tin AI.
pub fn format_hint(request: &str) -> Option<&'static str> {
    let t = request.to_lowercase();
    let chars: Vec<char> = t.chars().collect();
    for i in 0..chars.len() {
        if !chars[i].is_ascii_digit() || (i > 0 && chars[i - 1].is_ascii_digit()) {
            continue;
        }
        let mut j = i;
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
        // Mẫu minh hoạ luôn bắt đầu từ 1 ("1/10", "Trang 1"); "từ trang 3" là chuyện khác.
        if chars[i..j].iter().collect::<String>() != "1" {
            continue;
        }
        let rest: String = chars[j..].iter().collect::<String>();
        let slash = rest.trim_start().starts_with('/') && rest.trim_start()[1..].trim_start().starts_with(|c: char| c.is_ascii_digit());
        let before: String = chars[..i].iter().collect::<String>();
        let word = before.trim_end().ends_with("trang");
        return match (word, slash) {
            (true, true) => Some("trang_x_y"),
            (true, false) => Some("trang_x"),
            (false, true) => Some("x_y"),
            (false, false) => continue,
        };
    }
    None
}

/// Dựng kế hoạch từ JSON AI trả (tách riêng để kiểm thử không cần model).
pub fn plan_from_reply(reply: &str, files: Vec<PathBuf>) -> Plan {
    plan_for(reply, "", files)
}

/// Như `plan_from_reply`, có câu lệnh gốc để chỉnh tuỳ chọn người dùng đã gõ rõ.
pub fn plan_for(reply: &str, request: &str, files: Vec<PathBuf>) -> Plan {
    let v: Json = serde_json::from_str(reply).unwrap_or(Json::Null);
    let mut steps: Vec<Step> = Vec::new();
    let mut unknown = Vec::new();
    for item in v["buoc"].as_array().cloned().unwrap_or_default().into_iter().take(8) {
        let id = item["viec"].as_str().unwrap_or_default();
        match Action::from_id(id) {
            Some(action) => {
                let options = Options::sanitize(action, &item["tuy_chon"]);
                let label = label(action, &options);
                steps.push(Step { action, options, label });
            }
            None if !id.is_empty() => unknown.push(id.to_string()),
            None => {}
        }
    }
    // AI hay tự chọn "nén mạnh" (làm mờ ảnh) dù người dùng không nói: chỉ giữ khi câu lệnh có ý đó.
    if !request.is_empty() {
        let t = request.to_lowercase();
        let wants_strong = ["mạnh", "thật nhẹ", "nhẹ nhất", "nhỏ nhất", "thật nhỏ", "zalo", "email", "mail", "gửi"].iter().any(|w| t.contains(w));
        for step in steps.iter_mut().filter(|s| s.action == Action::CompressPdf && s.options.level.as_deref() == Some("strong") && !wants_strong) {
            step.options.level = None;
            step.label = label(step.action, &step.options);
        }
    }
    if let Some(f) = format_hint(request) {
        for step in steps.iter_mut().filter(|s| s.action == Action::NumberPages) {
            step.options.format = Some(f.to_string());
            step.label = label(step.action, &step.options);
        }
    }
    // Mỗi bước đã chạy cho mọi tệp: AI lặp một việc cho từng tệp thì gộp lại.
    steps.dedup_by(|b, a| b.action == a.action && b.options == a.options);
    // Bước đã ra MỘT tệp (gộp ảnh, ảnh chụp → PDF, gộp PDF) thì bước "gộp PDF" ngay sau là thừa.
    steps.dedup_by(|b, a| b.action == Action::MergePdf && matches!(a.action, Action::ImagesToPdf | Action::ScanToPdf | Action::MergePdf));
    let first = steps.first().map(|s| s.action);
    let files: Vec<PathBuf> = match first {
        Some(a) => files.into_iter().filter(|f| a.accepts(f)).collect(),
        None => files,
    };
    let mut problems = check(&steps, &files);
    if !unknown.is_empty() {
        problems.push(format!("Có việc chưa làm được bằng lệnh: {}.", unknown.join(", ")));
    }
    let reply = v["tra_loi"].as_str().unwrap_or_default().trim().to_string();
    Plan { steps, files, reply, problems }
}

pub fn plan(args: PlanArgs, ctx: &mut ToolContext<'_>) -> Result<Plan> {
    let request = args.text.trim();
    if request.is_empty() {
        return Err(OfficeError::Invalid("Gõ việc cần làm trước, vd “gộp các PDF rồi đánh số trang”.".into()));
    }
    let files = expand(&args.files);
    ctx.log_line("Đang hiểu yêu cầu…");
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    let prompt = format!(
        "Bạn điều khiển phần mềm văn phòng Workbee. Các việc làm được (chỉ dùng đúng tên này):\n{}\n\n\
Tệp người dùng đã chọn: {}\n\nYêu cầu: \"{request}\"\n\n\
Lập chuỗi bước theo đúng thứ tự cần làm; kết quả bước trước là đầu vào bước sau. Chỉ dùng việc trong danh sách, \
và CHỈ những việc người dùng nói ra: không tự thêm bước (không tự nén, không tự đóng chữ chìm). \
Các việc sau KHÔNG làm được: gửi email/Zalo, in, dịch, sửa nội dung văn bản, ký số, tải lên mạng. Nếu việc chính của yêu cầu \
là một trong số đó thì trả buoc rỗng; nếu chỉ một phần thì bỏ phần đó. tra_loi: một câu nói phần nào không làm được (để trống nếu làm được hết). \
Không đoán tuỳ chọn người dùng không nói (bỏ trống để dùng mặc định). \
Mỗi việc tự áp dụng cho TẤT CẢ tệp: không lặp một việc cho từng tệp. \
Ví dụ: \"in giúp tôi mấy file này\" → {{\"buoc\": [], \"tra_loi\": \"Workbee chưa in được.\"}}; \
\"dịch tài liệu sang tiếng Trung rồi nén lại\" → {{\"buoc\": [{{\"viec\": \"compress_pdf\", \"tuy_chon\": {{}}}}], \"tra_loi\": \"Phần dịch chưa làm được.\"}}; \
\"5 file excel này chuyển hết sang pdf\" → {{\"buoc\": [{{\"viec\": \"to_pdf\", \"tuy_chon\": {{}}}}], \"tra_loi\": \"\"}}. \
Trả JSON {{\"buoc\": [{{\"viec\": \"tên việc\", \"tuy_chon\": {{}}}}], \"tra_loi\": \"một câu ngắn tiếng Việt\"}}.",
        guide_text(),
        files_summary(&files)
    );
    let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 700, json: true };
    let reply = engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?;
    Ok(plan_for(&reply, request, files))
}

// ------------------------------------------------------------------ chạy

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunArgs {
    pub steps: Vec<Step>,
    pub files: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReply {
    /// Kết quả bước cuối + lỗi các bước giữa.
    pub reports: Vec<FileReport>,
}

fn typed<T: serde::de::DeserializeOwned>(v: Json) -> Result<T> {
    serde_json::from_value(v).map_err(|e| OfficeError::Invalid(format!("Tuỳ chọn không hợp lệ: {e}")))
}

/// Chạy một bước trên `inputs`, trả báo cáo từng tệp kết quả.
fn run_step(step: &Step, inputs: &[PathBuf], ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    use workbee_office::{excel_tools, media_compress, pdf};
    let o = &step.options;
    let paths = json!(inputs);
    match step.action {
        Action::ToPdf => pdf::convert::convert(typed(json!({"paths": paths}))?, ctx),
        Action::ImagesToPdf => {
            let out = workbee_core::images_to_pdf(inputs, None, &workbee_core::CancelToken::new()).map_err(|e| OfficeError::Invalid(e.to_string()))?;
            let report = FileReport { input: inputs[0].clone(), output: Some(out), ok: true, message: format!("Gộp {} ảnh thành PDF", inputs.len()) };
            ctx.emit(&report);
            Ok(vec![report])
        }
        Action::ScanToPdf => {
            let args = crate::docscan::CleanArgs {
                files: inputs.to_vec(),
                tone: match o.tone.as_deref() {
                    Some("bw") => crate::docscan::Tone::Bw,
                    Some("gray") => crate::docscan::Tone::Gray,
                    _ => crate::docscan::Tone::Color,
                },
                output: crate::docscan::CleanOutput::Pdf,
            };
            Ok(crate::docscan::clean(args, ctx)?.reports)
        }
        Action::MergePdf => pdf::ops::merge(typed(json!({"paths": paths}))?, ctx),
        Action::SplitPdf => {
            let mut all = Vec::new();
            for p in inputs {
                all.extend(pdf::ops::split(typed(json!({"path": p, "ranges": o.ranges}))?, ctx)?);
            }
            Ok(all)
        }
        Action::NumberPages => {
            let mut v = json!({"paths": paths});
            if let Some(p) = &o.position {
                v["position"] = json!(p);
            }
            if let Some(f) = &o.format {
                v["format"] = json!(f);
            }
            if let Some(n) = o.skip_first {
                v["skipFirst"] = json!(n);
            }
            pdf::ops::number(typed(v)?, ctx)
        }
        Action::CompressPdf => pdf::ops::compress(typed(json!({"paths": paths, "level": o.level.as_deref().unwrap_or("medium")}))?, ctx),
        Action::Watermark => pdf::watermark::add(typed(json!({"paths": paths, "text": o.text.as_deref().unwrap_or_default()}))?, ctx),
        Action::RotatePages => pdf::ops::pages(typed(json!({"paths": paths, "op": "rotate", "pages": o.pages.as_deref().unwrap_or_default(), "angle": o.angle.unwrap_or(90)}))?, ctx),
        Action::DeletePages => pdf::ops::pages(typed(json!({"paths": paths, "op": "delete", "pages": o.pages.as_deref().unwrap_or_default()}))?, ctx),
        Action::ExtractPages => pdf::ops::pages(typed(json!({"paths": paths, "op": "extract", "pages": o.pages.as_deref().unwrap_or_default()}))?, ctx),
        Action::Ocr => pdf::ocr::run(typed(json!({"paths": paths, "output": o.output.as_deref().unwrap_or("docx")}))?, ctx),
        Action::CompressImages => {
            let mut v = json!({"paths": paths});
            if let Some(n) = o.max_pixels {
                v["maxPixels"] = json!(n);
            }
            if let Some(q) = o.quality {
                v["quality"] = json!(q);
            }
            let result = media_compress::run(typed(v)?, ctx)?;
            Ok(result.files.into_iter().map(|f| FileReport { input: f.input, output: f.output, ok: f.ok, message: f.message }).collect())
        }
        Action::StackExcel => {
            let r = excel_tools::combine::stack(typed(json!({"paths": paths}))?, ctx)?;
            let report = FileReport { input: inputs[0].clone(), output: Some(r.output), ok: true, message: format!("Gộp {} tệp, {} dòng dữ liệu", r.files, r.rows) };
            ctx.emit(&report);
            Ok(vec![report])
        }
    }
}

pub fn run(args: RunArgs, ctx: &mut ToolContext<'_>) -> Result<RunReply> {
    let steps: Vec<Step> = args.steps.into_iter().map(|mut s| {
        s.label = label(s.action, &s.options);
        s
    }).collect();
    let files: Vec<PathBuf> = match steps.first() {
        Some(first) => expand(&args.files).into_iter().filter(|f| first.action.accepts(f)).collect(),
        None => return Err(OfficeError::Invalid("Chưa có bước nào để chạy.".into())),
    };
    let problems = check(&steps, &files);
    if let Some(p) = problems.first() {
        return Err(OfficeError::Invalid(p.clone()));
    }
    let originals: HashSet<PathBuf> = files.iter().cloned().collect();
    let mut inputs = files;
    let mut intermediates: Vec<PathBuf> = Vec::new();
    let mut failures: Vec<FileReport> = Vec::new();
    let mut last: Vec<FileReport> = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(OfficeError::Invalid("Đã dừng.".into()));
        }
        ctx.log_line(&format!("Bước {}/{}: {}…", i + 1, steps.len(), step.label));
        let reports = run_step(step, &inputs, ctx).map_err(|e| OfficeError::Invalid(format!("Bước {} ({}): {e}", i + 1, step.label)))?;
        let outputs: Vec<PathBuf> = reports.iter().filter(|r| r.ok).filter_map(|r| r.output.clone()).collect();
        failures.extend(reports.iter().filter(|r| !r.ok).cloned());
        if outputs.is_empty() {
            return Err(OfficeError::Invalid(format!(
                "Bước {} ({}) không ra tệp nào{}",
                i + 1,
                step.label,
                failures.last().map(|f| format!(": {}", f.message)).unwrap_or_default()
            )));
        }
        if i + 1 < steps.len() {
            intermediates.extend(outputs.iter().filter(|p| !originals.contains(*p)).cloned());
        }
        last = reports.into_iter().filter(|r| r.ok).collect();
        inputs = outputs;
    }
    // Tệp trung gian (vd PDF từng tệp trước khi gộp) xoá đi; tệp gốc và kết quả cuối giữ nguyên.
    let finals: HashSet<PathBuf> = last.iter().filter_map(|r| r.output.clone()).collect();
    for p in intermediates.iter().filter(|p| !finals.contains(*p) && !originals.contains(*p)) {
        if p.is_dir() {
            let _ = std::fs::remove_dir_all(p);
        } else {
            let _ = std::fs::remove_file(p);
        }
    }
    last.extend(failures);
    Ok(RunReply { reports: last })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn plan_keeps_only_whitelisted_actions_and_valid_options() {
        let reply = r#"{"buoc":[{"viec":"to_pdf","tuy_chon":{}},{"viec":"merge_pdf"},{"viec":"number_pages","tuy_chon":{"position":"bottom_right","format":"x_y","font":"Arial"}},{"viec":"rm_rf","tuy_chon":{}}],"tra_loi":"ok"}"#;
        let plan = plan_from_reply(reply, vec![p("a.docx"), p("b.docx"), p("ghi-chu.txt.bak")]);
        assert_eq!(plan.steps.iter().map(|s| s.action).collect::<Vec<_>>(), vec![Action::ToPdf, Action::MergePdf, Action::NumberPages]);
        assert_eq!(plan.steps[2].options.position.as_deref(), Some("bottom_right"));
        assert_eq!(plan.files, vec![p("a.docx"), p("b.docx")], "chỉ giữ tệp hợp bước đầu");
        assert!(plan.problems.iter().any(|x| x.contains("rm_rf")), "{:?}", plan.problems);
    }

    #[test]
    fn bad_chain_and_missing_required_options_are_reported() {
        let reply = r#"{"buoc":[{"viec":"merge_pdf"},{"viec":"stack_excel"},{"viec":"watermark","tuy_chon":{"text":"  "}}]}"#;
        let plan = plan_from_reply(reply, vec![p("a.pdf"), p("b.pdf")]);
        assert!(plan.problems.iter().any(|x| x.starts_with("Không nối được")), "{:?}", plan.problems);
        assert!(plan.problems.iter().any(|x| x.contains("thiếu thông tin")), "{:?}", plan.problems);
    }

    #[test]
    fn merge_after_a_single_file_step_is_dropped() {
        let reply = r#"{"buoc":[{"viec":"scan_to_pdf","tuy_chon":{"tone":"bw"}},{"viec":"merge_pdf"},{"viec":"compress_pdf"}]}"#;
        let plan = plan_from_reply(reply, vec![p("a.jpg"), p("b.jpg")]);
        assert_eq!(plan.steps.iter().map(|s| s.action).collect::<Vec<_>>(), vec![Action::ScanToPdf, Action::CompressPdf]);
        let reply = r#"{"buoc":[{"viec":"to_pdf"},{"viec":"merge_pdf"}]}"#;
        assert_eq!(plan_from_reply(reply, vec![p("a.docx")]).steps.len(), 2, "Word → PDF ra nhiều tệp: giữ bước gộp");
    }

    #[test]
    fn typed_page_number_samples_win() {
        assert_eq!(format_hint("đánh số trang kiểu 1/10, bỏ bìa"), Some("x_y"));
        assert_eq!(format_hint("đánh số dạng Trang 1/10"), Some("trang_x_y"));
        assert_eq!(format_hint("ghi trang 1, trang 2 ở chân"), Some("trang_x"));
        assert_eq!(format_hint("đánh số từ trang 3 trở đi"), None);
        assert_eq!(format_hint("gộp 3 file pdf"), None);
        let reply = r#"{"buoc":[{"viec":"number_pages","tuy_chon":{"format":"trang_x_y"}}]}"#;
        let plan = plan_for(reply, "đánh số kiểu 1/10", vec![p("a.pdf")]);
        assert_eq!(plan.steps[0].options.format.as_deref(), Some("x_y"));
        assert!(plan.steps[0].label.contains("“1/10”"));
    }

    #[test]
    fn strong_compression_only_when_asked() {
        let reply = r#"{"buoc":[{"viec":"compress_pdf","tuy_chon":{"level":"strong"}}]}"#;
        assert_eq!(plan_for(reply, "rồi nén lại", vec![p("a.pdf")]).steps[0].options.level, None);
        assert_eq!(plan_for(reply, "nén thật nhẹ để gửi zalo", vec![p("a.pdf")]).steps[0].options.level.as_deref(), Some("strong"));
    }

    #[test]
    fn repeated_per_file_steps_collapse() {
        let reply = r#"{"buoc":[{"viec":"to_pdf"},{"viec":"to_pdf"},{"viec":"merge_pdf"}]}"#;
        let plan = plan_from_reply(reply, vec![p("a.docx"), p("b.docx")]);
        assert_eq!(plan.steps.iter().map(|s| s.action).collect::<Vec<_>>(), vec![Action::ToPdf, Action::MergePdf]);
        assert!(plan.problems.is_empty(), "{:?}", plan.problems);
    }

    #[test]
    fn page_lists_reject_anything_but_numbers() {
        assert_eq!(page_list(&json!({"pages": "1-3, 5"}), "pages").as_deref(), Some("1-3,5"));
        assert_eq!(page_list(&json!({"pages": 2}), "pages").as_deref(), Some("2"));
        assert!(page_list(&json!({"pages": "trang cuối"}), "pages").is_none());
        assert!(page_list(&json!({"pages": "1; rm -rf /"}), "pages").is_none());
    }

    /// Mọi tuỳ chọn app dựng phải khớp đúng kiểu tham số của công cụ (bắt sai tên enum ngay khi kiểm thử).
    #[test]
    fn every_option_value_deserializes_into_the_real_tool_args() {
        use workbee_office::{excel_tools, media_compress, pdf};
        let paths = json!(["a.pdf"]);
        for position in ["bottom_center", "bottom_right", "bottom_left", "top_center", "top_right", "top_left"] {
            for format in ["trang_x_y", "trang_x", "x_y", "x"] {
                typed::<pdf::ops::NumberArgs>(json!({"paths": paths, "position": position, "format": format, "skipFirst": 1})).unwrap();
            }
        }
        for level in ["light", "medium", "strong"] {
            typed::<pdf::ops::CompressArgs>(json!({"paths": paths, "level": level})).unwrap();
        }
        for op in ["rotate", "delete", "extract"] {
            typed::<pdf::ops::PagesArgs>(json!({"paths": paths, "op": op, "pages": "1", "angle": 90})).unwrap();
        }
        for output in ["docx", "pdf", "txt"] {
            typed::<pdf::ocr::OcrArgs>(json!({"paths": paths, "output": output})).unwrap();
        }
        typed::<pdf::ops::SplitArgs>(json!({"path": "a.pdf", "ranges": null})).unwrap();
        typed::<pdf::ops::MergeArgs>(json!({"paths": paths})).unwrap();
        typed::<pdf::watermark::WatermarkArgs>(json!({"paths": paths, "text": "MẬT"})).unwrap();
        typed::<pdf::convert::ConvertArgs>(json!({"paths": paths})).unwrap();
        typed::<media_compress::CompressArgs>(json!({"paths": paths, "maxPixels": 1280, "quality": 70})).unwrap();
        typed::<excel_tools::combine::StackArgs>(json!({"paths": paths})).unwrap();
    }

    #[test]
    fn labels_are_plain_vietnamese() {
        let o = Options { pages: Some("1-2".into()), angle: Some(180), ..Default::default() };
        assert_eq!(label(Action::RotatePages, &o), "Xoay trang 1-2 180° theo chiều kim đồng hồ");
        let o = Options { format: Some("x_y".into()), position: Some("bottom_right".into()), skip_first: Some(1), ..Default::default() };
        assert_eq!(label(Action::NumberPages, &o), "Đánh số trang “1/10” ở góc dưới phải, bỏ 1 trang đầu");
    }
}
