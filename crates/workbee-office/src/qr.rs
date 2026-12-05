//! `qr_make`: tạo mã QR — đường link/chữ, Wi-Fi, chuyển khoản VietQR (chuẩn NAPAS/EMVCo, mọi app ngân hàng
//! Việt Nam quét được, điền sẵn số tiền và nội dung), danh thiếp vCard. Ảnh PNG có dòng chú thích tiếng Việt
//! vẽ bằng font của máy, hoặc SVG. Không cần mạng.

use std::path::PathBuf;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{Rgb, RgbImage};
use qrcode::{Color, EcLevel, QrCode};
use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::vn;

include!("qr_banks.rs");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QrKind {
    Text,
    Wifi,
    Bank,
    Vcard,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QrArgs {
    pub kind: Option<QrKind>,
    /// Link hoặc chữ (kind = text).
    pub text: String,
    // Wi-Fi
    pub ssid: String,
    pub password: String,
    /// WPA | WEP | nopass
    pub security: String,
    pub hidden: bool,
    // Chuyển khoản
    pub bank: String,
    pub account: String,
    pub account_name: String,
    pub amount: Option<u64>,
    pub message: String,
    // Danh thiếp
    pub name: String,
    pub org: String,
    pub title: String,
    pub phone: String,
    pub email: String,
    pub address: String,
    pub website: String,
    /// Dòng chú thích dưới mã (trống = tự viết theo loại mã; "-" = không có chú thích).
    pub caption: String,
    /// Lưu ra tệp (.png hoặc .svg); trống = chỉ trả ảnh xem trước.
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QrResult {
    /// Nội dung mã hoá trong QR.
    pub payload: String,
    pub preview: String,
    pub saved: Option<PathBuf>,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Bank {
    pub bin: &'static str,
    pub short: &'static str,
    pub name: &'static str,
}

pub fn banks() -> Vec<Bank> {
    BANKS.iter().map(|&(bin, short, name)| Bank { bin, short, name }).collect()
}

fn invalid(m: impl Into<String>) -> OfficeError {
    OfficeError::Invalid(m.into())
}

/// CRC-16/CCITT-FALSE (đa thức 0x1021, khởi đầu 0xFFFF) — trường 63 của EMVCo.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

fn tlv(id: &str, value: &str) -> String {
    format!("{id}{:02}{value}", value.len())
}

/// Nội dung chuyển khoản: bỏ dấu, chỉ chữ số và khoảng trắng, tối đa 50 ký tự (nhiều ngân hàng cắt dấu, ký tự lạ).
pub fn clean_message(s: &str) -> String {
    let plain: String = vn::remove_diacritics(s).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect();
    vn::clean_spaces(&plain).chars().take(50).collect()
}

/// Chuỗi VietQR theo chuẩn NAPAS (EMVCo): mã tĩnh khi không có số tiền, động (12) khi có.
pub fn vietqr(bin: &str, account: &str, amount: Option<u64>, message: &str) -> Result<String> {
    if !(bin.len() == 6 && bin.chars().all(|c| c.is_ascii_digit())) {
        return Err(invalid("Chọn ngân hàng."));
    }
    let account: String = account.chars().filter(|c| !c.is_whitespace()).collect();
    if account.is_empty() {
        return Err(invalid("Nhập số tài khoản."));
    }
    if account.len() > 19 || !account.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(invalid("Số tài khoản chỉ gồm chữ số (hoặc chữ), tối đa 19 ký tự."));
    }
    let beneficiary = tlv("00", bin) + &tlv("01", &account);
    let merchant = tlv("00", "A000000727") + &tlv("01", &beneficiary) + &tlv("02", "QRIBFTTA");
    let mut s = tlv("00", "01") + &tlv("01", if amount.is_some() { "12" } else { "11" }) + &tlv("38", &merchant) + &tlv("53", "704");
    if let Some(a) = amount.filter(|a| *a > 0) {
        s += &tlv("54", &a.to_string());
    }
    s += &tlv("58", "VN");
    let msg = clean_message(message);
    if !msg.is_empty() {
        s += &tlv("62", &tlv("08", &msg));
    }
    s += "6304";
    let crc = crc16(s.as_bytes());
    Ok(format!("{s}{crc:04X}"))
}

fn wifi_escape(s: &str) -> String {
    s.chars().flat_map(|c| if matches!(c, '\\' | ';' | ',' | ':' | '"') { vec!['\\', c] } else { vec![c] }).collect()
}

fn vcard_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace(',', "\\,").replace(';', "\\;").replace('\n', "\\n")
}

fn money(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Nội dung mã + các dòng chú thích mặc định.
pub fn payload(a: &QrArgs) -> Result<(String, Vec<String>)> {
    match a.kind.unwrap_or(QrKind::Text) {
        QrKind::Text => {
            let t = a.text.trim();
            if t.is_empty() {
                return Err(invalid("Nhập đường link hoặc nội dung."));
            }
            Ok((t.to_string(), Vec::new()))
        }
        QrKind::Wifi => {
            if a.ssid.trim().is_empty() {
                return Err(invalid("Nhập tên Wi-Fi."));
            }
            let sec = match a.security.as_str() {
                "WEP" => "WEP",
                "nopass" => "nopass",
                _ => "WPA",
            };
            if sec != "nopass" && a.password.is_empty() {
                return Err(invalid("Nhập mật khẩu Wi-Fi (hoặc chọn Không mật khẩu)."));
            }
            let mut p = format!("WIFI:T:{sec};S:{};", wifi_escape(a.ssid.trim()));
            if sec != "nopass" {
                p += &format!("P:{};", wifi_escape(&a.password));
            }
            if a.hidden {
                p += "H:true;";
            }
            p += ";";
            let mut lines = vec![format!("Wi-Fi: {}", a.ssid.trim())];
            if sec != "nopass" {
                lines.push(format!("Mật khẩu: {}", a.password));
            }
            Ok((p, lines))
        }
        QrKind::Bank => {
            let bank = BANKS.iter().find(|(bin, short, _)| *bin == a.bank || short.eq_ignore_ascii_case(&a.bank));
            let (bin, short) = bank.map(|(b, s, _)| (*b, *s)).ok_or_else(|| invalid("Chọn ngân hàng."))?;
            let p = vietqr(bin, &a.account, a.amount, &a.message)?;
            let mut lines = Vec::new();
            if !a.account_name.trim().is_empty() {
                lines.push(vn::remove_diacritics(a.account_name.trim()).to_uppercase());
            }
            lines.push(format!("{short} · {}", a.account.trim()));
            if let Some(n) = a.amount.filter(|n| *n > 0) {
                lines.push(format!("Số tiền: {} đ", money(n)));
            }
            let msg = clean_message(&a.message);
            if !msg.is_empty() {
                lines.push(format!("Nội dung: {msg}"));
            }
            Ok((p, lines))
        }
        QrKind::Vcard => {
            if a.name.trim().is_empty() {
                return Err(invalid("Nhập họ tên."));
            }
            let full = vn::clean_spaces(&a.name);
            let (family, given) = match full.split_once(' ') {
                Some((f, rest)) => (f.to_string(), rest.to_string()),
                None => (String::new(), full.clone()),
            };
            let mut v = vec!["BEGIN:VCARD".to_string(), "VERSION:3.0".into(), format!("N:{};{};;;", vcard_escape(&family), vcard_escape(&given)), format!("FN:{}", vcard_escape(&full))];
            let opt = |k: &str, val: &str, v: &mut Vec<String>| {
                if !val.trim().is_empty() {
                    v.push(format!("{k}:{}", vcard_escape(val.trim())));
                }
            };
            opt("ORG", &a.org, &mut v);
            opt("TITLE", &a.title, &mut v);
            opt("TEL;TYPE=CELL", &a.phone, &mut v);
            opt("EMAIL", &a.email, &mut v);
            if !a.address.trim().is_empty() {
                v.push(format!("ADR;TYPE=WORK:;;{};;;;", vcard_escape(a.address.trim())));
            }
            opt("URL", &a.website, &mut v);
            v.push("END:VCARD".into());
            let mut lines = vec![full];
            if !a.title.trim().is_empty() || !a.org.trim().is_empty() {
                lines.push([a.title.trim(), a.org.trim()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · "));
            }
            Ok((v.join("\r\n"), lines))
        }
    }
}

fn matrix(p: &str) -> Result<(usize, Vec<bool>)> {
    // Mức M (15%) đủ chịu bẩn/nhăn khi in; nội dung dài thì hạ L cho đỡ dày.
    let code = QrCode::with_error_correction_level(p.as_bytes(), EcLevel::M)
        .or_else(|_| QrCode::with_error_correction_level(p.as_bytes(), EcLevel::L))
        .map_err(|_| invalid("Nội dung quá dài để tạo mã QR."))?;
    Ok((code.width(), code.to_colors().into_iter().map(|c| c == Color::Dark).collect()))
}

/// Ảnh PNG: mã QR (viền trắng 4 ô) + các dòng chú thích căn giữa bên dưới.
fn render_png(width: usize, dark: &[bool], lines: &[String]) -> Result<RgbImage> {
    let quiet = 4usize;
    let scale = (1000 / (width + 2 * quiet)).max(6);
    let side = (width + 2 * quiet) * scale;
    let font_data = if lines.is_empty() { None } else { crate::pdf::font::find_font_for(&lines.join(" ")).ok().map(|f| f.data) };
    let line_h = side / 16;
    let extra = if font_data.is_some() { lines.len() * line_h + line_h / 2 } else { 0 };
    let mut img = RgbImage::from_pixel(side as u32, (side + extra) as u32, Rgb([255, 255, 255]));
    for y in 0..width {
        for x in 0..width {
            if dark[y * width + x] {
                for dy in 0..scale {
                    for dx in 0..scale {
                        img.put_pixel(((x + quiet) * scale + dx) as u32, ((y + quiet) * scale + dy) as u32, Rgb([0, 0, 0]));
                    }
                }
            }
        }
    }
    if let Some(data) = font_data {
        let font = FontRef::try_from_slice(&data).map_err(|_| invalid("Không đọc được font của máy."))?;
        for (i, line) in lines.iter().enumerate() {
            // Dòng đầu (tên, tên Wi-Fi) to hơn một chút.
            let px = if i == 0 { line_h as f32 * 0.78 } else { line_h as f32 * 0.62 };
            let scaled = font.as_scaled(PxScale::from(px));
            let mut width_px = 0.0;
            let mut prev = None;
            let glyphs: Vec<_> = line
                .chars()
                .map(|c| {
                    let id = scaled.glyph_id(c);
                    if let Some(p) = prev {
                        width_px += scaled.kern(p, id);
                    }
                    let g = id.with_scale_and_position(PxScale::from(px), ab_glyph::point(width_px, 0.0));
                    width_px += scaled.h_advance(id);
                    prev = Some(id);
                    g
                })
                .collect();
            let left = ((side as f32 - width_px) / 2.0).max(scale as f32);
            let baseline = side as f32 - (quiet * scale) as f32 * 0.35 + (i as f32 + 0.8) * line_h as f32;
            for g in glyphs {
                if let Some(outline) = font.outline_glyph(g) {
                    let b = outline.px_bounds();
                    outline.draw(|gx, gy, cov| {
                        let x = left + b.min.x + gx as f32;
                        let y = baseline + b.min.y + gy as f32;
                        if x >= 0.0 && y >= 0.0 && (x as u32) < img.width() && (y as u32) < img.height() {
                            let p = img.get_pixel_mut(x as u32, y as u32);
                            let v = (255.0 * (1.0 - cov.clamp(0.0, 1.0))) as u8;
                            let v = v.min(p[0]);
                            *p = Rgb([v, v, v]);
                        }
                    });
                }
            }
        }
    }
    Ok(img)
}

fn render_svg(width: usize, dark: &[bool], lines: &[String]) -> String {
    let quiet = 4;
    let side = width + 2 * quiet;
    let line_h = side as f32 / 16.0;
    let h = side as f32 + if lines.is_empty() { 0.0 } else { lines.len() as f32 * line_h + line_h / 2.0 };
    let mut path = String::new();
    for y in 0..width {
        for x in 0..width {
            if dark[y * width + x] {
                path += &format!("M{} {}h1v1h-1z", x + quiet, y + quiet);
            }
        }
    }
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut text = String::new();
    for (i, l) in lines.iter().enumerate() {
        let size = if i == 0 { line_h * 0.78 } else { line_h * 0.62 };
        let y = side as f32 - quiet as f32 * 0.35 + (i as f32 + 0.8) * line_h;
        text += &format!(
            "<text x=\"{}\" y=\"{y:.2}\" font-family=\"Arial, Helvetica, sans-serif\" font-size=\"{size:.2}\" text-anchor=\"middle\"{}>{}</text>",
            side as f32 / 2.0,
            if i == 0 { " font-weight=\"bold\"" } else { "" },
            esc(l)
        );
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {side} {h:.2}\" width=\"{}\" height=\"{:.0}\" shape-rendering=\"crispEdges\"><rect width=\"100%\" height=\"100%\" fill=\"#fff\"/><path d=\"{path}\" fill=\"#000\"/>{text}</svg>",
        side * 10,
        h * 10.0
    )
}

pub fn make(a: QrArgs) -> Result<QrResult> {
    let (p, default_lines) = payload(&a)?;
    let lines: Vec<String> = match a.caption.trim() {
        "" => default_lines,
        "-" => Vec::new(),
        c => c.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect(),
    };
    let (width, dark) = matrix(&p)?;
    let png = render_png(width, &dark, &lines)?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    png.write_to(&mut bytes, image::ImageFormat::Png).map_err(|e| invalid(format!("Không tạo được ảnh: {e}")))?;
    let bytes = bytes.into_inner();
    let saved = match &a.out {
        Some(out) => {
            let svg = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
            let data = if svg { render_svg(width, &dark, &lines).into_bytes() } else { bytes.clone() };
            crate::output::atomic_write(out, &data)?;
            Some(out.clone())
        }
        None => None,
    };
    use base64::Engine as _;
    Ok(QrResult { payload: p, preview: format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)), saved, lines })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_the_ccitt_false_check_value() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn vietqr_layout_follows_napas() {
        let p = vietqr("970436", "0123456789", Some(150_000), "Thanh toán đơn #12").unwrap();
        assert!(p.starts_with("000201010212"), "{p}");
        assert!(p.contains("38540010A00000072701240006970436011001234567890208QRIBFTTA"), "{p}");
        assert!(p.contains("5303704") && p.contains("5406150000") && p.contains("5802VN"), "{p}");
        assert!(p.contains("62210817Thanh toan don 12"), "{p}");
        let (body, crc) = p.split_at(p.len() - 4);
        assert!(body.ends_with("6304"));
        assert_eq!(crc, format!("{:04X}", crc16(body.as_bytes())));
        // không số tiền → mã tĩnh 11, không có trường 54
        let s = vietqr("970436", "0123456789", None, "").unwrap();
        assert!(s.starts_with("000201010211") && !s.contains("5406"));
    }

    #[test]
    fn wifi_and_vcard_payloads() {
        let a = QrArgs { kind: Some(QrKind::Wifi), ssid: "Quán Cà Phê; 2".into(), password: "abc:123".into(), ..Default::default() };
        assert_eq!(payload(&a).unwrap().0, "WIFI:T:WPA;S:Quán Cà Phê\\; 2;P:abc\\:123;;");
        let v = QrArgs { kind: Some(QrKind::Vcard), name: "Nguyễn Văn An".into(), phone: "0912345678".into(), org: "Công ty ABC, chi nhánh 2".into(), ..Default::default() };
        let (p, lines) = payload(&v).unwrap();
        assert!(p.contains("N:Nguyễn;Văn An;;;") && p.contains("FN:Nguyễn Văn An") && p.contains("ORG:Công ty ABC\\, chi nhánh 2"), "{p}");
        assert_eq!(lines[0], "Nguyễn Văn An");
    }

    #[test]
    fn bank_list_is_complete_and_unique() {
        assert!(BANKS.len() >= 40);
        let mut bins: Vec<&str> = BANKS.iter().map(|b| b.0).collect();
        bins.sort_unstable();
        bins.dedup();
        assert_eq!(bins.len(), BANKS.len());
        assert!(BANKS.iter().any(|b| b.0 == "970436" && b.1 == "Vietcombank"));
    }
}
