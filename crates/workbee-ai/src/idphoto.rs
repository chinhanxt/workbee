//! Ảnh thẻ: tách người khỏi nền (MODNet), dò khuôn mặt (YuNet), đổi nền, cắt đúng cỡ 3×4 / 4×6 ở 300 DPI
//! và xếp tờ in 10×15 cm. Hai model nhỏ chạy ngay trong app bằng tract (Rust thuần), không cần bộ máy ngoài.

use std::path::{Path, PathBuf};

use image::{imageops, GrayImage, ImageBuffer, Luma, Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use tract_onnx::prelude::*;
use workbee_office::error::{OfficeError, Result};
use workbee_office::output::atomic_write;
use workbee_office::pdf::doc::sibling;
use workbee_office::task::FileReport;
use workbee_office::tools::ToolContext;

use crate::catalog::{Pack, PackId};
use crate::{media, store};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
pub enum IdSize {
    #[default]
    #[serde(rename = "3x4")]
    S3x4,
    #[serde(rename = "4x6")]
    S4x6,
    #[serde(rename = "2x3")]
    S2x3,
    /// Giữ khung ảnh gốc, chỉ đổi nền.
    #[serde(rename = "keep")]
    Keep,
}

impl IdSize {
    /// Kích thước (mm) rộng × cao.
    fn mm(self) -> Option<(f32, f32)> {
        match self {
            IdSize::S3x4 => Some((30.0, 40.0)),
            IdSize::S4x6 => Some((40.0, 60.0)),
            IdSize::S2x3 => Some((20.0, 30.0)),
            IdSize::Keep => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            IdSize::S3x4 => "3x4",
            IdSize::S4x6 => "4x6",
            IdSize::S2x3 => "2x3",
            IdSize::Keep => "doi-nen",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    #[default]
    White,
    /// Xanh dương nhạt kiểu ảnh hồ sơ, căn cước.
    Blue,
    Gray,
}

impl Backdrop {
    fn rgb(self) -> [u8; 3] {
        match self {
            Backdrop::White => [255, 255, 255],
            Backdrop::Blue => [64, 140, 220],
            Backdrop::Gray => [222, 224, 228],
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdArgs {
    pub files: Vec<PathBuf>,
    #[serde(default)]
    pub size: IdSize,
    #[serde(default)]
    pub background: Backdrop,
    /// Kèm tờ in 10×15 cm xếp nhiều ảnh (mang ra tiệm in ảnh).
    #[serde(default)]
    pub sheet: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdReply {
    pub reports: Vec<FileReport>,
    /// Ảnh đầu tiên (data URL JPEG) để xem trước.
    pub preview: Option<String>,
}

const DPI: f32 = 300.0;
/// Đầu (đỉnh tóc → cằm) chiếm bấy nhiêu chiều cao ảnh; khoảng trống trên đỉnh đầu.
const HEAD_SHARE: f32 = 0.60;
const TOP_GAP: f32 = 0.10;

fn invalid(msg: impl Into<String>) -> OfficeError {
    OfficeError::Invalid(msg.into())
}

fn tract_err(e: impl std::fmt::Display) -> OfficeError {
    invalid(format!("Không chạy được model ảnh thẻ: {e}"))
}

fn px(mm: f32) -> u32 {
    (mm / 25.4 * DPI).round() as u32
}

/// Hai model đã nạp (chưa tối ưu: mỗi ảnh có kích thước riêng).
struct Models {
    matte: InferenceModel,
    face: std::sync::Arc<TypedRunnableModel>,
}

fn load_models() -> Result<Models> {
    let pack = Pack::get(PackId::Photo);
    if !store::pack_installed(PackId::Photo) {
        return Err(invalid("Chưa có Gói ảnh thẻ. Vào Cài đặt › Gói AI để tải."));
    }
    let onnx = tract_onnx::onnx();
    let matte_path = store::model_path(&pack.models[0]);
    let mut proto = onnx.proto_model_for_path(&matte_path).map_err(tract_err)?;
    // WHY: tract chưa hiểu "pytorch_half_pixel"; chỉ khác "half_pixel" khi chiều ra = 1 điểm ảnh,
    // điều không xảy ra ở mạng này (ảnh vào ≥ 32 điểm, giảm tối đa 32 lần).
    if let Some(graph) = proto.graph.as_mut() {
        for node in graph.node.iter_mut().filter(|n| n.op_type == "Resize") {
            for attr in node.attribute.iter_mut().filter(|a| a.name == "coordinate_transformation_mode") {
                if attr.s == b"pytorch_half_pixel" {
                    attr.s = b"half_pixel".to_vec();
                }
            }
        }
    }
    let matte = onnx.model_for_proto_model(&proto).map_err(tract_err)?;
    let face = onnx
        .model_for_path(store::model_path(&pack.models[1]))
        .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, FACE_SIDE as usize, FACE_SIDE as usize]).into()))
        .and_then(|m| m.into_optimized())
        .and_then(|m| m.into_runnable())
        .map_err(tract_err)?;
    Ok(Models { matte, face })
}

/// Độ phủ người (0..1) cho từng điểm ảnh gốc.
fn matte(model: &InferenceModel, img: &RgbImage) -> Result<GrayImage> {
    let (w, h) = img.dimensions();
    let s = 512.0 / w.max(h) as f32;
    let side = |v: u32| ((((v as f32 * s) / 32.0).round() as u32) * 32).max(32);
    let (nw, nh) = (side(w), side(h));
    let small = imageops::resize(img, nw, nh, imageops::FilterType::Triangle);
    let plan = model
        .clone()
        .with_input_fact(0, f32::fact([1, 3, nh as usize, nw as usize]).into())
        .and_then(|m| m.into_optimized())
        .and_then(|m| m.into_runnable())
        .map_err(tract_err)?;
    let input: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, nh as usize, nw as usize), |(_, c, y, x)| {
        small.get_pixel(x as u32, y as u32)[c] as f32 / 127.5 - 1.0
    })
    .into();
    let out = plan.run(tvec!(input.into())).map_err(tract_err)?;
    let a = out[0].to_plain_array_view::<f32>().map_err(tract_err)?;
    let mask = GrayImage::from_fn(nw, nh, |x, y| Luma([(a[[0, 0, y as usize, x as usize]] * 255.0).clamp(0.0, 255.0) as u8]));
    Ok(imageops::resize(&mask, w, h, imageops::FilterType::Triangle))
}

const FACE_SIDE: u32 = 640;

#[derive(Debug, Clone, Copy)]
struct Face {
    score: f32,
    /// x, y, rộng, cao (toạ độ ảnh gốc).
    bbox: [f32; 4],
}

/// Khuôn mặt rõ nhất (YuNet: ảnh BGR 0..255, đệm vuông 640; đầu ra theo bước 8/16/32).
fn find_face(plan: &std::sync::Arc<TypedRunnableModel>, img: &RgbImage) -> Result<Option<Face>> {
    let (w, h) = img.dimensions();
    let s = FACE_SIDE as f32 / w.max(h) as f32;
    let (nw, nh) = (((w as f32 * s) as u32).clamp(1, FACE_SIDE), ((h as f32 * s) as u32).clamp(1, FACE_SIDE));
    let small = imageops::resize(img, nw, nh, imageops::FilterType::Triangle);
    let n = FACE_SIDE as usize;
    let input: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, n, n), |(_, c, y, x)| {
        if x as u32 >= nw || y as u32 >= nh {
            0.0
        } else {
            small.get_pixel(x as u32, y as u32)[2 - c] as f32
        }
    })
    .into();
    let out = plan.run(tvec!(input.into())).map_err(tract_err)?;
    // Thứ tự đầu ra của model: cls_8,16,32, obj_8,16,32, bbox_8,16,32, kps_8,16,32.
    let flat = |i: usize| -> Result<Vec<f32>> { Ok(out[i].to_plain_array_view::<f32>().map_err(tract_err)?.iter().copied().collect()) };
    let mut best: Option<Face> = None;
    for (k, stride) in [8u32, 16, 32].into_iter().enumerate() {
        let (cls, obj, bbox) = (flat(k)?, flat(3 + k)?, flat(6 + k)?);
        let cols = FACE_SIDE / stride;
        for idx in 0..cls.len().min(obj.len()).min(bbox.len() / 4) {
            let score = (cls[idx].clamp(0.0, 1.0) * obj[idx].clamp(0.0, 1.0)).sqrt();
            if best.is_some_and(|b| b.score >= score) {
                continue;
            }
            let (r, c) = ((idx as u32 / cols) as f32, (idx as u32 % cols) as f32);
            let st = stride as f32;
            let cx = (c + bbox[idx * 4]) * st;
            let cy = (r + bbox[idx * 4 + 1]) * st;
            let bw = bbox[idx * 4 + 2].exp() * st;
            let bh = bbox[idx * 4 + 3].exp() * st;
            best = Some(Face { score, bbox: [(cx - bw / 2.0) / s, (cy - bh / 2.0) / s, bw / s, bh / s] });
        }
    }
    Ok(best.filter(|f| f.score >= 0.6))
}

