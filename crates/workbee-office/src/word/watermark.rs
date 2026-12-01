//! Chữ chìm kiểu Word (Thiết kế → Watermark): WordArt chữ chéo, bán trong suốt, đặt trong header
//! của mọi section nên hiện ở mọi trang. Dùng đúng mã VML Word sinh ra (`PowerPlusWaterMarkObject`)
//! để Word nhận ra và gỡ được bằng nút "Remove Watermark", LibreOffice cũng hiển thị được.

use std::collections::BTreeSet;

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::Outcome;
use crate::xml::{Document, Element, Node};

use super::common::{body_mut, content_type, main_part, new_root, part_dir, rel_type, related};
use super::schema;
use super::sections::{ensure_body_sect, for_each_sect_mut};

/// Tiền tố id của shape chữ chìm trong Word.
const SHAPE_PREFIX: &str = "PowerPlusWaterMarkObject";

#[derive(Debug, Clone, PartialEq)]
pub struct WatermarkStyle {
    pub text: String,
    /// 0–1.
    pub opacity: f64,
    /// `#rrggbb`.
    pub color: String,
    pub font: String,
    /// Cỡ chữ (pt); `None` = tự co theo độ dài chữ.
    pub font_size: Option<f64>,
}

impl Default for WatermarkStyle {
    fn default() -> Self {
        WatermarkStyle {
            text: "BẢN NHÁP".into(),
            opacity: 0.5,
            color: "#c0c0c0".into(),
            font: "Times New Roman".into(),
            font_size: None,
        }
    }
}

/// Kích thước khung WordArt (pt): chữ được kéo giãn cho vừa khung nên khung phải theo tỉ lệ độ dài chữ.
fn shape_size(text: &str, font_size: Option<f64>) -> (f64, f64) {
    let chars = text.chars().count().max(1) as f64;
    let aspect = 0.62 * chars;
    match font_size {
        Some(size) => {
            let h = size.clamp(12.0, 300.0);
            (h * aspect, h)
        }
        None => {
            let mut w = 470.0;
            let mut h = w / aspect;
            if h > 170.0 {
                h = 170.0;
                w = h * aspect;
            }
            (w, h)
        }
    }
}

const SHAPETYPE: &str = r##"<v:shapetype id="_x0000_t136" coordsize="21600,21600" o:spt="136" adj="10800" path="m@7,l@8,m@5,21600l@6,21600e"><v:formulas><v:f eqn="sum #0 0 10800"/><v:f eqn="prod #0 2 1"/><v:f eqn="sum 21600 0 @1"/><v:f eqn="sum 0 0 @2"/><v:f eqn="sum 21600 0 @3"/><v:f eqn="if @0 @3 0"/><v:f eqn="if @0 21600 @1"/><v:f eqn="if @0 0 @2"/><v:f eqn="if @0 @4 21600"/><v:f eqn="mid @5 @6"/><v:f eqn="mid @8 @5"/><v:f eqn="mid @7 @8"/><v:f eqn="mid @6 @7"/><v:f eqn="sum @6 0 @5"/></v:formulas><v:path textpathok="t" o:connecttype="custom" o:connectlocs="@9,0;@10,10800;@11,21600;@12,10800" o:connectangles="270,180,90,0"/><v:textpath on="t" fitshape="t"/><v:handles><v:h position="#0,bottomRight" xrange="6629,14971"/></v:handles><o:lock v:ext="edit" text="t" shapetype="t"/></v:shapetype>"##;

/// Lần chạy `w:r` chứa WordArt chữ chìm.
fn watermark_run(style: &WatermarkStyle, index: usize) -> Result<Element> {
    let (w, h) = shape_size(&style.text, style.font_size);
    let snippet = format!(
        r##"<w:r><w:rPr><w:noProof/></w:rPr><w:pict>{SHAPETYPE}<v:shape id="{SHAPE_PREFIX}{index}" o:spid="_x0000_s{spid}" type="#_x0000_t136" style="position:absolute;margin-left:0;margin-top:0;width:{w:.1}pt;height:{h:.1}pt;rotation:315;z-index:-251654144;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin" o:allowincell="f" stroked="f"><v:fill opacity="{opacity:.2}"/><v:textpath style="font-size:1pt"/><w10:wrap anchorx="margin" anchory="margin"/></v:shape></w:pict></w:r>"##,
        spid = 2049 + index,
        opacity = style.opacity.clamp(0.03, 1.0),
    );
    let mut run = Document::parse(snippet.as_bytes(), "watermark")?.root;
    run.walk_mut(&mut |e| {
        if e.name == "v:shape" {
            e.set_attr("fillcolor", style.color.clone());
        }
        if e.name == "v:textpath" && e.attr("style").is_some() {
            e.set_attr(
                "style",
                format!("font-family:\"{}\";font-size:1pt", style.font),
            );
            e.set_attr("string", style.text.clone());
        }
    });
    Ok(run)
}

