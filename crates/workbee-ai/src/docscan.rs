//! Làm sạch ảnh chụp tài liệu bằng điện thoại (không cần AI, không cần tải gói): tìm tờ giấy, cắt và nắn
//! thẳng theo 4 góc, khử bóng, kéo tương phản → PDF hoặc ảnh như bản scan. Chế độ màu, xám, đen trắng.

use std::path::{Path, PathBuf};

use image::{DynamicImage, GrayImage, Luma, Rgb, RgbImage};
use imageproc::contrast::adaptive_threshold;
use imageproc::edges::canny;
use imageproc::filter::gaussian_blur_f32;
use imageproc::geometric_transformations::{warp_into, Border, Interpolation, Projection};
use imageproc::geometry::{approximate_polygon_dp, arc_length, convex_hull};
use imageproc::morphology::{grayscale_dilate, Mask};
use imageproc::point::Point;
use imageproc::region_labelling::{connected_components, Connectivity};
use serde::{Deserialize, Serialize};
use workbee_office::error::{OfficeError, Result};
use workbee_office::output::atomic_write;
use workbee_office::pdf::doc::sibling;
use workbee_office::task::FileReport;
use workbee_office::tools::ToolContext;

use crate::media;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// Giữ màu (con dấu đỏ, chữ ký xanh).
    #[default]
    Color,
    Gray,
    /// Đen trắng rõ nét, tệp nhỏ nhất.
    Bw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CleanOutput {
    /// Một tệp PDF gồm mọi ảnh (theo thứ tự chọn).
    #[default]
    Pdf,
    /// Mỗi ảnh một tệp JPG.
    Jpg,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanArgs {
    pub files: Vec<PathBuf>,
    #[serde(default)]
    pub tone: Tone,
    #[serde(default)]
    pub output: CleanOutput,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanReply {
    pub reports: Vec<FileReport>,
    pub cropped: usize,
    /// Ảnh nhỏ trang đầu (data URL JPEG) để xem trước ngay trong app.
    pub preview: Option<String>,
}

/// Cạnh dài khi tìm tờ giấy (nhỏ cho nhanh), cạnh dài tối đa của trang kết quả.
const DETECT_SIDE: u32 = 900;
const OUT_SIDE: u32 = 2400;

fn luma(img: &RgbImage) -> GrayImage {
    GrayImage::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y);
        Luma([((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8])
    })
}

/// Bốn góc tờ giấy (toạ độ ảnh gốc) theo thứ tự trên-trái, trên-phải, dưới-phải, dưới-trái.
/// Dò mép (Canny) rồi lấy vùng kín lớn nhất không chạm mép ảnh: đó là mặt giấy (chữ chỉ là đảo nhỏ bên trong).
/// `None` khi không thấy tờ giấy kín (ảnh đã sát mép giấy, hoặc mép giấy mờ lẫn vào nền) → không cắt.
pub fn find_page(img: &RgbImage) -> Option<[(f32, f32); 4]> {
    let scale = (DETECT_SIDE as f32 / img.width().max(img.height()) as f32).min(1.0);
    let (sw, sh) = (((img.width() as f32 * scale) as u32).max(16), ((img.height() as f32 * scale) as u32).max(16));
    let small = image::imageops::resize(&luma(img), sw, sh, image::imageops::FilterType::Triangle);
    let (kx, ky) = (img.width() as f32 / sw as f32, img.height() as f32 / sh as f32);
    let edges = canny(&small, 20.0, 60.0);
    // Mép giấy đứt vài điểm thì vùng giấy "rò" ra nền: thử lại với mép làm dày.
    [None, Some(Mask::square(1))].into_iter().find_map(|thicken| {
        let edges = match thicken {
            Some(m) => grayscale_dilate(&edges, &m),
            None => edges.clone(),
        };
        page_region(&edges)
    })
    .map(|quad| order_corners(&quad.map(|(x, y)| (x * kx, y * ky))))
}

/// Trong ảnh mép (255 = mép), tìm vùng không-mép lớn nhất nằm trọn trong ảnh; trả 4 góc của nó.
fn page_region(edges: &GrayImage) -> Option<[(f32, f32); 4]> {
    let (w, h) = edges.dimensions();
    let labels = connected_components(edges, Connectivity::Four, Luma([255u8]));
    let count = labels.pixels().map(|p| p[0]).max().unwrap_or(0) as usize;
    let mut area = vec![0usize; count + 1];
    let mut touches = vec![false; count + 1];
    for (x, y, p) in labels.enumerate_pixels() {
        let l = p[0] as usize;
        area[l] += 1;
        if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
            touches[l] = true;
        }
    }
    let best = (1..=count).filter(|&l| !touches[l]).max_by_key(|&l| area[l])?;
    let points: Vec<Point<i32>> =
        labels.enumerate_pixels().filter(|(_, _, p)| p[0] as usize == best).map(|(x, y, _)| Point::new(x as i32, y as i32)).collect();
    let hull = convex_hull(points);
    let total = (w * h) as f32;
    let hull_area = polygon_area(&hull);
    // Quá nhỏ (nhận nhầm một ô chữ, cái bóng) hoặc gần hết ảnh: không cắt.
    if hull_area < total * 0.2 || hull_area > total * 0.97 {
        return None;
    }
    let quad = refine(&labels, best as u32, quad_of(&hull));
    // Tứ giác phải phủ gần trọn bao lồi, không thì vùng không phải tờ giấy (hình tròn, vùng méo).
    let quad_pts: Vec<Point<i32>> = quad.iter().map(|&(x, y)| Point::new(x as i32, y as i32)).collect();
    if polygon_area(&quad_pts) < hull_area * 0.85 {
        return None;
    }
    // Vùng nằm phía trong nét mép: nới ra 1 điểm ảnh rồi thu vào 0,4% để khỏi dính viền nền.
    let (cx, cy) = (quad.iter().map(|p| p.0).sum::<f32>() / 4.0, quad.iter().map(|p| p.1).sum::<f32>() / 4.0);
    Some(quad.map(|(x, y)| (x + (cx - x) * 0.004, y + (cy - y) * 0.004)))
}