/// Ghép người lên nền mới theo độ phủ. Ở mép tóc (bán trong suốt) màu ảnh gốc lẫn màu nền cũ: ước lượng
/// nền cũ quanh mỗi điểm (trung bình các điểm nền gần đó) rồi tách lại màu thật của tóc, khỏi quầng sáng/xám.
fn composite(img: &RgbImage, alpha: &GrayImage, bg: [u8; 3]) -> RgbImage {
    let (w, h) = img.dimensions();
    // Nền cũ ước lượng ở ảnh nhỏ (nhanh): mờ(ảnh × (1−α)) / mờ(1−α).
    let k = (w.max(h) / 256).max(1);
    let (sw, sh) = ((w / k).max(1), (h / k).max(1));
    let small = imageops::resize(img, sw, sh, imageops::FilterType::Triangle);
    let small_a = imageops::resize(alpha, sw, sh, imageops::FilterType::Triangle);
    // Chỉ điểm chắc chắn là nền mới làm mẫu (điểm mép đã lẫn màu tóc). Giá trị 0..1: bộ làm mờ f32 kẹp về [0, 1].
    let is_bg = |x: u32, y: u32| if small_a.get_pixel(x, y)[0] < 26 { 1.0 } else { 0.0 };
    let weighted = ImageBuffer::<Rgb<f32>, Vec<f32>>::from_fn(sw, sh, |x, y| {
        let b = is_bg(x, y);
        let p = small.get_pixel(x, y);
        Rgb(std::array::from_fn(|c| p[c] as f32 / 255.0 * b))
    });
    let weight = ImageBuffer::<Luma<f32>, Vec<f32>>::from_fn(sw, sh, |x, y| Luma([is_bg(x, y)]));
    let sigma = (sw.max(sh) as f32 / 20.0).max(2.0);
    let weighted = imageproc::filter::gaussian_blur_f32(&weighted, sigma);
    let weight = imageproc::filter::gaussian_blur_f32(&weight, sigma);
    let old_bg = |x: u32, y: u32| -> Option<[f32; 3]> {
        let (sx, sy) = ((x / k).min(sw - 1), (y / k).min(sh - 1));
        let wt = weight.get_pixel(sx, sy)[0];
        (wt > 1e-3).then(|| {
            let p = weighted.get_pixel(sx, sy);
            [p[0] / wt * 255.0, p[1] / wt * 255.0, p[2] / wt * 255.0]
        })
    };
    RgbImage::from_fn(w, h, |x, y| {
        let a = alpha.get_pixel(x, y)[0] as f32 / 255.0;
        let p = img.get_pixel(x, y);
        let fg: [f32; 3] = match old_bg(x, y) {
            // Chỉ tách ở vùng mép; giữa người (α≈1) và nền (α≈0) giữ nguyên.
            Some(b) if a > 0.05 && a < 0.95 => std::array::from_fn(|c| ((p[c] as f32 - (1.0 - a) * b[c]) / a).clamp(0.0, 255.0)),
            _ => [p[0] as f32, p[1] as f32, p[2] as f32],
        };
        Rgb(std::array::from_fn(|c| (fg[c] * a + bg[c] as f32 * (1.0 - a)).round() as u8))
    })
}

