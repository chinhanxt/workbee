//! Chữ chìm: chữ chéo bán trong suốt giữa mỗi trang PDF, hoặc WordArt chữ chìm kiểu Word cho DOCX.
//! Công cụ `watermark_add`/`watermark_remove` tự nhận loại file.

use std::path::{Path, PathBuf};

use lopdf::{dictionary, Document, Object, ObjectId};
use serde::Deserialize;

use super::doc::{self, f, sibling};
use super::font;
use super::ops::for_each;
use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{FileReport, Outcome};
use crate::tools::ToolContext;
use crate::word::watermark::{self as word_watermark, WatermarkStyle};

/// Tên tài nguyên của Workbee trong trang PDF, để nhận ra và gỡ chữ chìm đã chèn.
const PDF_FONT: &str = "MxWmF";
const PDF_STATE: &str = "MxWmGS";
/// Đánh dấu luồng nội dung chữ chìm (comment PDF đầu luồng).
const PDF_MARK: &[u8] = b"% workbee-watermark\n";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkArgs {
    pub paths: Vec<PathBuf>,
    pub text: String,
    /// Độ đậm 0–1 (0,15 là nhạt vừa).
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    /// Cỡ chữ (pt); trống = tự co cho vừa đường chéo trang.
    #[serde(default)]
    pub font_size: Option<f64>,
    /// Màu `#RRGGBB`; trống = xám.
    #[serde(default)]
    pub color: Option<String>,
}