/// Góc từ bao lồi bị bo tròn (Canny làm mềm góc): khớp lại từng cạnh bằng đường thẳng qua mọi điểm biên
/// của vùng giấy nằm sát cạnh đó, rồi lấy giao điểm hai cạnh kề làm góc.
fn refine(labels: &image::ImageBuffer<Luma<u32>, Vec<u32>>, id: u32, rough: [(f32, f32); 4]) -> [(f32, f32); 4] {
    let (w, h) = labels.dimensions();
    let inside = |x: i64, y: i64| x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && labels.get_pixel(x as u32, y as u32)[0] == id;
    let border: Vec<(f32, f32)> = labels
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            let (x, y) = (*x as i64, *y as i64);
            p[0] == id && !(inside(x - 1, y) && inside(x + 1, y) && inside(x, y - 1) && inside(x, y + 1))
        })
        .map(|(x, y, _)| (x as f32, y as f32))
        .collect();
    let tol = (w.max(h) as f32 * 0.02).max(4.0);
    let mut lines = Vec::with_capacity(4);
    for i in 0..4 {
        let (a, b) = (rough[i], rough[(i + 1) % 4]);
        let len = dist(a, b).max(1.0);
        let (dx, dy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
        // Điểm biên sát cạnh, bỏ 10% hai đầu (vùng góc bo tròn).
        let near = |p: &(f32, f32), tol: f32, line: ((f32, f32), (f32, f32))| {
            let ((ox, oy), (ux, uy)) = line;
            let t = (p.0 - a.0) * dx + (p.1 - a.1) * dy;
            let d = ((p.0 - ox) * uy - (p.1 - oy) * ux).abs();
            t > len * 0.1 && t < len * 0.9 && d < tol
        };
        let pts: Vec<(f32, f32)> = border.iter().copied().filter(|p| near(p, tol, (a, (dx, dy)))).collect();
        let Some(first) = fit_line(&pts) else { return rough };
        // Lượt hai: chỉ giữ điểm sát đường vừa khớp (loại chữ nằm gần mép).
        let pts: Vec<(f32, f32)> = pts.into_iter().filter(|p| near(p, 2.0, first)).collect();
        lines.push(fit_line(&pts).unwrap_or(first));
    }
    let mut out = rough;
    for i in 0..4 {
        match intersect(lines[(i + 3) % 4], lines[i]) {
            // Giao điểm chỉ được dời góc thô một chút; xa hơn là khớp hỏng.
            Some(c) if dist(c, rough[i]) < tol * 2.0 => out[i] = c,
            _ => return rough,
        }
    }
    out
}

/// Đường thẳng (điểm, hướng đơn vị) khớp theo bình phương tối thiểu toàn phần.
fn fit_line(pts: &[(f32, f32)]) -> Option<((f32, f32), (f32, f32))> {
    if pts.len() < 8 {
        return None;
    }
    let n = pts.len() as f64;
    let (mx, my) = (pts.iter().map(|p| p.0 as f64).sum::<f64>() / n, pts.iter().map(|p| p.1 as f64).sum::<f64>() / n);
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in pts {
        let (x, y) = (p.0 as f64 - mx, p.1 as f64 - my);
        sxx += x * x;
        syy += y * y;
        sxy += x * y;
    }
    let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    Some(((mx as f32, my as f32), (angle.cos() as f32, angle.sin() as f32)))
}

