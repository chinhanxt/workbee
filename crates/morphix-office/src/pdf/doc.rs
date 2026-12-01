//! Thao tác cấu trúc PDF bằng lopdf: đọc/ghi, chọn trang, dựng lại cây trang, gộp tài liệu, vẽ thêm
//! lên trang (số trang, chữ chìm) và đặt tên file kết quả.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};

use crate::error::{OfficeError, Result};

/// Thuộc tính trang được kế thừa từ nút cha (PDF 1.7 §7.7.3.4).
const INHERITABLE: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

pub fn load(path: &Path) -> Result<Document> {
    let bytes = std::fs::read(path).map_err(|e| OfficeError::io(path, e))?;
    let doc = Document::load_mem(&bytes).map_err(|e| {
        OfficeError::Invalid(format!(
            "{} không phải PDF đọc được: {e}",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))
    })?;
    if doc.is_encrypted() {
        return Err(OfficeError::Invalid(format!(
            "{} có mật khẩu/khoá: hãy gỡ khoá trước.",
            path.file_name().unwrap_or_default().to_string_lossy()
        )));
    }
    Ok(doc)
}

/// Ghi PDF ra bytes (nén luồng nội dung mới).
pub fn to_bytes(doc: &mut Document) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    doc.save_to(&mut out)
        .map_err(|e| OfficeError::Invalid(format!("Không ghi được PDF: {e}")))?;
    Ok(out)
}

pub fn save(doc: &mut Document, path: &Path) -> Result<()> {
    let bytes = to_bytes(doc)?;
    crate::output::atomic_write(path, &bytes)
}

/// Đọc chuỗi trang "1-3,5,8-10" thành các nhóm (mỗi phần ngăn bởi dấu phẩy là một nhóm).
/// Trang đánh số từ 1; `last` là số trang của tài liệu (dùng cho kiểm tra và "5-" = tới hết).
pub fn parse_groups(spec: &str, last: u32) -> Result<Vec<Vec<u32>>> {
    let mut groups = Vec::new();
    for raw in spec.split([',', ';']) {
        let part = raw.trim();
        if part.is_empty() {
            continue;
        }
        let bad = || {
            OfficeError::Invalid(format!(
                "Không hiểu \"{part}\": nhập dạng 3 hoặc 3,5 hoặc 7-10."
            ))
        };
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => {
                let a: u32 = a.trim().parse().map_err(|_| bad())?;
                let b: u32 = if b.trim().is_empty() {
                    last
                } else {
                    b.trim().parse().map_err(|_| bad())?
                };
                (a, b)
            }
            None => {
                let a: u32 = part.parse().map_err(|_| bad())?;
                (a, a)
            }
        };
        if a == 0 || b == 0 || a > last || b > last {
            return Err(OfficeError::Invalid(format!(
                "Trang \"{part}\" vượt quá số trang của file ({last} trang)."
            )));
        }
        let group: Vec<u32> = if a <= b {
            (a..=b).collect()
        } else {
            (b..=a).rev().collect()
        };
        groups.push(group);
    }
    if groups.is_empty() {
        return Err(OfficeError::Invalid("Chưa nhập trang nào.".into()));
    }
    Ok(groups)
}

/// Tập trang (bỏ trùng, giữ thứ tự tăng).
pub fn parse_pages(spec: &str, last: u32) -> Result<BTreeSet<u32>> {
    Ok(parse_groups(spec, last)?.into_iter().flatten().collect())
}

/// Chép các thuộc tính kế thừa (Resources, MediaBox, CropBox, Rotate) xuống chính từng trang, để trang
/// vẫn đúng khi bị đưa sang cây trang khác.
pub fn flatten_inherited(doc: &mut Document) {
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for page_id in pages {
        let mut missing: Vec<(&[u8], Object)> = Vec::new();
        let Ok(page) = doc.get_dictionary(page_id) else {
            continue;
        };
        for key in INHERITABLE {
            if page.has(key) {
                continue;
            }
            let mut parent = page.get(b"Parent").and_then(Object::as_reference).ok();
            let mut guard = 0;
            while let Some(parent_id) = parent {
                guard += 1;
                if guard > 64 {
                    break;
                }
                let Ok(node) = doc.get_dictionary(parent_id) else {
                    break;
                };
                if let Ok(value) = node.get(key) {
                    missing.push((key, value.clone()));
                    break;
                }
                parent = node.get(b"Parent").and_then(Object::as_reference).ok();
            }
        }
        if let Ok(page) = doc.get_dictionary_mut(page_id) {
            for (key, value) in missing {
                page.set(key.to_vec(), value);
            }
        }
    }
}