fn declare_vml_namespaces(root: &mut Element) {
    for (prefix, uri) in [
        ("v", "urn:schemas-microsoft-com:vml"),
        ("o", "urn:schemas-microsoft-com:office:office"),
        ("w10", "urn:schemas-microsoft-com:office:word"),
    ] {
        let key = format!("xmlns:{prefix}");
        if root.attr(&key).is_none() {
            root.set_attr(key, uri);
        }
    }
}

fn is_watermark_run(run: &Element) -> bool {
    run.local() == "r"
        && !run
            .descendants("shape")
            .into_iter()
            .filter(|s| s.attr("id").is_some_and(|id| id.starts_with(SHAPE_PREFIX)))
            .collect::<Vec<_>>()
            .is_empty()
}

/// Xoá mọi run chữ chìm trong cây; trả số run đã xoá.
fn strip_watermarks(e: &mut Element) -> usize {
    let before = e.children.len();
    e.children
        .retain(|n| !matches!(n, Node::Element(c) if is_watermark_run(c)));
    let mut removed = before - e.children.len();
    for child in e.elements_mut() {
        removed += strip_watermarks(child);
    }
    removed
}

/// Tên file header mới chưa dùng trong thư mục của part chính.
fn new_header_part(pkg: &Package, main: &str) -> (String, String) {
    let dir = part_dir(main);
    (1..)
        .map(|n| {
            let file = format!("header{n}.xml");
            let full = if dir.is_empty() {
                file.clone()
            } else {
                format!("{dir}/{file}")
            };
            (file, full)
        })
        .find(|(_, full)| !pkg.has(full))
        .expect("luôn có tên trống")
}

/// Tạo header rỗng (một đoạn) và trả Id quan hệ.
fn create_header(pkg: &mut Package, main: &str) -> Result<String> {
    let (file, part) = new_header_part(pkg, main);
    let root = new_root("hdr").with_child(Element::new("w:p"));
    pkg.set_xml(
        &part,
        &Document {
            root,
            prolog: Vec::new(),
        },
    );
    pkg.ensure_override(&part, &content_type("header"))?;
    pkg.add_relationship(main, &rel_type("header"), &file)
}

fn even_and_odd(pkg: &Package, main: &str) -> Result<bool> {
    let Some(settings) = related(pkg, main, "settings")?.into_iter().next() else {
        return Ok(false);
    };
    let doc = pkg.xml(&settings)?;
    Ok(doc
        .root
        .child("evenAndOddHeaders")
        .is_some_and(|e| !matches!(e.attr("w:val"), Some("0" | "false" | "off"))))
}

/// Chèn chữ chìm vào mọi header (tạo header cho section đầu nếu thiếu). Chữ chìm cũ được thay.
pub fn add_watermark(pkg: &mut Package, style: &WatermarkStyle) -> Result<Outcome> {
    if style.text.trim().is_empty() {
        return Err(OfficeError::Invalid("Nhập chữ chìm.".into()));
    }
    let main = main_part(pkg)?;
    let even = even_and_odd(pkg, &main)?;
    let mut doc = pkg.xml(&main)?;
    // Section đầu phải có header cho mọi kiểu trang đang dùng; section sau thiếu thì kế thừa section trước.
    let mut needed: Vec<&'static str> = Vec::new();
    {
        let body = body_mut(&mut doc)?;
        ensure_body_sect(body);
        let mut first = true;
        for_each_sect_mut(body, &mut |sect| {
            if !first {
                return;
            }
            first = false;
            let has = |kind: &str| {
                sect.children_named("headerReference")
                    .any(|r| r.attr("w:type").unwrap_or("default") == kind)
            };
            if !has("default") {
                needed.push("default");
            }
            if sect
                .child("titlePg")
                .is_some_and(|t| !matches!(t.attr("w:val"), Some("0" | "false" | "off")))
                && !has("first")
            {
                needed.push("first");
            }
            if even && !has("even") {
                needed.push("even");
            }
        });
    }
    let mut created = Vec::new();
    for kind in &needed {
        created.push((*kind, create_header(pkg, &main)?));
    }
    if !created.is_empty() {
        let body = body_mut(&mut doc)?;
        let mut first = true;
        for_each_sect_mut(body, &mut |sect| {
            if !first {
                return;
            }
            first = false;
            for (kind, id) in &created {
                sect.insert_ordered(
                    Element::new("w:headerReference")
                        .with_attr("w:type", *kind)
                        .with_attr("r:id", id.clone()),
                    schema::SECTPR,
                );
            }
        });
        pkg.set_xml(&main, &doc);
    }
    let headers: BTreeSet<String> = related(pkg, &main, "header")?.into_iter().collect();
    for (index, part) in headers.iter().enumerate() {
        let run = watermark_run(style, index + 1)?;
        pkg.edit_xml(part, |hdr| {
            declare_vml_namespaces(&mut hdr.root);
            strip_watermarks(&mut hdr.root);
            if hdr.root.child("p").is_none() {
                hdr.root
                    .children
                    .insert(0, Node::Element(Element::new("w:p")));
            }
            let p = hdr.root.child_mut("p").expect("vừa bảo đảm có");
            let at = usize::from(p.child("pPr").is_some_and(
                |_| matches!(p.children.first(), Some(Node::Element(e)) if e.local() == "pPr"),
            ));
            p.children.insert(at, Node::Element(run));
            Ok(())
        })?;
    }
    Ok(Outcome::modified(format!(
        "Đã chèn chữ chìm \"{}\" vào {} đầu trang ({} đầu trang mới).",
        style.text.trim(),
        headers.len(),
        created.len()
    )))
}

