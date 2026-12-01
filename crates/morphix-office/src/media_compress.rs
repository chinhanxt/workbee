//! `media_compress`: nén ảnh nhúng trong Word/Excel/PowerPoint (thư mục `*/media/` của gói OOXML)
//! để file nhẹ, gửi email/Zalo được. Ảnh quá lớn được thu nhỏ theo cạnh dài; JPEG nén lại; PNG
//! không trong suốt và nặng chuyển sang JPEG (đổi tên part và mọi liên kết tới nó); PNG có nền
//! trong suốt giữ PNG. Chỉ thay ảnh khi bản mới nhỏ hơn bản cũ.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView};
use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::package::{resolve_target, Package};
use crate::task::OutputMode;
use crate::tools::ToolContext;
use crate::xml::Node;

/// Gói Office nhận nén ảnh.
pub const OFFICE_EXTENSIONS: &[&str] = &[
    "docx", "docm", "dotx", "dotm", "xlsx", "xlsm", "xltx", "xltm", "pptx", "pptm", "ppsx", "potx",
];

/// PNG đục từ cỡ này trở lên mới đáng đổi sang JPEG (ảnh nhỏ thường là sơ đồ/biểu tượng, JPEG làm nhoè nét).
const PNG_TO_JPEG_MIN_BYTES: usize = 200 * 1024;

fn default_max_pixels() -> u32 {
    1920
}

fn default_quality() -> u8 {
    80
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressArgs {
    pub paths: Vec<PathBuf>,
    /// Cạnh dài tối đa của ảnh (điểm ảnh).
    #[serde(default = "default_max_pixels")]
    pub max_pixels: u32,
    /// Chất lượng JPEG (1–100).
    #[serde(default = "default_quality")]
    pub quality: u8,
    #[serde(default)]
    pub output: OutputMode,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompressItem {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    pub ok: bool,
    pub message: String,
    /// Dung lượng file trước/sau (byte).
    pub before: u64,
    pub after: u64,
    /// Số ảnh đã thay.
    pub images: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompressResult {
    pub files: Vec<CompressItem>,
    pub total_before: u64,
    pub total_after: u64,
}

pub fn run(args: CompressArgs, ctx: &mut ToolContext<'_>) -> Result<CompressResult> {
    if args.paths.is_empty() {
        return Err(OfficeError::Invalid("Chưa chọn file nào.".into()));
    }
    let total = args.paths.len();
    let mut files = Vec::new();
    for (i, path) in args.paths.iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        (ctx.progress)(i, total);
        let before = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let item = match compress_file(path, &args) {
            Ok(item) => item,
            Err(e) => CompressItem {
                input: path.clone(),
                output: None,
                ok: false,
                message: e.to_string(),
                before,
                after: before,
                images: 0,
            },
        };
        files.push(item);
    }
    (ctx.progress)(total, total);
    let total_before = files.iter().map(|f| f.before).sum();
    let total_after = files.iter().map(|f| f.after).sum();
    Ok(CompressResult {
        files,
        total_before,
        total_after,
    })
}

/// Dung lượng dễ đọc: `1,2 MB`, `350 KB`.
pub fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0).replace('.', ",")
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

fn compress_file(path: &Path, args: &CompressArgs) -> Result<CompressItem> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !OFFICE_EXTENSIONS.contains(&ext.as_str()) {
        return Err(OfficeError::Invalid(format!(
            "{} không phải file Word/Excel/PowerPoint (.docx, .xlsx, .pptx...).",
            path.file_name().unwrap_or_default().to_string_lossy()
        )));
    }
    let before = std::fs::metadata(path)
        .map_err(|e| OfficeError::io(path, e))?
        .len();
    let mut pkg = Package::open(path)?;
    let replaced = compress_package(
        &mut pkg,
        args.max_pixels.max(16),
        args.quality.clamp(1, 100),
    )?;
    if replaced == 0 {
        return Ok(CompressItem {
            input: path.to_path_buf(),
            output: None,
            ok: true,
            message: "Không có ảnh nào nén nhỏ hơn được.".into(),
            before,
            after: before,
            images: 0,
        });
    }
    let target = match args.output {
        OutputMode::Overwrite => path.to_path_buf(),
        OutputMode::NewFile => crate::output::new_file_path(path, &ext),
    };
    pkg.save_to(&target)?;
    let after = std::fs::metadata(&target)
        .map_err(|e| OfficeError::io(&target, e))?
        .len();
    Ok(CompressItem {
        input: path.to_path_buf(),
        output: Some(target),
        ok: true,
        message: format!(
            "Nén {replaced} ảnh: {} → {} (giảm {}%).",
            human_size(before),
            human_size(after),
            (after * 100)
                .checked_div(before)
                .map_or(0, |p| 100 - p.min(100))
        ),
        before,
        after,
        images: replaced,
    })
}