/// Dựng lại cây trang chỉ gồm `pages` (số trang tính từ 1, theo đúng thứ tự cho trước; được lặp lại).
/// Bỏ mục lục/cấu trúc/nhãn trang vì chúng có thể trỏ tới trang không còn.
pub fn keep_pages(doc: &mut Document, pages: &[u32]) -> Result<()> {
    flatten_inherited(doc);
    let all = doc.get_pages();
    let mut kids: Vec<ObjectId> = Vec::with_capacity(pages.len());
    let mut used: BTreeSet<ObjectId> = BTreeSet::new();
    for number in pages {
        let id = *all
            .get(number)
            .ok_or_else(|| OfficeError::Invalid(format!("Không có trang {number}.")))?;
        // WHY nhân bản khi lặp: một đối tượng trang chỉ được có một cha trong cây.
        let id = if used.insert(id) {
            id
        } else {
            let copy = doc.get_object(id).map_err(pdf_err)?.clone();
            doc.add_object(copy)
        };
        kids.push(id);
    }
    install_page_tree(doc, &kids)?;
    let catalog = doc.catalog_mut().map_err(pdf_err)?;
    for key in [
        b"Outlines".as_slice(),
        b"StructTreeRoot",
        b"PageLabels",
        b"OpenAction",
    ] {
        catalog.remove(key);
    }
    doc.prune_objects();
    Ok(())
}

/// Thay cây trang của tài liệu bằng một nút Pages phẳng chứa `kids`.
fn install_page_tree(doc: &mut Document, kids: &[ObjectId]) -> Result<()> {
    let root_id = doc.new_object_id();
    for kid in kids {
        let page = doc.get_dictionary_mut(*kid).map_err(pdf_err)?;
        page.set("Parent", Object::Reference(root_id));
    }
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => kids.iter().map(|id| Object::Reference(*id)).collect::<Vec<_>>(),
        "Count" => kids.len() as i64,
    };
    doc.objects.insert(root_id, Object::Dictionary(pages));
    let catalog = doc.catalog_mut().map_err(pdf_err)?;
    catalog.set("Pages", Object::Reference(root_id));
    Ok(())
}

pub fn pdf_err(e: lopdf::Error) -> OfficeError {
    OfficeError::Invalid(format!("PDF lỗi: {e}"))
}

/// Gộp nhiều PDF (theo thứ tự) thành một tài liệu mới.
pub fn merge(paths: &[PathBuf]) -> Result<Document> {
    let mut merged = Document::with_version("1.7");
    let mut kids: Vec<ObjectId> = Vec::new();
    let mut next_id = 1u32;
    for path in paths {
        let mut doc = load(path)?;
        flatten_inherited(&mut doc);
        doc.renumber_objects_with(next_id);
        next_id = doc.max_id + 1;
        let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
        // Bỏ catalog và nút Pages cũ; giữ mọi đối tượng còn lại (trang, font, ảnh...).
        let skip: BTreeSet<ObjectId> = doc
            .objects
            .iter()
            .filter(|(_, obj)| {
                obj.as_dict()
                    .is_ok_and(|d| d.has_type(b"Catalog") || d.has_type(b"Pages"))
            })
            .map(|(id, _)| *id)
            .collect();
        for (id, object) in doc.objects {
            if !skip.contains(&id) {
                merged.objects.insert(id, object);
            }
        }
        kids.extend(page_ids);
    }
    if kids.is_empty() {
        return Err(OfficeError::Invalid(
            "Các file đã chọn không có trang nào.".into(),
        ));
    }
    merged.max_id = next_id;
    let pages_id = merged.new_object_id();
    for kid in &kids {
        if let Ok(page) = merged.get_dictionary_mut(*kid) {
            page.set("Parent", Object::Reference(pages_id));
        }
    }
    merged.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids.iter().map(|id| Object::Reference(*id)).collect::<Vec<_>>(),
            "Count" => kids.len() as i64,
        }),
    );
    let catalog_id = merged.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    });
    merged.trailer.set("Root", Object::Reference(catalog_id));
    merged.prune_objects();
    Ok(merged)
}