/// Khung cắt (x, y, rộng, cao) theo tỉ lệ `ratio` = rộng/cao: đầu chiếm HEAD_SHARE chiều cao, chừa TOP_GAP trên tóc.
pub fn id_frame(alpha: &GrayImage, face: [f32; 4], ratio: f32) -> (f32, f32, f32, f32) {
    let (w, h) = alpha.dimensions();
    let [fx, fy, fw, fh] = face;
    // Đỉnh tóc: hàng cao nhất có người trong dải cột của khuôn mặt.
    let (x0, x1) = ((fx.max(0.0)) as u32, ((fx + fw) as u32).min(w.saturating_sub(1)));
    let crown = (0..fy.max(0.0) as u32)
        .find(|&y| (x0..=x1).filter(|&x| alpha.get_pixel(x, y)[0] > 128).count() as f32 > fw * 0.15)
        .map_or(fy - fh * 0.35, |y| y as f32);
    let chin = fy + fh;
    let head = (chin - crown).max(fh);
    let mut height = head / HEAD_SHARE;
    // Không để khung tràn quá chân ảnh (khoảng trống dưới vai trông như ảnh cụt).
    let top_of = |height: f32| crown - TOP_GAP * height;
    if top_of(height) + height > h as f32 {
        height = (h as f32 - crown) / (1.0 - TOP_GAP);
    }
    let width = height * ratio;
    (fx + fw / 2.0 - width / 2.0, top_of(height), width, height)
}

