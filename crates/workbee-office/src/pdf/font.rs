//! Nhúng font TrueType của máy vào PDF (Type0 / CIDFontType2, mã Identity-H) để vẽ chữ tiếng Việt
//! có dấu. Font chuẩn của PDF (Helvetica...) chỉ có bảng mã Latin-1 nên không vẽ được "MẬT", "Ư"...
//!
//! WHY nhúng nguyên file font: tự cắt font (subset) cần viết lại bảng glyf/loca; nhúng nguyên file
//! đơn giản và chắc chắn, đổi lại PDF nặng thêm vài trăm KB một lần cho cả tài liệu.

use std::collections::BTreeMap;
use std::path::PathBuf;

use lopdf::{dictionary, Document, Object, ObjectId, Stream, StringFormat};

use crate::error::{OfficeError, Result};

/// Font đậm có đủ chữ tiếng Việt, theo thứ tự ưu tiên trên từng hệ điều hành.
fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if cfg!(target_os = "windows") {
        let windir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        for name in [
            "arialbd.ttf",
            "timesbd.ttf",
            "tahomabd.ttf",
            "segoeuib.ttf",
            "arial.ttf",
        ] {
            out.push(windir.join("Fonts").join(name));
        }
    } else if cfg!(target_os = "macos") {
        for p in [
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "/Library/Fonts/Arial Bold.ttf",
            "/System/Library/Fonts/Supplemental/Times New Roman Bold.ttf",
            "/System/Library/Fonts/Supplemental/Tahoma Bold.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
        ] {
            out.push(PathBuf::from(p));
        }
    } else {
        for p in [
            "/usr/share/fonts/truetype/msttcorefonts/Arial_Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
        ] {
            out.push(PathBuf::from(p));
        }
    }
    out
}

/// Font đã đọc: dữ liệu file và các số đo cần cho PDF.
pub struct LoadedFont {
    pub data: Vec<u8>,
    pub name: String,
    units_per_em: f64,
    ascent: i16,
    descent: i16,
    cap_height: i16,
    bbox: [i16; 4],
}

impl LoadedFont {
    fn parse(data: Vec<u8>, fallback_name: &str) -> Option<LoadedFont> {
        let face = ttf_parser::Face::parse(&data, 0).ok()?;
        let name = face
            .names()
            .into_iter()
            .find(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME && n.is_unicode())
            .and_then(|n| n.to_string())
            .unwrap_or_else(|| fallback_name.to_string());
        let rect = face.global_bounding_box();
        let font = LoadedFont {
            name: name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect(),
            units_per_em: f64::from(face.units_per_em()),
            ascent: face.ascender(),
            descent: face.descender(),
            cap_height: face.capital_height().unwrap_or(face.ascender()),
            bbox: [rect.x_min, rect.y_min, rect.x_max, rect.y_max],
            data: Vec::new(),
        };
        Some(LoadedFont { data, ..font })
    }

    fn face(&self) -> ttf_parser::Face<'_> {
        ttf_parser::Face::parse(&self.data, 0).expect("đã kiểm khi nạp")
    }

    /// Font có đủ mọi ký tự (trừ khoảng trắng) của `text` không.
    pub fn covers(&self, text: &str) -> bool {
        let face = self.face();
        text.chars()
            .filter(|c| !c.is_whitespace())
            .all(|c| face.glyph_index(c).is_some())
    }

    /// Mã glyph và độ rộng (đơn vị 1/1000 em) cho từng ký tự.
    pub fn shape(&self, text: &str) -> Vec<(u16, char, f64)> {
        let face = self.face();
        text.chars()
            .map(|c| {
                let gid = face.glyph_index(c).unwrap_or(ttf_parser::GlyphId(0));
                let advance = face.glyph_hor_advance(gid).map_or(500.0, f64::from);
                (gid.0, c, advance * 1000.0 / self.units_per_em)
            })
            .collect()
    }

    fn scale(&self, v: i16) -> i64 {
        (f64::from(v) * 1000.0 / self.units_per_em).round() as i64
    }
}

/// Font đầu tiên trên máy vẽ được toàn bộ `text`. Không có thì báo lỗi rõ ràng.
pub fn find_font_for(text: &str) -> Result<LoadedFont> {
    for path in candidates() {
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if let Some(font) = LoadedFont::parse(data, &stem) {
            if font.covers(text) {
                return Ok(font);
            }
        }
    }
    Err(OfficeError::Invalid(
        "Không tìm thấy font có đủ chữ tiếng Việt trên máy (Arial, Liberation Sans, Noto Sans, DejaVu Sans) để vẽ chữ chìm.".into(),
    ))
}

