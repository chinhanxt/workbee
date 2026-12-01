//! Công cụ PDF: gộp, tách, xoay/xoá/trích trang, đánh số trang, nén.

use std::collections::BTreeSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lopdf::{Document, Object, ObjectId};
use serde::Deserialize;

use super::doc::{self, f, helvetica, helvetica_width, human_size, pdf_literal, sibling};
use super::engine;
use crate::error::{OfficeError, Result};
use crate::task::{FileReport, PagePosition};
use crate::tools::ToolContext;

fn ok(input: &Path, output: &Path, message: impl Into<String>) -> FileReport {
    FileReport {
        input: input.to_path_buf(),
        output: Some(output.to_path_buf()),
        ok: true,
        message: message.into(),
    }
}

fn failed(input: &Path, error: impl ToString) -> FileReport {
    FileReport {
        input: input.to_path_buf(),
        output: None,
        ok: false,
        message: error.to_string(),
    }
}

/// Chạy `job` cho từng file, báo tiến trình, dừng khi người dùng bấm Dừng; lỗi một file không dừng cả lô.
pub fn for_each(
    paths: &[PathBuf],
    ctx: &mut ToolContext<'_>,
    mut job: impl FnMut(&Path) -> Result<FileReport>,
) -> Vec<FileReport> {
    let total = paths.len();
    let mut reports = Vec::with_capacity(total);
    for (index, path) in paths.iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        (ctx.progress)(index, total);
        let report = job(path).unwrap_or_else(|error| failed(path, error));
        ctx.emit(&report);
        reports.push(report);
    }
    (ctx.progress)(reports.len(), total);
    reports
}

fn require_paths(paths: &[PathBuf]) -> Result<()> {
    if paths.is_empty() {
        return Err(OfficeError::Invalid("Chưa chọn file PDF nào.".into()));
    }
    Ok(())
}

// ------------------------------------------------------------------ gộp

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeArgs {
    pub paths: Vec<PathBuf>,
    /// File kết quả; trống thì đặt cạnh file đầu tiên, tên `<file đầu>-gop.pdf`.
    #[serde(default)]
    pub out: Option<PathBuf>,
}

pub fn merge(args: MergeArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    if args.paths.len() < 2 {
        return Err(OfficeError::Invalid(
            "Cần ít nhất 2 file PDF để gộp.".into(),
        ));
    }
    (ctx.progress)(0, 1);
    let first = &args.paths[0];
    let out = args
        .out
        .clone()
        .unwrap_or_else(|| sibling(first, "-gop", "pdf"));
    let mut merged = doc::merge(&args.paths)?;
    let pages = merged.get_pages().len();
    doc::save(&mut merged, &out)?;
    (ctx.progress)(1, 1);
    Ok(vec![ok(
        first,
        &out,
        format!("Đã gộp {} file thành {pages} trang.", args.paths.len()),
    )])
}

// ------------------------------------------------------------------ tách

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitArgs {
    pub path: PathBuf,
    /// "1-3,5,8-10": mỗi phần một file. Trống: mỗi trang một file.
    #[serde(default)]
    pub ranges: Option<String>,
    /// Thư mục kết quả; trống thì tạo `<tên>-tach` cạnh file.
    #[serde(default)]
    pub out_dir: Option<PathBuf>,
}

pub fn split(args: SplitArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    let source = doc::load(&args.path)?;
    let last = source.get_pages().len() as u32;
    let groups: Vec<Vec<u32>> = match args.ranges.as_deref().map(str::trim) {
        Some(spec) if !spec.is_empty() => doc::parse_groups(spec, last)?,
        _ => (1..=last).map(|p| vec![p]).collect(),
    };
    let stem = args
        .path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let out_dir = match args.out_dir {
        Some(dir) => dir,
        None => {
            let parent = args.path.parent().unwrap_or_else(|| Path::new(""));
            let base = parent.join(format!("{stem}-tach"));
            if base.exists() {
                (1..1000)
                    .map(|n| parent.join(format!("{stem}-tach ({n})")))
                    .find(|p| !p.exists())
                    .unwrap_or(base)
            } else {
                base
            }
        }
    };
    std::fs::create_dir_all(&out_dir).map_err(|e| OfficeError::io(&out_dir, e))?;
    let width = last.to_string().len();
    let total = groups.len();
    let mut reports = Vec::with_capacity(total);
    for (index, group) in groups.iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        (ctx.progress)(index, total);
        let label = match (group.first(), group.last()) {
            (Some(a), Some(b)) if a != b => format!("{a:0width$}-{b:0width$}"),
            (Some(a), _) => format!("{a:0width$}"),
            _ => continue,
        };
        let out = doc::unique_path(&out_dir, &format!("{stem}-trang-{label}"), "pdf");
        let mut part = source.clone();
        let result = doc::keep_pages(&mut part, group).and_then(|()| doc::save(&mut part, &out));
        reports.push(match result {
            Ok(()) => ok(
                &args.path,
                &out,
                format!("Trang {label} ({} trang).", group.len()),
            ),
            Err(error) => failed(&args.path, error),
        });
    }
    (ctx.progress)(reports.len(), total);
    Ok(reports)
}