/// Cắt khung (được phép tràn ra ngoài ảnh: phần tràn tô màu nền) rồi thu về đúng số điểm ảnh.
fn crop_to(img: &RgbImage, frame: (f32, f32, f32, f32), out_w: u32, out_h: u32, bg: [u8; 3]) -> RgbImage {
    let (fx, fy, fw, fh) = frame;
    let (cw, ch) = (fw.round().max(1.0) as u32, fh.round().max(1.0) as u32);
    let mut canvas = RgbImage::from_pixel(cw, ch, Rgb(bg));
    let (ox, oy) = (fx.round() as i64, fy.round() as i64);
    imageops::replace(&mut canvas, img, -ox, -oy);
    imageops::resize(&canvas, out_w, out_h, imageops::FilterType::Lanczos3)
}

/// Tờ in 10×15 cm (dọc) xếp nhiều bản, có khe 2 mm và vạch cắt xám nhạt.
fn print_sheet(photo: &RgbImage) -> RgbImage {
    let (sw, sh) = (px(100.0), px(150.0));
    let gap = px(2.0);
    let (pw, ph) = photo.dimensions();
    let cols = ((sw - gap) / (pw + gap)).max(1);
    let rows = ((sh - gap) / (ph + gap)).max(1);
    let mut sheet = RgbImage::from_pixel(sw, sh, Rgb([255, 255, 255]));
    let used_w = cols * pw + (cols - 1) * gap;
    let used_h = rows * ph + (rows - 1) * gap;
    let (left, top) = ((sw - used_w.min(sw)) / 2, (sh - used_h.min(sh)) / 2);
    for r in 0..rows {
        for c in 0..cols {
            let (x, y) = (left + c * (pw + gap), top + r * (ph + gap));
            imageops::replace(&mut sheet, photo, x as i64, y as i64);
            // viền mảnh để cắt
            for i in 0..pw {
                for yy in [y.saturating_sub(1), (y + ph).min(sh - 1)] {
                    sheet.put_pixel((x + i).min(sw - 1), yy, Rgb([200, 200, 200]));
                }
            }
            for j in 0..ph {
                for xx in [x.saturating_sub(1), (x + pw).min(sw - 1)] {
                    sheet.put_pixel(xx, (y + j).min(sh - 1), Rgb([200, 200, 200]));
                }
            }
        }
    }
    sheet
}