/// Ảnh có điểm ảnh nào trong suốt thật không (kênh alpha < 255).
fn has_transparency(img: &DynamicImage) -> bool {
    img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p.0[3] < 255)
}

fn encode_jpeg(img: &DynamicImage, quality: u8) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    let rgb = img.to_rgb8();
    JpegEncoder::new_with_quality(&mut buf, quality)
        .encode_image(&rgb)
        .ok()?;
    Some(buf)
}

fn encode_png(img: &DynamicImage) -> Option<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    let encoder =
        PngEncoder::new_with_quality(&mut buf, CompressionType::Best, PngFilter::Adaptive);
    img.write_with_encoder(encoder).ok()?;
    Some(buf.into_inner())
}

/// Nén mọi ảnh trong gói; trả số ảnh đã thay.
pub fn compress_package(pkg: &mut Package, max_pixels: u32, quality: u8) -> Result<usize> {
    let media: Vec<String> = pkg
        .part_names()
        .filter(|n| n.contains("/media/"))
        .filter(|n| {
            let ext = n
                .rsplit_once('.')
                .map(|(_, e)| e.to_ascii_lowercase())
                .unwrap_or_default();
            matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "jpe" | "bmp" | "tif" | "tiff"
            )
        })
        .map(str::to_string)
        .collect();
    let mut replaced = 0usize;
    for name in media {
        let Some(bytes) = pkg.get(&name).map(<[u8]>::to_vec) else {
            continue;
        };
        let Ok(img) = image::load_from_memory(&bytes) else {
            continue;
        };
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        let (w, h) = img.dimensions();
        let resized = w.max(h) > max_pixels;
        let img = if resized {
            img.resize(max_pixels, max_pixels, FilterType::CatmullRom)
        } else {
            img
        };
        let transparent = has_transparency(&img);
        let is_jpeg = matches!(ext.as_str(), "jpg" | "jpeg" | "jpe");
        let is_png = ext == "png";
        // Định dạng đích: giữ trong suốt bằng PNG; ảnh đục chuyển JPEG trừ PNG nhỏ không thu nhỏ.
        let to_jpeg = !transparent && (is_jpeg || !is_png || bytes.len() >= PNG_TO_JPEG_MIN_BYTES);
        let candidate = if to_jpeg {
            encode_jpeg(&img, quality)
        } else {
            encode_png(&img)
        };
        let Some(candidate) = candidate else {
            continue;
        };
        if candidate.len() >= bytes.len() {
            continue;
        }
        let new_ext = if to_jpeg { "jpeg" } else { "png" };
        let same_family = (to_jpeg && is_jpeg) || (!to_jpeg && is_png);
        if same_family {
            pkg.set(&name, candidate);
        } else {
            let new_name = free_part_name(pkg, &name, new_ext);
            pkg.set(&new_name, candidate);
            pkg.remove(&name);
            retarget_part(pkg, &name, &new_name, new_ext)?;
        }
        replaced += 1;
    }
    Ok(replaced)
}

fn free_part_name(pkg: &Package, old: &str, ext: &str) -> String {
    let base = old.rsplit_once('.').map_or(old, |(b, _)| b);
    let first = format!("{base}.{ext}");
    if !pkg.has(&first) {
        return first;
    }
    (1..)
        .map(|n| format!("{base}_{n}.{ext}"))
        .find(|c| !pkg.has(c))
        .expect("luôn có tên trống")
}

fn content_type_for(ext: &str) -> &'static str {
    if ext == "png" {
        "image/png"
    } else {
        "image/jpeg"
    }
}