/// Hình học hiển thị của trang: khung (x0, y0, rộng, cao) theo toạ độ trang và góc xoay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageGeometry {
    pub x0: f64,
    pub y0: f64,
    pub width: f64,
    pub height: f64,
    pub rotate: i64,
}

impl PageGeometry {
    /// Kích thước như người xem thấy (đã tính xoay).
    pub fn visual_size(&self) -> (f64, f64) {
        if self.rotate % 180 == 0 {
            (self.width, self.height)
        } else {
            (self.height, self.width)
        }
    }

    /// Ma trận `cm` đưa toạ độ "như người xem thấy" (gốc dưới-trái) về toạ độ trang.
    pub fn visual_matrix(&self) -> [f64; 6] {
        let (x0, y0, w, h) = (self.x0, self.y0, self.width, self.height);
        match self.rotate.rem_euclid(360) {
            90 => [0.0, 1.0, -1.0, 0.0, x0 + w, y0],
            180 => [-1.0, 0.0, 0.0, -1.0, x0 + w, y0 + h],
            270 => [0.0, -1.0, 1.0, 0.0, x0, y0 + h],
            _ => [1.0, 0.0, 0.0, 1.0, x0, y0],
        }
    }
}

fn number(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(f64::from(*r)),
        _ => None,
    }
}

/// Hình học của trang (đã làm phẳng kế thừa). CropBox ưu tiên hơn MediaBox như trình xem.
pub fn page_geometry(doc: &Document, page_id: ObjectId) -> PageGeometry {
    let page = doc.get_dictionary(page_id).ok();
    let read_box = |key: &[u8]| -> Option<[f64; 4]> {
        let obj = page?.get(key).ok()?;
        let (_, obj) = doc.dereference(obj).ok()?;
        let arr = obj.as_array().ok()?;
        if arr.len() != 4 {
            return None;
        }
        let v: Vec<f64> = arr.iter().filter_map(number).collect();
        (v.len() == 4).then(|| {
            [
                v[0].min(v[2]),
                v[1].min(v[3]),
                v[0].max(v[2]),
                v[1].max(v[3]),
            ]
        })
    };
    let [x0, y0, x1, y1] = read_box(b"CropBox")
        .or_else(|| read_box(b"MediaBox"))
        .unwrap_or([0.0, 0.0, 595.0, 842.0]);
    let rotate = page
        .and_then(|p| p.get(b"Rotate").ok())
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|(_, o)| o.as_i64().ok())
        .unwrap_or(0)
        .rem_euclid(360);
    PageGeometry {
        x0,
        y0,
        width: x1 - x0,
        height: y1 - y0,
        rotate,
    }
}

/// Lấy từ điển con `key` của trang ở dạng trực tiếp để sửa được (tách khỏi đối tượng dùng chung).
fn page_subdict(doc: &Document, owner: &Dictionary, key: &[u8]) -> Dictionary {
    owner
        .get(key)
        .ok()
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|(_, o)| o.as_dict().ok().cloned())
        .unwrap_or_default()
}