fn jpeg_300dpi(img: &RgbImage, quality: u8) -> Result<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    encoder.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(DPI as u16));
    encoder.encode_image(img).map_err(|e| invalid(format!("Không ghi được ảnh: {e}")))?;
    Ok(out.into_inner())
}

fn data_url(img: &RgbImage) -> Result<String> {
    use base64::Engine as _;
    let small: ImageBuffer<Rgb<u8>, Vec<u8>> = image::DynamicImage::ImageRgb8(img.clone()).thumbnail(700, 700).to_rgb8();
    let mut out = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&small)
        .map_err(|e| invalid(format!("Không tạo được ảnh xem trước: {e}")))?;
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner())))
}

fn one(models: &Models, file: &Path, args: &IdArgs) -> Result<(RgbImage, Vec<PathBuf>)> {
    let img = workbee_core::load_oriented(file).map_err(|e| invalid(e.to_string()))?.to_rgb8();
    let bg = args.background.rgb();
    let alpha = matte(&models.matte, &img)?;
    let person = composite(&img, &alpha, bg);
    let photo = match args.size.mm() {
        None => person,
        Some((mw, mh)) => {
            let face = find_face(&models.face, &img)?.ok_or_else(|| invalid("Không thấy khuôn mặt rõ: chọn ảnh chụp thẳng, thấy đủ mặt."))?;
            let frame = id_frame(&alpha, face.bbox, mw / mh);
            crop_to(&person, frame, px(mw), px(mh), bg)
        }
    };
    let mut written = Vec::new();
    let out = sibling(file, &format!("-anh-the-{}", args.size.label()), "jpg");
    atomic_write(&out, &jpeg_300dpi(&photo, 95)?)?;
    written.push(out);
    if args.sheet && args.size != IdSize::Keep {
        let sheet_path = sibling(file, &format!("-to-in-10x15-{}", args.size.label()), "jpg");
        atomic_write(&sheet_path, &jpeg_300dpi(&print_sheet(&photo), 95)?)?;
        written.push(sheet_path);
    }
    Ok((photo, written))
}