fn default_opacity() -> f64 {
    0.2
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveArgs {
    pub paths: Vec<PathBuf>,
}

/// `#RRGGBB` → (r, g, b) trong 0–1.
pub fn parse_color(color: Option<&str>) -> Result<(f64, f64, f64)> {
    let Some(raw) = color.map(str::trim).filter(|c| !c.is_empty()) else {
        return Ok((0.5, 0.5, 0.5));
    };
    let hex = raw.trim_start_matches('#');
    let bad = || OfficeError::Invalid(format!("Màu \"{raw}\" không hợp lệ (dạng #RRGGBB)."));
    if hex.len() != 6 {
        return Err(bad());
    }
    let channel = |i: usize| {
        u8::from_str_radix(&hex[i..i + 2], 16)
            .map(|v| f64::from(v) / 255.0)
            .map_err(|_| bad())
    };
    Ok((channel(0)?, channel(2)?, channel(4)?))
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

fn is_word(path: &Path) -> bool {
    crate::output::is_word(path)
}

pub fn add(args: WatermarkArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    let text = args.text.trim().to_string();
    if text.is_empty() {
        return Err(OfficeError::Invalid(
            "Nhập chữ chìm, ví dụ MẬT hoặc BẢN NHÁP.".into(),
        ));
    }
    if args.paths.is_empty() {
        return Err(OfficeError::Invalid(
            "Chưa chọn file Word hoặc PDF nào.".into(),
        ));
    }
    let color = parse_color(args.color.as_deref())?;
    let opacity = args.opacity.clamp(0.03, 1.0);
    // WHY dò font một lần: font chỉ cần cho PDF, và có thể không có font tiếng Việt trên máy.
    let need_font = args.paths.iter().any(|p| is_pdf(p));
    let pdf_font = if need_font {
        Some(font::find_font_for(&text))
    } else {
        None
    };
    Ok(for_each(&args.paths, ctx, |path| {
        if is_pdf(path) {
            let font = pdf_font
                .as_ref()
                .expect("đã dò khi có PDF")
                .as_ref()
                .map_err(|e| OfficeError::Invalid(e.to_string()))?;
            add_pdf(path, &text, opacity, args.font_size, color, font)
        } else if is_word(path) {
            let style = WatermarkStyle {
                text: text.clone(),
                opacity,
                color: format!(
                    "#{:02x}{:02x}{:02x}",
                    (color.0 * 255.0) as u8,
                    (color.1 * 255.0) as u8,
                    (color.2 * 255.0) as u8
                ),
                font: "Times New Roman".into(),
                font_size: args.font_size,
            };
            word_file(path, "-chu-chim", |pkg| {
                word_watermark::add_watermark(pkg, &style)
            })
        } else {
            Err(OfficeError::Invalid(
                "Chữ chìm dùng cho file Word (.docx) hoặc PDF.".into(),
            ))
        }
    }))
}

pub fn remove(args: RemoveArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    if args.paths.is_empty() {
        return Err(OfficeError::Invalid(
            "Chưa chọn file Word hoặc PDF nào.".into(),
        ));
    }
    Ok(for_each(&args.paths, ctx, |path| {
        if is_pdf(path) {
            remove_pdf(path)
        } else if is_word(path) {
            word_file(path, "-bo-chu-chim", word_watermark::remove_watermark)
        } else {
            Err(OfficeError::Invalid(
                "Gỡ chữ chìm dùng cho file Word (.docx) hoặc PDF.".into(),
            ))
        }
    }))
}

fn word_file(
    path: &Path,
    suffix: &str,
    edit: impl FnOnce(&mut Package) -> Result<Outcome>,
) -> Result<FileReport> {
    let mut pkg = Package::open(path)?;
    match edit(&mut pkg)? {
        Outcome::Unchanged { message } => Ok(FileReport {
            input: path.to_path_buf(),
            output: None,
            ok: true,
            message,
        }),
        Outcome::Modified { message, .. } => {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("docx")
                .to_string();
            let out = sibling(path, suffix, &ext);
            pkg.save_to(&out)?;
            Ok(FileReport {
                input: path.to_path_buf(),
                output: Some(out),
                ok: true,
                message,
            })
        }
    }
}

fn add_pdf(
    path: &Path,
    text: &str,
    opacity: f64,
    font_size: Option<f64>,
    color: (f64, f64, f64),
    loaded: &font::LoadedFont,
) -> Result<FileReport> {
    let mut document = doc::load(path)?;
    doc::flatten_inherited(&mut document);
    strip_pdf_watermark(&mut document);
    let font_id = font::embed(&mut document, loaded, text);
    let state_id = document.add_object(dictionary! {
        "Type" => "ExtGState",
        "ca" => opacity as f32,
        "CA" => opacity as f32,
    });
    let (hex, width_units) = font::hex_glyphs(loaded, text);
    let pages: Vec<ObjectId> = document.get_pages().into_values().collect();
    for page_id in &pages {
        let geometry = doc::page_geometry(&document, *page_id);
        let (vw, vh) = geometry.visual_size();
        let diagonal = (vw * vw + vh * vh).sqrt();
        let angle = vh.atan2(vw);
        // Tự co: chữ chiếm khoảng 75% đường chéo trang.
        let size = font_size
            .unwrap_or(diagonal * 0.75 * 1000.0 / width_units.max(1.0))
            .clamp(8.0, 400.0);
        let text_width = width_units * size / 1000.0;
        let (cos, sin) = (angle.cos(), angle.sin());
        let m = geometry.visual_matrix();
        let mut content = PDF_MARK.to_vec();
        content.extend(
            format!(
                "q {} {} {} {} {} {} cm /{PDF_STATE} gs {} {} {} rg BT /{PDF_FONT} {} Tf {} {} {} {} {} {} Tm {} {} Td {hex} Tj ET Q\n",
                f(m[0]), f(m[1]), f(m[2]), f(m[3]), f(m[4]), f(m[5]),
                f(color.0), f(color.1), f(color.2),
                f(size),
                f(cos), f(sin), f(-sin), f(cos), f(vw / 2.0), f(vh / 2.0),
                f(-text_width / 2.0), f(-size * 0.35),
            )
            .into_bytes(),
        );
        doc::overlay(
            &mut document,
            *page_id,
            &[(PDF_FONT, font_id)],
            &[(PDF_STATE, state_id)],
            content,
        )?;
    }
    let out = sibling(path, "-chu-chim", "pdf");
    doc::save(&mut document, &out)?;
    Ok(FileReport {
        input: path.to_path_buf(),
        output: Some(out),
        ok: true,
        message: format!("Đã chèn chữ chìm \"{text}\" vào {} trang.", pages.len()),
    })
}

/// Gỡ các luồng chữ chìm Workbee đã chèn; trả số trang đã gỡ.
fn strip_pdf_watermark(document: &mut Document) -> usize {
    let pages: Vec<ObjectId> = document.get_pages().into_values().collect();
    let mut stripped = 0;
    for page_id in pages {
        let Ok(page) = document.get_dictionary(page_id) else {
            continue;
        };
        let Ok(Object::Array(contents)) = page.get(b"Contents") else {
            continue;
        };
        let contents = contents.clone();
        let mut kept = Vec::with_capacity(contents.len());
        let mut changed = false;
        for item in &contents {
            let ours = item
                .as_reference()
                .ok()
                .and_then(|id| document.get_object(id).ok())
                .and_then(|o| o.as_stream().ok())
                .and_then(|s| {
                    s.decompressed_content()
                        .ok()
                        .or_else(|| Some(s.content.clone()))
                })
                .is_some_and(|bytes| bytes.windows(PDF_MARK.len()).any(|w| w == PDF_MARK));
            if ours {
                changed = true;
                // Luồng chữ chìm cũng mang "Q" đóng nội dung cũ: thay bằng luồng chỉ có "Q".
                let close = document.add_object(lopdf::Stream::new(
                    lopdf::Dictionary::new(),
                    b"\nQ\n".to_vec(),
                ));
                kept.push(Object::Reference(close));
            } else {
                kept.push(item.clone());
            }
        }
        if changed {
            stripped += 1;
            if let Ok(page) = document.get_dictionary_mut(page_id) {
                page.set("Contents", Object::Array(kept));
            }
        }
    }
    stripped
}

fn remove_pdf(path: &Path) -> Result<FileReport> {
    let mut document = doc::load(path)?;
    let stripped = strip_pdf_watermark(&mut document);
    if stripped == 0 {
        return Ok(FileReport {
            input: path.to_path_buf(),
            output: None,
            ok: true,
            message: "Không thấy chữ chìm do Workbee chèn trong file.".into(),
        });
    }
    document.prune_objects();
    let out = sibling(path, "-bo-chu-chim", "pdf");
    doc::save(&mut document, &out)?;
    Ok(FileReport {
        input: path.to_path_buf(),
        output: Some(out),
        ok: true,
        message: format!("Đã gỡ chữ chìm ở {stripped} trang."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::doc::tests::sample;

    fn ctx_run<T>(f: impl FnOnce(&mut ToolContext<'_>) -> T) -> T {
        let mut progress = |_: usize, _: usize| {};
        let cancelled = || false;
        let mut ctx = ToolContext {
            log: None,
            item: None,
            progress: &mut progress,
            cancelled: &cancelled,
        };
        f(&mut ctx)
    }

    #[test]
    fn colors_parse() {
        assert_eq!(parse_color(None).unwrap(), (0.5, 0.5, 0.5));
        assert_eq!(parse_color(Some("#ff0000")).unwrap(), (1.0, 0.0, 0.0));
        assert!(parse_color(Some("red")).is_err());
    }

    #[test]
    fn pdf_watermark_round_trip() {
        if font::find_font_for("BẢN NHÁP").is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.pdf");
        doc::save(&mut sample(2), &path).unwrap();
        let args = WatermarkArgs {
            paths: vec![path.clone()],
            text: "BẢN NHÁP".into(),
            opacity: 0.2,
            font_size: None,
            color: None,
        };
        let reports = ctx_run(|c| add(args, c)).unwrap();
        assert!(reports[0].ok, "{}", reports[0].message);
        let marked = reports[0].output.clone().unwrap();
        let back = Document::load(&marked).unwrap();
        let page = back.get_pages()[&1];
        assert!(back
            .get_page_content(page)
            .windows(PDF_MARK.len())
            .any(|w| w == PDF_MARK));
        let removed = ctx_run(|c| {
            remove(
                RemoveArgs {
                    paths: vec![marked],
                },
                c,
            )
        })
        .unwrap();
        assert!(
            removed[0].ok && removed[0].output.is_some(),
            "{}",
            removed[0].message
        );
        let clean = Document::load(removed[0].output.as_ref().unwrap()).unwrap();
        let content = clean.get_page_content(clean.get_pages()[&1]);
        assert!(!content.windows(PDF_MARK.len()).any(|w| w == PDF_MARK));
        assert!(String::from_utf8_lossy(&content).contains("Page 1"));
    }
}