/// Thêm tài nguyên (font, ExtGState) cho trang và vẽ `content` lên trên nội dung cũ.
/// Nội dung cũ được bọc trong `q ... Q` để trạng thái đồ hoạ của nó không ảnh hưởng phần vẽ thêm.
pub fn overlay(
    doc: &mut Document,
    page_id: ObjectId,
    fonts: &[(&str, ObjectId)],
    states: &[(&str, ObjectId)],
    content: Vec<u8>,
) -> Result<()> {
    let page = doc.get_dictionary(page_id).map_err(pdf_err)?.clone();
    let mut resources = page_subdict(doc, &page, b"Resources");
    let mut font_dict = page_subdict(doc, &resources, b"Font");
    for (name, id) in fonts {
        font_dict.set(name.as_bytes().to_vec(), Object::Reference(*id));
    }
    if !fonts.is_empty() {
        resources.set("Font", Object::Dictionary(font_dict));
    }
    let mut gs_dict = page_subdict(doc, &resources, b"ExtGState");
    for (name, id) in states {
        gs_dict.set(name.as_bytes().to_vec(), Object::Reference(*id));
    }
    if !states.is_empty() {
        resources.set("ExtGState", Object::Dictionary(gs_dict));
    }
    let mut contents: Vec<Object> = match page.get(b"Contents") {
        Ok(Object::Reference(id)) => match doc.get_object(*id) {
            // Contents có thể trỏ tới một mảng gián tiếp.
            Ok(Object::Array(arr)) => arr.clone(),
            _ => vec![Object::Reference(*id)],
        },
        Ok(Object::Array(arr)) => arr.clone(),
        _ => Vec::new(),
    };
    let open = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let mut tail = b"\nQ\n".to_vec();
    tail.extend_from_slice(&content);
    let mut tail_stream = Stream::new(Dictionary::new(), tail);
    let _ = tail_stream.compress();
    let close = doc.add_object(tail_stream);
    contents.insert(0, Object::Reference(open));
    contents.push(Object::Reference(close));
    let page = doc.get_dictionary_mut(page_id).map_err(pdf_err)?;
    page.set("Resources", Object::Dictionary(resources));
    page.set("Contents", Object::Array(contents));
    Ok(())
}

/// Font chuẩn Helvetica (không nhúng) cho chữ ASCII như "Trang 3/10".
pub fn helvetica(doc: &mut Document, bold: bool) -> ObjectId {
    doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => if bold { "Helvetica-Bold" } else { "Helvetica" },
        "Encoding" => "WinAnsiEncoding",
    })
}

/// Độ rộng chữ Helvetica (đơn vị 1/1000 cỡ chữ) cho các ký tự dùng trong số trang.
pub fn helvetica_width(text: &str) -> f64 {
    text.chars()
        .map(|c| match c {
            '0'..='9' | 'a' | 'n' | 'g' | 'e' | 'o' | 'p' | 'u' | 'h' | 'd' | 'b' | 'q' => 556.0,
            'T' => 611.0,
            'P' => 667.0,
            'r' => 333.0,
            't' | 'f' => 278.0,
            '/' | ' ' | '.' | ',' => 278.0,
            '-' => 333.0,
            'i' | 'l' => 222.0,
            'm' => 833.0,
            'A'..='Z' => 667.0,
            _ => 556.0,
        })
        .sum()
}

/// Chuỗi PDF literal có thoát `( ) \`.
pub fn pdf_literal(text: &str) -> String {
    let mut out = String::from("(");
    for c in text.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_ascii() => out.push(c),
            _ => out.push('?'),
        }
    }
    out.push(')');
    out
}