// ------------------------------------------------------------------ xoay / xoá / trích

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageOp {
    Rotate,
    Delete,
    Extract,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PagesArgs {
    pub paths: Vec<PathBuf>,
    pub op: PageOp,
    /// "1-3,5"; trống = mọi trang (chỉ dùng với xoay).
    #[serde(default)]
    pub pages: String,
    /// Góc xoay thêm theo chiều kim đồng hồ: 90, 180, 270.
    #[serde(default)]
    pub angle: Option<i64>,
}

pub fn pages(args: PagesArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    require_paths(&args.paths)?;
    Ok(for_each(&args.paths, ctx, |path| page_op(path, &args)))
}

fn page_op(path: &Path, args: &PagesArgs) -> Result<FileReport> {
    let mut document = doc::load(path)?;
    let last = document.get_pages().len() as u32;
    let chosen: BTreeSet<u32> = if args.pages.trim().is_empty() {
        if args.op != PageOp::Rotate {
            return Err(OfficeError::Invalid(
                "Hãy nhập trang cần xoá/trích, ví dụ 2 hoặc 3-5.".into(),
            ));
        }
        (1..=last).collect()
    } else {
        doc::parse_pages(&args.pages, last)?
    };
    match args.op {
        PageOp::Rotate => {
            let angle = args.angle.unwrap_or(90).rem_euclid(360);
            if angle % 90 != 0 {
                return Err(OfficeError::Invalid(
                    "Góc xoay phải là 90, 180 hoặc 270.".into(),
                ));
            }
            doc::flatten_inherited(&mut document);
            let ids = document.get_pages();
            for number in &chosen {
                let id = ids[number];
                let geometry = doc::page_geometry(&document, id);
                let page = document.get_dictionary_mut(id).map_err(doc::pdf_err)?;
                page.set("Rotate", (geometry.rotate + angle).rem_euclid(360));
            }
            let out = sibling(path, "-xoay", "pdf");
            doc::save(&mut document, &out)?;
            Ok(ok(
                path,
                &out,
                format!("Đã xoay {} trang thêm {angle}°.", chosen.len()),
            ))
        }
        PageOp::Delete => {
            let keep: Vec<u32> = (1..=last).filter(|p| !chosen.contains(p)).collect();
            if keep.is_empty() {
                return Err(OfficeError::Invalid("Không thể xoá hết mọi trang.".into()));
            }
            doc::keep_pages(&mut document, &keep)?;
            let out = sibling(path, "-xoa-trang", "pdf");
            doc::save(&mut document, &out)?;
            Ok(ok(
                path,
                &out,
                format!("Đã xoá {} trang, còn {} trang.", chosen.len(), keep.len()),
            ))
        }
        PageOp::Extract => {
            // Trích giữ đúng thứ tự người dùng nhập (có thể đảo trang).
            let order: Vec<u32> = doc::parse_groups(&args.pages, last)?
                .into_iter()
                .flatten()
                .collect();
            doc::keep_pages(&mut document, &order)?;
            let out = sibling(path, "-trich", "pdf");
            doc::save(&mut document, &out)?;
            Ok(ok(path, &out, format!("Đã trích {} trang.", order.len())))
        }
    }
}

// ------------------------------------------------------------------ số trang

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NumberFormat {
    /// Trang 1/10
    #[default]
    TrangXY,
    /// Trang 1
    TrangX,
    /// 1/10
    XY,
    /// 1
    X,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NumberArgs {
    pub paths: Vec<PathBuf>,
    #[serde(default = "default_position")]
    pub position: PagePosition,
    #[serde(default)]
    pub format: NumberFormat,
    #[serde(default = "default_number_size")]
    pub font_size: f64,
    /// Không đánh số `skip_first` trang đầu (bìa); số bắt đầu ở trang kế tiếp.
    #[serde(default)]
    pub skip_first: u32,
    /// Số của trang đầu được đánh.
    #[serde(default = "default_start")]
    pub start_at: u32,
}

fn default_position() -> PagePosition {
    PagePosition::BottomCenter
}

fn default_number_size() -> f64 {
    11.0
}

fn default_start() -> u32 {
    1
}

/// Chữ số trang (chỉ ký tự ASCII, vẽ được bằng Helvetica chuẩn không cần nhúng font).
pub fn number_label(format: NumberFormat, n: u32, total: u32) -> String {
    match format {
        NumberFormat::TrangXY => format!("Trang {n}/{total}"),
        NumberFormat::TrangX => format!("Trang {n}"),
        NumberFormat::XY => format!("{n}/{total}"),
        NumberFormat::X => n.to_string(),
    }
}

pub fn number(args: NumberArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    require_paths(&args.paths)?;
    Ok(for_each(&args.paths, ctx, |path| number_one(path, &args)))
}

fn number_one(path: &Path, args: &NumberArgs) -> Result<FileReport> {
    let mut document = doc::load(path)?;
    doc::flatten_inherited(&mut document);
    let pages: Vec<ObjectId> = document.get_pages().into_values().collect();
    let skip = args.skip_first as usize;
    if skip >= pages.len() {
        return Err(OfficeError::Invalid(
            "Số trang bỏ qua lớn hơn số trang của file.".into(),
        ));
    }
    let numbered = (pages.len() - skip) as u32;
    let total = args.start_at + numbered - 1;
    let font = helvetica(&mut document, false);
    let size = args.font_size.clamp(6.0, 48.0);
    for (index, page_id) in pages.iter().enumerate().skip(skip) {
        let n = args.start_at + (index - skip) as u32;
        let label = number_label(args.format, n, total);
        let text_width = helvetica_width(&label) * size / 1000.0;
        let geometry = doc::page_geometry(&document, *page_id);
        let (vw, vh) = geometry.visual_size();
        let margin = 36.0_f64.min(vw * 0.08);
        let x = match args.position {
            PagePosition::TopLeft | PagePosition::BottomLeft => margin,
            PagePosition::TopCenter | PagePosition::BottomCenter => (vw - text_width) / 2.0,
            PagePosition::TopRight | PagePosition::BottomRight => vw - margin - text_width,
        };
        let y = if args.position.is_header() {
            vh - 28.0 - size * 0.75
        } else {
            24.0
        };
        let m = geometry.visual_matrix();
        let content = format!(
            "q {} {} {} {} {} {} cm BT /MxNum {} Tf 0 g {} {} Td {} Tj ET Q\n",
            f(m[0]),
            f(m[1]),
            f(m[2]),
            f(m[3]),
            f(m[4]),
            f(m[5]),
            f(size),
            f(x),
            f(y),
            pdf_literal(&label)
        );
        doc::overlay(
            &mut document,
            *page_id,
            &[("MxNum", font)],
            &[],
            content.into_bytes(),
        )?;
    }
    let out = sibling(path, "-so-trang", "pdf");
    doc::save(&mut document, &out)?;
    Ok(ok(
        path,
        &out,
        format!(
            "Đã đánh số {numbered} trang (từ {} đến {total}).",
            args.start_at
        ),
    ))
}

// ------------------------------------------------------------------ nén

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CompressLevel {
    /// Chỉ tối ưu cấu trúc và nén luồng, ảnh giữ nguyên.
    Light,
    /// Ảnh tối đa 2000 px cạnh dài, JPEG 75 (đọc màn hình và in thường đều ổn).
    #[default]
    Medium,
    /// Ảnh tối đa 1400 px, JPEG 60 (gửi email/Zalo).
    Strong,
}

impl CompressLevel {
    fn image_limits(self) -> Option<(u32, u8)> {
        match self {
            CompressLevel::Light => None,
            CompressLevel::Medium => Some((2000, 75)),
            CompressLevel::Strong => Some((1400, 60)),
        }
    }

    fn ghostscript_preset(self) -> &'static str {
        match self {
            CompressLevel::Light => "/printer",
            CompressLevel::Medium => "/ebook",
            CompressLevel::Strong => "/screen",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressArgs {
    pub paths: Vec<PathBuf>,
    #[serde(default)]
    pub level: CompressLevel,
    /// Thử thêm Ghostscript (nếu có) và lấy kết quả nhỏ hơn.
    #[serde(default)]
    pub use_ghostscript: bool,
}

pub fn compress(args: CompressArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    require_paths(&args.paths)?;
    let gs = if args.use_ghostscript {
        engine::find_ghostscript()
    } else {
        None
    };
    Ok(for_each(&args.paths, ctx, |path| {
        compress_one(path, &args, gs.as_deref())
    }))
}

fn compress_one(path: &Path, args: &CompressArgs, gs: Option<&Path>) -> Result<FileReport> {
    let original = std::fs::read(path).map_err(|e| OfficeError::io(path, e))?;
    let mut document = doc::load(path)?;
    let images = match args.level.image_limits() {
        Some((edge, quality)) => shrink_images(&mut document, edge, quality),
        None => 0,
    };
    document.compress();
    document.delete_zero_length_streams();
    document.prune_objects();
    let mut best = doc::to_bytes(&mut document)?;
    let mut method = "Workbee";
    if let Some(gs) = gs {
        if let Ok(bytes) = ghostscript_compress(gs, path, args.level) {
            if bytes.len() < best.len() {
                best = bytes;
                method = "bộ nén PDF mạnh";
            }
        }
    }
    let before = original.len() as u64;
    let after = best.len() as u64;
    if after >= before {
        return Ok(FileReport {
            input: path.to_path_buf(),
            output: None,
            ok: true,
            message: format!(
                "File đã gọn ({}), nén thêm không nhỏ hơn.",
                human_size(before)
            ),
        });
    }
    let out = sibling(path, "-nen", "pdf");
    crate::output::atomic_write(&out, &best)?;
    let saved = 100.0 * (before - after) as f64 / before as f64;
    let mut message = format!(
        "{} → {} (giảm {saved:.0}%, {method})",
        human_size(before),
        human_size(after)
    );
    if images > 0 && method == "Workbee" {
        message.push_str(&format!(", thu nhỏ {images} ảnh"));
    }
    message.push('.');
    Ok(ok(path, &out, message))
}

fn ghostscript_compress(gs: &Path, path: &Path, level: CompressLevel) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir().map_err(|e| OfficeError::io(std::env::temp_dir(), e))?;
    let out = dir.path().join("out.pdf");
    let mut command = engine::hidden_command(gs);
    command
        .arg("-sDEVICE=pdfwrite")
        .arg("-dCompatibilityLevel=1.5")
        .arg(format!("-dPDFSETTINGS={}", level.ghostscript_preset()))
        .args(["-dNOPAUSE", "-dBATCH", "-dQUIET", "-dSAFER"])
        .arg(format!("-sOutputFile={}", out.display()))
        .arg(path);
    let output = engine::run_with_timeout(command, Duration::from_secs(600), "bộ nén PDF mạnh")?;
    if !output.status.success() {
        return Err(OfficeError::Invalid(format!(
            "Bộ nén PDF mạnh báo lỗi: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    std::fs::read(&out).map_err(|e| OfficeError::io(&out, e))
}

/// Thu nhỏ và nén lại ảnh lớn bằng JPEG; trả số ảnh đã thay. Ảnh không giải mã chắc chắn được
/// (CMYK, có Decode, nhiều bộ lọc, bit khác 8) được giữ nguyên.
fn shrink_images(document: &mut Document, max_edge: u32, quality: u8) -> usize {
    let ids: Vec<ObjectId> = document
        .objects
        .iter()
        .filter(|(_, o)| {
            o.as_stream().is_ok_and(|s| {
                s.dict
                    .get(b"Subtype")
                    .and_then(Object::as_name)
                    .is_ok_and(|n| n == b"Image")
            })
        })
        .map(|(id, _)| *id)
        .collect();
    let mut replaced = 0;
    for id in ids {
        let Ok(Object::Stream(stream)) = document.get_object(id) else {
            continue;
        };
        let Some(new_jpeg) = reencode_image(document, stream, max_edge, quality) else {
            continue;
        };
        if let Ok(Object::Stream(stream)) = document.get_object_mut(id) {
            if new_jpeg.data.len() * 10 >= stream.content.len() * 9 {
                continue;
            }
            stream.dict.set("Filter", "DCTDecode");
            stream.dict.remove(b"DecodeParms");
            stream.dict.set("Width", i64::from(new_jpeg.width));
            stream.dict.set("Height", i64::from(new_jpeg.height));
            stream.dict.set("BitsPerComponent", 8);
            stream.dict.set(
                "ColorSpace",
                if new_jpeg.gray {
                    "DeviceGray"
                } else {
                    "DeviceRGB"
                },
            );
            stream.set_content(new_jpeg.data);
            stream.allows_compression = false;
            replaced += 1;
        }
    }
    replaced
}

struct Jpeg {
    data: Vec<u8>,
    width: u32,
    height: u32,
    gray: bool,
}

fn reencode_image(
    document: &Document,
    stream: &lopdf::Stream,
    max_edge: u32,
    quality: u8,
) -> Option<Jpeg> {
    let dict = &stream.dict;
    if dict.has(b"Decode")
        || dict
            .get(b"ImageMask")
            .and_then(Object::as_bool)
            .unwrap_or(false)
    {
        return None;
    }
    let color = dict
        .get(b"ColorSpace")
        .ok()
        .and_then(|o| document.dereference(o).ok())
        .and_then(|(_, o)| o.as_name().ok().map(<[u8]>::to_vec))?;
    let gray = match color.as_slice() {
        b"DeviceRGB" => false,
        b"DeviceGray" => true,
        _ => return None,
    };
    let filters = stream.filters().ok()?;
    let image = match filters.as_slice() {
        [b"DCTDecode"] => {
            image::load_from_memory_with_format(&stream.content, image::ImageFormat::Jpeg).ok()?
        }
        [b"FlateDecode"] => {
            if dict
                .get(b"BitsPerComponent")
                .and_then(Object::as_i64)
                .ok()?
                != 8
            {
                return None;
            }
            if dict.get(b"DecodeParms").is_ok() {
                return None;
            }
            let width = u32::try_from(dict.get(b"Width").and_then(Object::as_i64).ok()?).ok()?;
            let height = u32::try_from(dict.get(b"Height").and_then(Object::as_i64).ok()?).ok()?;
            let raw = stream.decompressed_content().ok()?;
            if gray {
                image::DynamicImage::ImageLuma8(image::GrayImage::from_raw(width, height, raw)?)
            } else {
                image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(width, height, raw)?)
            }
        }
        _ => return None,
    };
    // Ảnh nhỏ (biểu tượng, logo) giữ nguyên: lợi không đáng kể, dễ mờ.
    if image.width().max(image.height()) < 300 {
        return None;
    }
    let image = if image.width().max(image.height()) > max_edge {
        image.resize(max_edge, max_edge, image::imageops::FilterType::Lanczos3)
    } else {
        image
    };
    let image = if gray {
        image::DynamicImage::ImageLuma8(image.to_luma8())
    } else {
        image::DynamicImage::ImageRgb8(image.to_rgb8())
    };
    let mut data = Vec::new();
    let encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut data), quality);
    image.write_with_encoder(encoder).ok()?;
    Some(Jpeg {
        data,
        width: image.width(),
        height: image.height(),
        gray,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::doc::tests::{page_texts, sample};
    use lopdf::{dictionary, Stream};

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

    fn write_sample(dir: &Path, name: &str, pages: u32) -> PathBuf {
        let path = dir.join(name);
        doc::save(&mut sample(pages), &path).unwrap();
        path
    }

    #[test]
    fn split_by_ranges_and_per_page() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_sample(dir.path(), "a.pdf", 5);
        let reports = ctx_run(|c| {
            split(
                SplitArgs {
                    path: path.clone(),
                    ranges: Some("1-2,5".into()),
                    out_dir: None,
                },
                c,
            )
        })
        .unwrap();
        assert_eq!(reports.len(), 2);
        let first = Document::load(reports[0].output.as_ref().unwrap()).unwrap();
        assert_eq!(first.get_pages().len(), 2);
        assert!(reports[1]
            .output
            .as_ref()
            .unwrap()
            .ends_with("a-tach/a-trang-5.pdf"));
        let per_page = ctx_run(|c| {
            split(
                SplitArgs {
                    path,
                    ranges: None,
                    out_dir: None,
                },
                c,
            )
        })
        .unwrap();
        assert_eq!(per_page.len(), 5);
    }

    #[test]
    fn rotate_delete_extract() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_sample(dir.path(), "a.pdf", 4);
        let run = |op, pages: &str| {
            let r = ctx_run(|c| pages_args(c, &path, op, pages)).unwrap();
            assert!(r[0].ok, "{}", r[0].message);
            Document::load(r[0].output.as_ref().unwrap()).unwrap()
        };
        let rotated = run(PageOp::Rotate, "2");
        let id = rotated.get_pages()[&2];
        assert_eq!(
            rotated
                .get_dictionary(id)
                .unwrap()
                .get(b"Rotate")
                .unwrap()
                .as_i64()
                .unwrap(),
            90
        );
        let deleted = run(PageOp::Delete, "2-3");
        assert_eq!(page_texts(&deleted).len(), 2);
        assert!(page_texts(&deleted)[1].contains("Page 4"));
        let extracted = run(PageOp::Extract, "4,1");
        let texts = page_texts(&extracted);
        assert!(texts[0].contains("Page 4") && texts[1].contains("Page 1"));
    }

    fn pages_args(
        c: &mut ToolContext<'_>,
        path: &Path,
        op: PageOp,
        pages: &str,
    ) -> Result<Vec<FileReport>> {
        super::pages(
            PagesArgs {
                paths: vec![path.to_path_buf()],
                op,
                pages: pages.into(),
                angle: Some(90),
            },
            c,
        )
    }

    #[test]
    fn numbering_skips_cover_and_writes_labels() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_sample(dir.path(), "a.pdf", 3);
        let reports = ctx_run(|c| {
            number(
                NumberArgs {
                    paths: vec![path],
                    position: PagePosition::BottomRight,
                    format: NumberFormat::TrangXY,
                    font_size: 11.0,
                    skip_first: 1,
                    start_at: 1,
                },
                c,
            )
        })
        .unwrap();
        assert!(reports[0].ok, "{}", reports[0].message);
        let out = Document::load(reports[0].output.as_ref().unwrap()).unwrap();
        let texts = page_texts(&out);
        assert!(!texts[0].contains("Trang"));
        assert!(texts[1].contains("(Trang 1/2)"));
        assert!(texts[2].contains("(Trang 2/2)"));
    }

    #[test]
    fn labels_by_format() {
        assert_eq!(number_label(NumberFormat::TrangXY, 3, 9), "Trang 3/9");
        assert_eq!(number_label(NumberFormat::X, 3, 9), "3");
    }

    #[test]
    fn compress_shrinks_a_large_raw_image() {
        let dir = tempfile::tempdir().unwrap();
        let mut document = sample(1);
        let (w, h) = (1600u32, 1200u32);
        let raw: Vec<u8> = (0..w * h)
            .flat_map(|i| [(i % 251) as u8, (i / 7 % 253) as u8, 90])
            .collect();
        let mut stream = Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
            raw,
        );
        stream.compress().unwrap();
        document.add_object(stream);
        let path = dir.path().join("img.pdf");
        doc::save(&mut document, &path).unwrap();
        let reports = ctx_run(|c| {
            compress(
                CompressArgs {
                    paths: vec![path.clone()],
                    level: CompressLevel::Strong,
                    use_ghostscript: false,
                },
                c,
            )
        })
        .unwrap();
        assert!(reports[0].ok, "{}", reports[0].message);
        let out = reports[0].output.clone().expect(&reports[0].message);
        assert!(std::fs::metadata(&out).unwrap().len() < std::fs::metadata(&path).unwrap().len());
        assert!(
            reports[0].message.contains("thu nhỏ 1 ảnh"),
            "{}",
            reports[0].message
        );
    }

    #[test]
    fn merge_needs_two_files() {
        let error = ctx_run(|c| {
            merge(
                MergeArgs {
                    paths: vec![PathBuf::from("a.pdf")],
                    out: None,
                },
                c,
            )
        })
        .unwrap_err();
        assert!(error.to_string().contains("ít nhất 2"));
    }
}