fn intersect(l1: ((f32, f32), (f32, f32)), l2: ((f32, f32), (f32, f32))) -> Option<(f32, f32)> {
    let ((x1, y1), (u1, v1)) = l1;
    let ((x2, y2), (u2, v2)) = l2;
    let den = u1 * v2 - v1 * u2;
    if den.abs() < 1e-3 {
        return None;
    }
    let t = ((x2 - x1) * v2 - (y2 - y1) * u2) / den;
    Some((x1 + t * u1, y1 + t * v1))
}

/// Rút bao lồi về 4 đỉnh (Douglas–Peucker, nới dần sai số); không ra đúng 4 thì lấy 4 điểm cực.
fn quad_of(hull: &[Point<i32>]) -> [(f32, f32); 4] {
    // Douglas–Peucker luôn giữ điểm đầu: bắt đầu từ điểm xa tâm nhất (chắc chắn là một góc), không phải giữa cạnh.
    let n = hull.len() as f64;
    let (cx, cy) = (hull.iter().map(|p| p.x as f64).sum::<f64>() / n, hull.iter().map(|p| p.y as f64).sum::<f64>() / n);
    let far = (0..hull.len())
        .max_by(|&a, &b| {
            let d = |p: Point<i32>| (p.x as f64 - cx).powi(2) + (p.y as f64 - cy).powi(2);
            d(hull[a]).total_cmp(&d(hull[b]))
        })
        .unwrap_or(0);
    let hull: Vec<Point<i32>> = hull[far..].iter().chain(&hull[..far]).copied().collect();
    let perimeter = arc_length(&hull, true);
    for k in [0.01, 0.02, 0.03, 0.05, 0.08] {
        let poly = approximate_polygon_dp(&hull, perimeter * k, true);
        if poly.len() == 4 {
            let pts: Vec<(f32, f32)> = poly.iter().map(|p| (p.x as f32, p.y as f32)).collect();
            return order_corners(&pts);
        }
        if poly.len() < 4 {
            break;
        }
    }
    let pts: Vec<(f32, f32)> = hull.iter().map(|p| (p.x as f32, p.y as f32)).collect();
    order_corners(&pts)
}

fn polygon_area(p: &[Point<i32>]) -> f32 {
    let n = p.len();
    let mut s = 0i64;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        s += a.x as i64 * b.y as i64 - b.x as i64 * a.y as i64;
    }
    (s.abs() as f32) / 2.0
}