/// Gỡ mọi chữ chìm kiểu Word (do Workbee hoặc chính Word chèn).
pub fn remove_watermark(pkg: &mut Package) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let mut removed = 0;
    for part in related(pkg, &main, "header")? {
        let mut doc = pkg.xml(&part)?;
        let n = strip_watermarks(&mut doc.root);
        if n > 0 {
            removed += n;
            pkg.set_xml(&part, &doc);
        }
    }
    if removed == 0 {
        return Ok(Outcome::unchanged("Không có chữ chìm nào trong file."));
    }
    Ok(Outcome::modified(format!(
        "Đã gỡ chữ chìm ở {removed} đầu trang."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn docx(document: &str, extra: &[(&str, &str)], rels: &str) -> Package {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opt = zip::write::SimpleFileOptions::default();
        let mut put = |name: &str, body: &str| {
            zip.start_file(name, opt).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        };
        put(
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
        );
        put(
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        );
        put("word/document.xml", document);
        put("word/_rels/document.xml.rels", rels);
        for (name, body) in extra {
            put(name, body);
        }
        let bytes = zip.finish().unwrap().into_inner();
        Package::from_bytes(&bytes, std::path::Path::new("t.docx")).unwrap()
    }

    const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

    #[test]
    fn adds_header_when_missing_and_replaces_on_second_run() {
        let document = format!(
            r#"<w:document {W}><w:body><w:p><w:r><w:t>Nội dung</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#
        );
        let mut pkg = docx(
            &document,
            &[],
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#,
        );
        let style = WatermarkStyle {
            text: "MẬT".into(),
            ..WatermarkStyle::default()
        };
        add_watermark(&mut pkg, &style).unwrap();
        add_watermark(&mut pkg, &style).unwrap();
        let headers = related(&pkg, "word/document.xml", "header").unwrap();
        assert_eq!(headers.len(), 1);
        let hdr = pkg.xml(&headers[0]).unwrap();
        let shapes: Vec<_> = hdr.root.descendants("shape");
        assert_eq!(shapes.len(), 1, "chạy lại phải thay, không chồng");
        assert_eq!(
            hdr.root
                .descendants("textpath")
                .iter()
                .filter_map(|t| t.attr("string"))
                .collect::<Vec<_>>(),
            ["MẬT"]
        );
        assert!(hdr.root.attr("xmlns:v").is_some());
        let doc = pkg.xml("word/document.xml").unwrap();
        assert_eq!(doc.root.descendants("headerReference").len(), 1);
        assert_eq!(
            remove_watermark(&mut pkg).unwrap(),
            Outcome::modified("Đã gỡ chữ chìm ở 1 đầu trang.")
        );
        assert!(pkg
            .xml(&headers[0])
            .unwrap()
            .root
            .descendants("shape")
            .is_empty());
    }

    #[test]
    fn shape_size_follows_text_length() {
        let (w1, h1) = shape_size("MẬT", None);
        let (w2, h2) = shape_size("LƯU HÀNH NỘI BỘ", None);
        assert!(h1 <= 170.0 && w2 <= 470.1);
        assert!(w1 / h1 < w2 / h2);
    }
}