/// Sửa mọi quan hệ trỏ tới part `old` sang `new`, và khai báo kiểu nội dung cho đuôi mới.
fn retarget_part(pkg: &mut Package, old: &str, new: &str, ext: &str) -> Result<()> {
    let new_file = new.rsplit('/').next().unwrap_or(new).to_string();
    let rels: Vec<String> = pkg
        .part_names()
        .filter(|n| n.ends_with(".rels"))
        .map(str::to_string)
        .collect();
    for rels_part in rels {
        // `word/_rels/document.xml.rels` → thư mục gốc của part nguồn là `word`.
        let source_dir = rels_part
            .rsplit_once("/_rels/")
            .map_or("", |(dir, _)| dir)
            .to_string();
        let source_dir = if rels_part.starts_with("_rels/") {
            String::new()
        } else {
            source_dir
        };
        let mut doc = pkg.xml(&rels_part)?;
        let mut touched = false;
        for rel in doc
            .root
            .elements_mut()
            .filter(|e| e.local() == "Relationship")
        {
            if rel.attr("TargetMode") == Some("External") {
                continue;
            }
            let Some(target) = rel.attr("Target").map(str::to_string) else {
                continue;
            };
            if resolve_target(&source_dir, &target) == old {
                let new_target = match target.rsplit_once('/') {
                    Some((dir, _)) => format!("{dir}/{new_file}"),
                    None => new_file.clone(),
                };
                rel.set_attr("Target", new_target);
                touched = true;
            }
        }
        if touched {
            pkg.set_xml(&rels_part, &doc);
        }
    }
    pkg.edit_xml("[Content_Types].xml", |doc| {
        let old_name = format!("/{old}");
        let mut has_default = false;
        for e in doc.root.elements_mut() {
            if e.local() == "Override"
                && e.attr("PartName")
                    .is_some_and(|p| p.eq_ignore_ascii_case(&old_name))
            {
                e.set_attr("PartName", format!("/{new}"));
                e.set_attr("ContentType", content_type_for(ext));
            }
            if e.local() == "Default"
                && e.attr("Extension")
                    .is_some_and(|x| x.eq_ignore_ascii_case(ext))
            {
                has_default = true;
            }
        }
        if !has_default {
            let name = doc.root.sibling_name("Default");
            let default = crate::xml::Element::new(name)
                .with_attr("Extension", ext)
                .with_attr("ContentType", content_type_for(ext));
            // WHY đầu danh sách: theo schema, mọi Default đứng trước Override.
            let at = doc
                .root
                .children
                .iter()
                .position(|n| matches!(n, Node::Element(e) if e.local() == "Override"))
                .unwrap_or(doc.root.children.len());
            doc.root.children.insert(at, Node::Element(default));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};
    use std::io::Write;

    fn noisy_rgb(w: u32, h: u32) -> DynamicImage {
        let mut seed: u32 = 7;
        DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            Rgb([(x % 256) as u8, (y % 256) as u8, (seed >> 16) as u8 % 64])
        }))
    }

    fn package_with(images: &[(&str, Vec<u8>)]) -> Package {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opt = zip::write::SimpleFileOptions::default();
        zip.start_file("[Content_Types].xml", opt).unwrap();
        zip.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="png" ContentType="image/png"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#).unwrap();
        let mut rels = String::from(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        );
        for (i, (name, data)) in images.iter().enumerate() {
            zip.start_file(format!("word/media/{name}"), opt).unwrap();
            zip.write_all(data).unwrap();
            rels.push_str(&format!(
                r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{name}"/>"#
            ));
        }
        rels.push_str("</Relationships>");
        zip.start_file("word/_rels/document.xml.rels", opt).unwrap();
        zip.write_all(rels.as_bytes()).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        Package::from_bytes(&bytes, Path::new("t.docx")).unwrap()
    }

    #[test]
    fn large_opaque_png_becomes_smaller_jpeg_and_links_follow() {
        let png = encode_png(&noisy_rgb(2600, 1400)).unwrap();
        let mut pkg = package_with(&[("image1.png", png.clone())]);
        assert_eq!(compress_package(&mut pkg, 1920, 80).unwrap(), 1);
        assert!(!pkg.has("word/media/image1.png"));
        let jpeg = pkg.get("word/media/image1.jpeg").unwrap();
        assert!(jpeg.len() < png.len());
        let img = image::load_from_memory(jpeg).unwrap();
        assert_eq!(img.dimensions().0, 1920);
        let rels = pkg.relationships("word/document.xml").unwrap();
        assert_eq!(rels[0].target, "word/media/image1.jpeg");
        assert_eq!(
            pkg.content_type("word/media/image1.jpeg")
                .unwrap()
                .as_deref(),
            Some("image/jpeg")
        );
    }

    #[test]
    fn transparent_png_stays_png() {
        let rgba = DynamicImage::ImageRgba8(RgbaImage::from_fn(3000, 300, |x, _| {
            Rgba([200, 10, (x % 255) as u8, (x % 2 * 255) as u8])
        }));
        let mut raw = Cursor::new(Vec::new());
        rgba.write_to(&mut raw, image::ImageFormat::Png).unwrap();
        let mut pkg = package_with(&[("logo.png", raw.into_inner())]);
        compress_package(&mut pkg, 1000, 80).unwrap();
        let out = pkg.get("word/media/logo.png").expect("vẫn là PNG");
        let img = image::load_from_memory(out).unwrap();
        assert_eq!(img.dimensions().0, 1000);
        assert!(img.color().has_alpha());
    }

    #[test]
    fn small_images_that_cannot_shrink_are_left_alone() {
        let tiny = encode_png(&DynamicImage::ImageRgb8(RgbImage::from_pixel(
            8,
            8,
            Rgb([1, 2, 3]),
        )))
        .unwrap();
        let mut pkg = package_with(&[("icon.png", tiny.clone())]);
        assert_eq!(compress_package(&mut pkg, 1920, 80).unwrap(), 0);
        assert_eq!(pkg.get("word/media/icon.png").unwrap(), tiny.as_slice());
    }
}