/// Sắp 4 điểm thành trên-trái, trên-phải, dưới-phải, dưới-trái (theo tổng và hiệu toạ độ).
pub fn order_corners(p: &[(f32, f32)]) -> [(f32, f32); 4] {
    let by = |f: &dyn Fn(&(f32, f32)) -> f32, max: bool| {
        *p.iter()
            .max_by(|a, b| {
                let (x, y) = (f(a), f(b));
                if max { x.total_cmp(&y) } else { y.total_cmp(&x) }
            })
            .expect("4 điểm")
    };
    let tl = by(&|q| q.0 + q.1, false);
    let br = by(&|q| q.0 + q.1, true);
    let tr = by(&|q| q.0 - q.1, true);
    let bl = by(&|q| q.0 - q.1, false);
    [tl, tr, br, bl]
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Cắt và nắn tờ giấy về hình chữ nhật thẳng.
fn flatten(img: &RgbImage, c: [(f32, f32); 4]) -> Option<RgbImage> {
    let w = dist(c[0], c[1]).max(dist(c[3], c[2]));
    let h = dist(c[0], c[3]).max(dist(c[1], c[2]));
    let k = (OUT_SIDE as f32 / w.max(h)).min(1.0);
    let (w, h) = ((w * k).round().max(1.0), (h * k).round().max(1.0));
    let to = [(0.0, 0.0), (w - 1.0, 0.0), (w - 1.0, h - 1.0), (0.0, h - 1.0)];
    let projection = Projection::from_control_points(c, to)?;
    let mut out = RgbImage::new(w as u32, h as u32);
    warp_into(img, projection, Interpolation::Bilinear, Border::Constant(Rgb([255, 255, 255])), &mut out);
    Some(out)
}

/// Khử bóng: ước lượng nền giấy (sáng nhất quanh mỗi điểm, làm mịn) rồi chia cho nền, kéo chữ về đen giấy về trắng.
pub fn remove_shadow(img: &RgbImage) -> RgbImage {
    let gray = luma(img);
    let (w, h) = gray.dimensions();
    let small_w = (w / 8).max(8);
    let small_h = (h / 8).max(8);
    let small = image::imageops::resize(&gray, small_w, small_h, image::imageops::FilterType::Triangle);
    let bg_small = gaussian_blur_f32(&grayscale_dilate(&small, &Mask::square(2)), 2.0);
    let bg = image::imageops::resize(&bg_small, w, h, image::imageops::FilterType::Triangle);
    RgbImage::from_fn(w, h, |x, y| {
        let b = bg.get_pixel(x, y)[0].max(40) as f32;
        let p = img.get_pixel(x, y);
        let f = |v: u8| -> u8 {
            let r = (v as f32 / b).min(1.0);
            // Đường cong làm giấy trắng hẳn, chữ đậm hơn.
            let r = ((r - 0.45) / 0.43).clamp(0.0, 1.0);
            (r.powf(1.4) * 255.0) as u8
        };
        Rgb([f(p[0]), f(p[1]), f(p[2])])
    })
}

fn tone(img: RgbImage, tone: Tone) -> DynamicImage {
    match tone {
        Tone::Color => DynamicImage::ImageRgb8(img),
        Tone::Gray => DynamicImage::ImageLuma8(luma(&img)),
        Tone::Bw => {
            let g = luma(&img);
            let r = (g.width().max(g.height()) / 60).clamp(8, 40);
            DynamicImage::ImageLuma8(adaptive_threshold(&g, r, 12))
        }
    }
}

/// Làm sạch một ảnh; trả ảnh kết quả và có cắt được tờ giấy hay không.
pub fn clean_image(src: &DynamicImage, mode: Tone) -> (DynamicImage, bool) {
    let rgb = src.to_rgb8();
    let (page, cropped) = match find_page(&rgb).and_then(|c| flatten(&rgb, c)) {
        Some(p) => (p, true),
        None => (rgb, false),
    };
    (tone(remove_shadow(&page), mode), cropped)
}

fn thumbnail(img: &DynamicImage) -> Result<String> {
    use base64::Engine as _;
    let small = img.thumbnail(900, 900);
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg_q(&small, 80)?)))
}

fn jpeg(img: &DynamicImage) -> Result<Vec<u8>> {
    jpeg_q(img, 88)
}

fn jpeg_q(img: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    img.write_with_encoder(encoder).map_err(|e| OfficeError::Invalid(format!("Không ghi được ảnh: {e}")))?;
    Ok(out.into_inner())
}

pub fn clean(args: CleanArgs, ctx: &mut ToolContext<'_>) -> Result<CleanReply> {
    let files: Vec<PathBuf> = args.files.iter().filter(|f| media::is_image(f)).cloned().collect();
    if files.is_empty() {
        return Err(OfficeError::Invalid("Chọn ảnh chụp tài liệu trước (JPG, PNG…).".into()));
    }
    let mut reports = Vec::new();
    let mut pages: Vec<PathBuf> = Vec::new();
    let tmp = tempfile::tempdir().map_err(|e| OfficeError::Invalid(format!("Không tạo được thư mục tạm: {e}")))?;
    let mut cropped = 0usize;
    let mut preview: Option<String> = None;
    for (i, file) in files.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(OfficeError::Invalid("Đã dừng.".into()));
        }
        ctx.log_line(&format!("Đang làm sạch ảnh {}/{}…", i + 1, files.len()));
        let result = workbee_core::load_oriented(file).map_err(|e| OfficeError::Invalid(e.to_string())).and_then(|src| {
            let (img, cut) = clean_image(&src, args.tone);
            cropped += usize::from(cut);
            if preview.is_none() {
                preview = Some(thumbnail(&img)?);
            }
            let bytes = jpeg(&img)?;
            match args.output {
                CleanOutput::Jpg => {
                    let out = sibling(file, "-scan", "jpg");
                    atomic_write(&out, &bytes)?;
                    Ok(Some((out, cut)))
                }
                CleanOutput::Pdf => {
                    let page = tmp.path().join(format!("{i:04}.jpg"));
                    std::fs::write(&page, &bytes).map_err(|e| OfficeError::io(&page, e))?;
                    pages.push(page);
                    Ok(None)
                }
            }
        });
        match result {
            Ok(Some((out, cut))) => {
                let message = if cut { "Đã cắt tờ giấy, nắn thẳng, khử bóng" } else { "Đã khử bóng (ảnh đã sát mép giấy, không cắt)" };
                let report = FileReport { input: file.clone(), output: Some(out), ok: true, message: message.into() };
                ctx.emit(&report);
                reports.push(report);
            }
            Ok(None) => {}
            Err(e) => {
                let report = FileReport { input: file.clone(), output: None, ok: false, message: e.to_string() };
                ctx.emit(&report);
                reports.push(report);
            }
        }
        (ctx.progress)(i + 1, files.len());
    }
    if args.output == CleanOutput::Pdf && !pages.is_empty() {
        let out = sibling(&files[0], "-scan", "pdf");
        write_pdf(&pages, &out)?;
        let report = FileReport {
            input: files[0].clone(),
            output: Some(out),
            ok: true,
            message: format!("PDF {} trang như bản scan ({} trang cắt được tờ giấy)", pages.len(), cropped),
        };
        ctx.emit(&report);
        reports.push(report);
    }
    Ok(CleanReply { reports, cropped, preview })
}

