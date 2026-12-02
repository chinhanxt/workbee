//! Ảnh bằng mắt AI: mô tả ảnh/biểu đồ thành đoạn văn cho báo cáo, đặt tên ảnh theo nội dung (có hoàn tác),
//! tìm ảnh trong thư mục bằng lời mô tả. Mô tả ảnh được lưu lại để lần tìm sau không phải xem lại ảnh cũ.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use workbee_office::error::{OfficeError, Result};
use workbee_office::tools::ToolContext;

use crate::engine::{self, Ask, Lease};
use crate::media;
use crate::store;

fn stopped() -> OfficeError {
    OfficeError::Invalid("Đã dừng.".into())
}

/// Ảnh trong danh sách (thư mục thì lấy ảnh ngay trong đó, không đi sâu).
pub fn expand_images(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(p)
                .map(|rd| rd.flatten().map(|e| e.path()).filter(|f| f.is_file() && media::is_image(f)).collect())
                .unwrap_or_default();
            inside.sort();
            out.extend(inside);
        } else if media::is_image(p) {
            out.push(p.clone());
        }
    }
    out
}

fn look(lease: &Lease, file: &Path, prompt: &str, max_tokens: u32, json: bool, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<String> {
    let image = media::page_image(file, 0)?;
    let ask = Ask { system: None, prompt, images: std::slice::from_ref(&image), max_tokens, json };
    engine::ask(lease, &ask, ctx.cancelled, token)
}

// ------------------------------------------------------------------ mô tả

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DescribeArgs {
    pub files: Vec<PathBuf>,
    /// report: đoạn văn cho báo cáo; caption: một câu chú thích; data: số liệu biểu đồ thành bảng.
    #[serde(default)]
    pub style: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DescribeReply {
    pub text: String,
}

fn describe_prompt(style: &str) -> &'static str {
    match style {
        "caption" => "Viết một câu chú thích ngắn (dưới 20 từ) bằng tiếng Việt cho ảnh này, kiểu chú thích dưới ảnh trong báo cáo. Chỉ trả câu chú thích.",
        "data" => "Nếu ảnh là biểu đồ hoặc bảng số liệu: chép lại số liệu thành bảng Markdown (đủ nhãn, đơn vị), rồi một câu nhận xét xu hướng chính. \
Nếu không phải biểu đồ, mô tả ngắn nội dung ảnh. Không bịa số không có trong ảnh.",
        _ => "Viết một đoạn văn tiếng Việt (3–5 câu) mô tả ảnh này để chèn vào báo cáo công việc: ảnh thể hiện gì, ở đâu, hoạt động gì, \
chi tiết đáng chú ý; nếu là biểu đồ thì nêu xu hướng và số liệu chính. Văn phong trang trọng, khách quan, không đoán tên người.",
    }
}

pub fn describe(args: DescribeArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<DescribeReply> {
    let files = expand_images(&args.files);
    if files.is_empty() {
        return Err(OfficeError::Invalid("Chọn ảnh trước.".into()));
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    let mut text = String::new();
    for (i, file) in files.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(stopped());
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        ctx.log_line(&format!("Đang xem {name} ({}/{})…", i + 1, files.len()));
        let head = if files.len() > 1 { format!("{}### {name}\n\n", if i > 0 { "\n\n" } else { "" }) } else { String::new() };
        token(&head);
        text.push_str(&head);
        let body = look(&lease, file, describe_prompt(&args.style), 1200, false, ctx, token)?;
        text.push_str(body.trim());
        (ctx.progress)(i + 1, files.len());
    }
    Ok(DescribeReply { text })
}

// ------------------------------------------------------------------ đặt tên theo nội dung

#[derive(Debug, Clone, Deserialize)]
pub struct NameArgs {
    pub files: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rename {
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct NameReply {
    pub items: Vec<Rename>,
}

/// Tên tệp an toàn trên mọi hệ điều hành: bỏ ký tự cấm, gọn khoảng trắng, tối đa 80 ký tự.
pub fn safe_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '.')
        .chars()
        .map(|c| if "\\/:*?\"<>|\n\r\t".contains(c) { ' ' } else { c })
        .collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(80).collect::<String>().trim().to_string()
}

/// Đường dẫn mới chưa có trên đĩa và không trùng tên khác trong cùng lô.
fn free_target(dir: &Path, stem: &str, ext: &str, taken: &mut Vec<PathBuf>) -> PathBuf {
    let make = |n: usize| {
        let name = if n == 0 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") };
        dir.join(name)
    };
    let mut n = 0;
    loop {
        let candidate = make(n);
        if !candidate.exists() && !taken.contains(&candidate) {
            taken.push(candidate.clone());
            return candidate;
        }
        n += 1;
    }
}

pub fn suggest_names(args: NameArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<NameReply> {
    let files = expand_images(&args.files);
    if files.is_empty() {
        return Err(OfficeError::Invalid("Chọn ảnh hoặc thư mục ảnh trước.".into()));
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    let prompt = "Đặt tên tệp cho ảnh này: 3–8 từ tiếng Việt có dấu, mô tả đúng nội dung chính (sự kiện, đồ vật, giấy tờ, nơi chốn), \
không đoán tên người, không đuôi tệp, không ngày tháng nếu ảnh không ghi. Trả JSON {\"ten\": \"...\"}.";
    let mut taken = Vec::new();
    let mut items = Vec::new();
    for (i, file) in files.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(stopped());
        }
        ctx.log_line(&format!("Đang xem ảnh {}/{}…", i + 1, files.len()));
        let reply = look(&lease, file, prompt, 200, true, ctx, &mut |_| {})?;
        let name = serde_json::from_str::<Json>(&reply).ok().and_then(|v| v["ten"].as_str().map(safe_name)).unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_ascii_lowercase();
        let dir = file.parent().unwrap_or_else(|| Path::new("."));
        let to = free_target(dir, &name, &ext, &mut taken);
        token(&format!("{} → {}\n", file.file_name().unwrap_or_default().to_string_lossy(), to.file_name().unwrap_or_default().to_string_lossy()));
        items.push(Rename { from: file.clone(), to });
        (ctx.progress)(i + 1, files.len());
    }
    Ok(NameReply { items })
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApplyArgs {
    pub items: Vec<Rename>,
}

/// Đổi tên theo danh sách; trả danh sách ngược để hoàn tác. Không bao giờ đè tệp có sẵn.
pub fn apply_names(args: ApplyArgs) -> Result<NameReply> {
    let mut done = Vec::new();
    for item in &args.items {
        if item.to.exists() || !item.from.exists() {
            continue;
        }
        std::fs::rename(&item.from, &item.to).map_err(|e| OfficeError::io(&item.from, e))?;
        done.push(Rename { from: item.to.clone(), to: item.from.clone() });
    }
    Ok(NameReply { items: done })
}

// ------------------------------------------------------------------ tìm ảnh bằng mô tả

#[derive(Debug, Clone, Deserialize)]
pub struct FindArgs {
    pub files: Vec<PathBuf>,
    pub query: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub path: PathBuf,
    pub caption: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FindReply {
    pub found: Vec<Found>,
    pub looked: usize,
}

fn cache_path() -> PathBuf {
    store::ai_dir().join("mo-ta-anh.json")
}

/// Khoá bộ nhớ đệm: đường dẫn + cỡ + giờ sửa (ảnh bị thay thì xem lại).
fn cache_key(path: &Path) -> String {
    let meta = std::fs::metadata(path).ok();
    let size = meta.as_ref().map_or(0, |m| m.len());
    let modified = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    format!("{}|{size}|{modified}", path.display())
}

pub fn find(args: FindArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<FindReply> {
    let query = args.query.trim();
    if query.is_empty() {
        return Err(OfficeError::Invalid("Gõ mô tả ảnh cần tìm.".into()));
    }
    let files = expand_images(&args.files);
    if files.is_empty() {
        return Err(OfficeError::Invalid("Chọn thư mục ảnh trước.".into()));
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    let mut cache: HashMap<String, String> = std::fs::read(cache_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let prompt = "Mô tả ảnh này trong một câu tiếng Việt chi tiết (đối tượng, hoạt động, nơi chốn, chữ nổi bật trong ảnh) để sau này tìm lại. Chỉ trả câu mô tả.";
    let mut captions = Vec::new();
    let mut fresh = 0;
    for (i, file) in files.iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        let key = cache_key(file);
        let caption = match cache.get(&key) {
            Some(c) => c.clone(),
            None => {
                ctx.log_line(&format!("Đang xem ảnh {}/{} (lần sau tìm tức thì)…", i + 1, files.len()));
                let c = look(&lease, file, prompt, 160, false, ctx, &mut |_| {})?.trim().to_string();
                cache.insert(key, c.clone());
                fresh += 1;
                c
            }
        };
        captions.push(caption);
        (ctx.progress)(i + 1, files.len());
    }
    if fresh > 0 {
        if let Ok(bytes) = serde_json::to_vec(&cache) {
            let _ = std::fs::create_dir_all(store::ai_dir());
            let _ = std::fs::write(cache_path(), bytes);
        }
    }
    if (ctx.cancelled)() {
        return Err(stopped());
    }
    ctx.log_line("Đang so với mô tả cần tìm…");
    let list: Vec<String> = captions.iter().enumerate().map(|(i, c)| format!("{}: {c}", i + 1)).collect();
    let ask = Ask {
        system: None,
        prompt: &format!(
            "Danh sách mô tả ảnh (số: mô tả):\n{}\n\nCần tìm: \"{query}\". Trả JSON {{\"anh\": [các số của ảnh khớp, khớp nhất trước]}}. Không khớp thì mảng rỗng.",
            list.join("\n")
        ),
        images: &[],
        max_tokens: 400,
        json: true,
    };
    let reply = engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?;
    let picks: Vec<usize> = serde_json::from_str::<Json>(&reply)
        .ok()
        .and_then(|v| v["anh"].as_array().map(|a| a.iter().filter_map(Json::as_u64).map(|n| n as usize).collect()))
        .unwrap_or_default();
    let mut found = Vec::new();
    for n in picks {
        if let (Some(path), Some(caption)) = (files.get(n.wrapping_sub(1)), captions.get(n.wrapping_sub(1))) {
            if !found.iter().any(|f: &Found| &f.path == path) {
                token(&format!("{} — {caption}\n", path.file_name().unwrap_or_default().to_string_lossy()));
                found.push(Found { path: path.clone(), caption: caption.clone() });
            }
        }
    }
    Ok(FindReply { found, looked: files.len() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe_on_every_system() {
        assert_eq!(safe_name("  Hội nghị tổng kết: năm 2026 / phòng A?  "), "Hội nghị tổng kết năm 2026 phòng A");
        assert_eq!(safe_name("\"Biên bản bàn giao.\""), "Biên bản bàn giao");
        assert!(safe_name(&"a".repeat(200)).chars().count() <= 80);
    }

    #[test]
    fn rename_never_overwrites_and_can_undo() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("IMG_1.jpg");
        let existing = dir.path().join("Hội nghị.jpg");
        std::fs::write(&a, b"1").unwrap();
        std::fs::write(&existing, b"2").unwrap();
        let mut taken = Vec::new();
        let target = free_target(dir.path(), "Hội nghị", "jpg", &mut taken);
        assert_eq!(target, dir.path().join("Hội nghị (1).jpg"));
        let undo = apply_names(ApplyArgs { items: vec![Rename { from: a.clone(), to: target.clone() }] }).unwrap();
        assert!(target.exists() && !a.exists() && existing.exists());
        apply_names(ApplyArgs { items: undo.items }).unwrap();
        assert!(a.exists() && !target.exists());
    }

    #[test]
    fn folders_expand_to_their_images_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.png"), b"").unwrap();
        std::fs::write(dir.path().join("a.jpg"), b"").unwrap();
        std::fs::write(dir.path().join("note.txt"), b"").unwrap();
        let list = expand_images(&[dir.path().to_path_buf()]);
        assert_eq!(list, vec![dir.path().join("a.jpg"), dir.path().join("b.png")]);
    }
}