pub fn make(args: IdArgs, ctx: &mut ToolContext<'_>) -> Result<IdReply> {
    let files: Vec<PathBuf> = args.files.iter().filter(|f| media::is_image(f)).cloned().collect();
    if files.is_empty() {
        return Err(invalid("Chọn ảnh chân dung trước (JPG, PNG…)."));
    }
    ctx.log_line("Đang nạp model ảnh thẻ…");
    let models = load_models()?;
    let mut reports = Vec::new();
    let mut preview = None;
    for (i, file) in files.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(invalid("Đã dừng."));
        }
        ctx.log_line(&format!("Đang làm ảnh {}/{}…", i + 1, files.len()));
        let report = match one(&models, file, &args) {
            Ok((photo, written)) => {
                if preview.is_none() {
                    preview = Some(data_url(&photo)?);
                }
                let message = match (args.size.mm(), written.len()) {
                    (None, _) => "Đã đổi nền, giữ khung gốc".to_string(),
                    (Some((w, h)), 2) => format!("Ảnh {}×{} cm, 300 DPI + tờ in 10×15 cm", w / 10.0, h / 10.0),
                    (Some((w, h)), _) => format!("Ảnh {}×{} cm, 300 DPI", w / 10.0, h / 10.0),
                };
                FileReport { input: file.clone(), output: written.first().cloned(), ok: true, message }
            }
            Err(e) => FileReport { input: file.clone(), output: None, ok: false, message: e.to_string() },
        };
        ctx.emit(&report);
        reports.push(report);
        (ctx.progress)(i + 1, files.len());
    }
    Ok(IdReply { reports, preview })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Người giả: đầu tròn (tóc tới y=100), vai rộng từ y=330.
    fn person_mask() -> GrayImage {
        GrayImage::from_fn(600, 800, |x, y| {
            let (dx, dy) = (x as f32 - 300.0, y as f32 - 220.0);
            let head = dx * dx / (100.0 * 100.0) + dy * dy / (120.0 * 120.0) <= 1.0;
            let body = y >= 330 && (x as f32 - 300.0).abs() < 220.0;
            Luma([if head || body { 255 } else { 0 }])
        })
    }

    #[test]
    fn frame_puts_head_at_the_right_height() {
        // mặt (YuNet): từ trán y=170 tới cằm y=330
        let (x, y, w, h) = id_frame(&person_mask(), [220.0, 170.0, 160.0, 160.0], 0.75);
        assert!((w / h - 0.75).abs() < 1e-3);
        let crown = 100.0;
        assert!(((crown - y) / h - TOP_GAP).abs() < 0.02, "khoảng trên đầu {}", (crown - y) / h);
        assert!(((330.0 - crown) / h - HEAD_SHARE).abs() < 0.02, "đầu chiếm {}", (330.0 - crown) / h);
        assert!((x + w / 2.0 - 300.0).abs() < 1.0, "căn giữa mặt");
    }

    #[test]
    fn frame_never_runs_past_the_bottom() {
        let mask = person_mask();
        // ảnh cắt sát dưới cằm: khung phải co lại, không tràn quá đáy
        let cropped = imageops::crop_imm(&mask, 0, 0, 600, 400).to_image();
        let (_, y, _, h) = id_frame(&cropped, [220.0, 170.0, 160.0, 160.0], 0.75);
        assert!(y + h <= 400.5, "{y} + {h}");
    }

    #[test]
    fn sheet_fits_nine_3x4_and_four_4x6() {
        let s34 = RgbImage::new(px(30.0), px(40.0));
        let s46 = RgbImage::new(px(40.0), px(60.0));
        let count = |p: &RgbImage| ((px(100.0) - px(2.0)) / (p.width() + px(2.0))) * ((px(150.0) - px(2.0)) / (p.height() + px(2.0)));
        assert_eq!(count(&s34), 9);
        assert_eq!(count(&s46), 4);
        assert_eq!(print_sheet(&s34).dimensions(), (px(100.0), px(150.0)));
    }

    #[test]
    fn hair_edges_lose_the_old_background_tint() {
        // tóc đen 50% phủ trên nền xám sáng 200: ảnh gốc ra 125; đổi sang nền trắng phải ra ~153 (đen 50% trên trắng),
        // không phải 125·0.5+255·0.5 = 190 (quầng sáng do lẫn nền cũ).
        let img = RgbImage::from_fn(200, 200, |x, _| if x < 60 { Rgb([200, 200, 200]) } else if x < 140 { Rgb([125, 125, 125]) } else { Rgb([50, 50, 50]) });
        let alpha = GrayImage::from_fn(200, 200, |x, _| Luma([if x < 60 { 0 } else if x < 140 { 128 } else { 255 }]));
        let out = composite(&img, &alpha, [255, 255, 255]);
        let v = out.get_pixel(70, 100)[0] as i32;
        assert!((v - 153).abs() < 12, "mép tóc ra {v}");
        assert_eq!(out.get_pixel(10, 100)[0], 255, "nền mới");
        assert_eq!(out.get_pixel(190, 100)[0], 50, "giữa người giữ nguyên");
    }

    #[test]
    fn sizes_are_300_dpi() {
        assert_eq!((px(30.0), px(40.0)), (354, 472));
        assert_eq!((px(40.0), px(60.0)), (472, 709));
    }
}