/// Ghép các trang JPG (tên 0000.jpg… nên thứ tự giữ nguyên) thành một PDF bằng bộ ghép ảnh → PDF của lõi.
fn write_pdf(pages: &[PathBuf], out: &Path) -> Result<()> {
    let dir = pages[0].parent().unwrap_or(Path::new("."));
    let made = workbee_core::images_to_pdf(pages, Some(dir), &workbee_core::CancelToken::new())
        .map_err(|e| OfficeError::Invalid(e.to_string()))?;
    let bytes = std::fs::read(&made).map_err(|e| OfficeError::io(&made, e))?;
    atomic_write(out, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tờ giấy trắng nghiêng trên nền nâu: phải tìm được và cắt.
    fn photo() -> RgbImage {
        let mut img = RgbImage::from_pixel(800, 600, Rgb([110, 80, 50]));
        for y in 0..600 {
            for x in 0..800 {
                // hình chữ nhật xoay nhẹ: trong dải x∈[150,650], y∈[100,500] dịch theo x
                let yy = y as f32 - (x as f32 - 400.0) * 0.08;
                if (150..650).contains(&x) && (100.0..500.0).contains(&yy) {
                    img.put_pixel(x, y, Rgb([245, 245, 240]));
                }
            }
        }
        img
    }

    #[test]
    fn finds_tilted_page_on_desk() {
        let c = find_page(&photo()).expect("phải thấy tờ giấy");
        // góc trên-trái gần (150, 100+20)
        assert!((c[0].0 - 150.0).abs() < 25.0, "{c:?}");
        assert!((c[2].0 - 650.0).abs() < 25.0, "{c:?}");
    }

    #[test]
    fn finds_perspective_page_on_light_desk() {
        // bàn màu be sáng, giấy hình thang (chụp xiên)
        let (tl, tr, br, bl) = ((200.0, 120.0), (620.0, 150.0), (680.0, 520.0), (140.0, 480.0));
        let inside = |x: f32, y: f32| {
            let e = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.0;
            e(tl, tr) && e(tr, br) && e(br, bl) && e(bl, tl)
        };
        let img = RgbImage::from_fn(800, 600, |x, y| {
            if inside(x as f32, y as f32) { Rgb([248, 248, 246]) } else { Rgb([205, 190, 165]) }
        });
        let c = find_page(&img).expect("phải thấy tờ giấy");
        for (got, want) in c.iter().zip([tl, tr, br, bl]) {
            assert!(dist(*got, want) < 12.0, "{c:?}");
        }
    }

    #[test]
    fn full_page_photo_is_not_cropped() {
        let img = RgbImage::from_pixel(600, 800, Rgb([240, 240, 240]));
        assert!(find_page(&img).is_none());
    }

    #[test]
    fn corners_are_ordered() {
        let o = order_corners(&[(10.0, 90.0), (90.0, 10.0), (90.0, 90.0), (10.0, 10.0)]);
        assert_eq!(o, [(10.0, 10.0), (90.0, 10.0), (90.0, 90.0), (10.0, 90.0)]);
    }

    #[test]
    fn shadow_removal_whitens_paper_keeps_ink() {
        let mut img = RgbImage::from_fn(200, 200, |x, _| {
            let v = 230 - (x * 100 / 200) as u8; // giấy tối dần sang phải (bóng)
            Rgb([v, v, v])
        });
        for x in 20..180 {
            img.put_pixel(x, 100, Rgb([20, 20, 20])); // một dòng chữ
        }
        let out = remove_shadow(&img);
        assert!(out.get_pixel(20, 20)[0] > 230 && out.get_pixel(180, 20)[0] > 230, "giấy phải trắng ở cả vùng bóng");
        assert!(out.get_pixel(100, 100)[0] < 60, "chữ phải còn đậm");
    }
}