/// Số thực gọn cho luồng nội dung PDF.
pub fn f(x: f64) -> String {
    let s = format!("{x:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// Đường dẫn chưa có trên đĩa: `thư_mục/tên.đuôi`, trùng thì `tên (1).đuôi`...
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (1..10_000)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// File kết quả cạnh file gốc với hậu tố: `báo cáo.pdf` + `-nen` → `báo cáo-nen.pdf`.
pub fn sibling(input: &Path, suffix: &str, ext: &str) -> PathBuf {
    let dir = input.parent().unwrap_or_else(|| Path::new(""));
    let stem = input.file_stem().unwrap_or_default().to_string_lossy();
    unique_path(dir, &format!("{stem}{suffix}"), ext)
}

/// Dung lượng dễ đọc: 1,2 MB, 340 KB.
pub fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0).replace('.', ",")
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// PDF thử: `n` trang A4, mỗi trang in chữ "Page k".
    pub fn sample(n: u32) -> Document {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font = helvetica(&mut doc, false);
        let mut kids = Vec::new();
        for k in 1..=n {
            let content = format!("BT /F1 24 Tf 72 700 Td (Page {k}) Tj ET");
            let content_id = doc.add_object(Stream::new(Dictionary::new(), content.into_bytes()));
            let page = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => Object::Reference(pages_id),
                "Contents" => Object::Reference(content_id),
            });
            kids.push(Object::Reference(page));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => n as i64,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => Object::Reference(font) } },
            }),
        );
        let catalog = doc.add_object(
            dictionary! { "Type" => "Catalog", "Pages" => Object::Reference(pages_id) },
        );
        doc.trailer.set("Root", Object::Reference(catalog));
        doc
    }

    pub fn page_texts(doc: &Document) -> Vec<String> {
        doc.get_pages()
            .into_values()
            .map(|id| String::from_utf8_lossy(&doc.get_page_content(id)).into_owned())
            .collect()
    }

    #[test]
    fn parses_page_groups() {
        assert_eq!(
            parse_groups("1-3, 5,8-", 9).unwrap(),
            vec![vec![1, 2, 3], vec![5], vec![8, 9]]
        );
        assert!(parse_groups("0", 3).is_err());
        assert!(parse_groups("4", 3).is_err());
        assert!(parse_groups("", 3).is_err());
        assert_eq!(
            parse_pages("3,1-2,2", 3)
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
    }

    #[test]
    fn keep_pages_reorders_and_flattens_inherited_attributes() {
        let mut doc = sample(4);
        keep_pages(&mut doc, &[3, 1]).unwrap();
        let bytes = to_bytes(&mut doc).unwrap();
        let back = Document::load_mem(&bytes).unwrap();
        let texts = page_texts(&back);
        assert_eq!(texts.len(), 2);
        assert!(texts[0].contains("Page 3"));
        assert!(texts[1].contains("Page 1"));
        let first = *back.get_pages().get(&1).unwrap();
        let page = back.get_dictionary(first).unwrap();
        assert!(page.has(b"MediaBox") && page.has(b"Resources"));
    }

    #[test]
    fn merge_keeps_every_page_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.pdf");
        let b = dir.path().join("b.pdf");
        save(&mut sample(2), &a).unwrap();
        save(&mut sample(3), &b).unwrap();
        let mut merged = merge(&[a, b]).unwrap();
        let bytes = to_bytes(&mut merged).unwrap();
        let back = Document::load_mem(&bytes).unwrap();
        let texts = page_texts(&back);
        assert_eq!(texts.len(), 5);
        assert!(
            texts[1].contains("Page 2")
                && texts[2].contains("Page 1")
                && texts[4].contains("Page 3")
        );
    }

    #[test]
    fn visual_matrix_maps_bottom_left_for_each_rotation() {
        let g = |rotate| PageGeometry {
            x0: 0.0,
            y0: 0.0,
            width: 600.0,
            height: 800.0,
            rotate,
        };
        let apply =
            |m: [f64; 6], u: f64, v: f64| (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]);
        // Gốc nhìn thấy (0,0) khi trang xoay 90° là góc trên-trái của trang gốc (0, 0)→(600, 0)?
        assert_eq!(apply(g(0).visual_matrix(), 10.0, 20.0), (10.0, 20.0));
        assert_eq!(g(90).visual_size(), (800.0, 600.0));
        // Xoay 90° theo chiều kim đồng hồ: góc dưới-trái nhìn thấy là góc dưới-phải của trang gốc.
        assert_eq!(apply(g(90).visual_matrix(), 0.0, 0.0), (600.0, 0.0));
        assert_eq!(apply(g(180).visual_matrix(), 0.0, 0.0), (600.0, 800.0));
        assert_eq!(apply(g(270).visual_matrix(), 0.0, 0.0), (0.0, 800.0));
    }

    #[test]
    fn number_formatting_is_compact() {
        assert_eq!(f(12.0), "12");
        assert_eq!(f(0.5), "0.5");
        assert_eq!(f(-0.0001), "0");
        assert_eq!(pdf_literal("a(b)\\"), "(a\\(b\\)\\\\)");
    }
}