/// Nhúng font vào tài liệu cho đúng các ký tự của `text`; trả Id đối tượng font Type0.
pub fn embed(doc: &mut Document, font: &LoadedFont, text: &str) -> ObjectId {
    let mut glyphs: BTreeMap<u16, (char, f64)> = BTreeMap::new();
    for (gid, c, width) in font.shape(text) {
        glyphs.entry(gid).or_insert((c, width));
    }
    let mut file = Stream::new(
        dictionary! { "Length1" => font.data.len() as i64 },
        font.data.clone(),
    );
    let _ = file.compress();
    let file_id = doc.add_object(file);
    let descriptor = doc.add_object(dictionary! {
        "Type" => "FontDescriptor",
        "FontName" => Object::Name(font.name.clone().into_bytes()),
        "Flags" => 32,
        "FontBBox" => font.bbox.iter().map(|v| Object::Integer(font.scale(*v))).collect::<Vec<_>>(),
        "ItalicAngle" => 0,
        "Ascent" => font.scale(font.ascent),
        "Descent" => font.scale(font.descent),
        "CapHeight" => font.scale(font.cap_height),
        "StemV" => 80,
        "FontFile2" => Object::Reference(file_id),
    });
    let mut widths: Vec<Object> = Vec::new();
    for (gid, (_, width)) in &glyphs {
        widths.push(Object::Integer(i64::from(*gid)));
        widths.push(Object::Array(vec![Object::Integer(width.round() as i64)]));
    }
    let cid_font = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "CIDFontType2",
        "BaseFont" => Object::Name(font.name.clone().into_bytes()),
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::String(b"Adobe".to_vec(), StringFormat::Literal),
            "Ordering" => Object::String(b"Identity".to_vec(), StringFormat::Literal),
            "Supplement" => 0,
        },
        "FontDescriptor" => Object::Reference(descriptor),
        "DW" => 1000,
        "W" => widths,
        "CIDToGIDMap" => "Identity",
    });
    let to_unicode = doc.add_object(Stream::new(
        lopdf::Dictionary::new(),
        to_unicode_cmap(&glyphs),
    ));
    doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type0",
        "BaseFont" => Object::Name(font.name.clone().into_bytes()),
        "Encoding" => "Identity-H",
        "DescendantFonts" => vec![Object::Reference(cid_font)],
        "ToUnicode" => Object::Reference(to_unicode),
    })
}

/// Bảng ToUnicode để chép/tìm được chữ chìm trong trình xem PDF.
fn to_unicode_cmap(glyphs: &BTreeMap<u16, (char, f64)>) -> Vec<u8> {
    let mut entries = String::new();
    let items: Vec<_> = glyphs.iter().collect();
    for chunk in items.chunks(100) {
        entries.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (gid, (c, _)) in chunk {
            let mut units = [0u16; 2];
            let hex: String = c
                .encode_utf16(&mut units)
                .iter()
                .map(|u| format!("{u:04X}"))
                .collect();
            entries.push_str(&format!("<{gid:04X}> <{hex}>\n"));
        }
        entries.push_str("endbfchar\n");
    }
    format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n{entries}endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n"
    )
    .into_bytes()
}

/// Chuỗi hex `<...>` của các glyph để dùng với toán tử `Tj`.
pub fn hex_glyphs(font: &LoadedFont, text: &str) -> (String, f64) {
    let shaped = font.shape(text);
    let width: f64 = shaped.iter().map(|(_, _, w)| w).sum();
    let hex: String = shaped
        .iter()
        .map(|(gid, _, _)| format!("{gid:04X}"))
        .collect();
    (format!("<{hex}>"), width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_vietnamese_capable_font_and_builds_cmap() {
        let Ok(font) = find_font_for("MẬT ƯỚC ĐỜI") else {
            // Máy thử không có font nào trong danh sách: bỏ qua, phần còn lại có test riêng.
            return;
        };
        assert!(font.covers("BẢN NHÁP"));
        let (hex, width) = hex_glyphs(&font, "MẬT");
        assert_eq!(hex.len(), 2 + 4 * 3);
        assert!(width > 1000.0);
        let mut doc = Document::with_version("1.7");
        let id = embed(&mut doc, &font, "MẬT");
        let type0 = doc.get_dictionary(id).unwrap();
        let cmap_id = type0.get(b"ToUnicode").unwrap().as_reference().unwrap();
        let cmap = doc.get_object(cmap_id).unwrap().as_stream().unwrap();
        let text = String::from_utf8(cmap.content.clone()).unwrap();
        assert!(text.contains("<1EAC>"), "thiếu Ậ trong ToUnicode: {text}");
    }
}
