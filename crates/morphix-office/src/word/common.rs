//! Hàm dùng chung cho các việc Word: tìm part, đơn vị đo, đọc/ghi thuộc tính đoạn và chữ.

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::xml::{Document, Element, Node};

use super::schema;

pub const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const CT_BASE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.";

/// Kiểu quan hệ đầy đủ từ tên ngắn (`styles`, `settings`, `header`...).
pub fn rel_type(kind: &str) -> String {
    format!("{REL_BASE}{kind}")
}

/// ContentType đầy đủ từ tên ngắn (`styles`, `settings`, `header`...).
pub fn content_type(kind: &str) -> String {
    format!("{CT_BASE}{kind}+xml")
}

/// Part chính của tài liệu Word; báo lỗi rõ khi gói không phải Word.
pub fn main_part(pkg: &Package) -> Result<String> {
    let main = pkg.main_part()?;
    let ct = pkg.content_type(&main)?.unwrap_or_default();
    if !ct.contains("wordprocessingml") {
        return Err(OfficeError::Invalid(
            "File không phải tài liệu Word.".into(),
        ));
    }
    if !pkg.has(&main) {
        return Err(OfficeError::MissingPart { part: main });
    }
    Ok(main)
}

/// Các part mà `from` trỏ tới bằng quan hệ loại `kind`.
pub fn related(pkg: &Package, from: &str, kind: &str) -> Result<Vec<String>> {
    let wanted = rel_type(kind);
    Ok(pkg
        .relationships(from)?
        .into_iter()
        .filter(|r| r.rel_type == wanted && !r.external && pkg.has(&r.target))
        .map(|r| r.target)
        .collect())
}

pub fn related_one(pkg: &Package, from: &str, kind: &str) -> Result<Option<String>> {
    Ok(related(pkg, from, kind)?.into_iter().next())
}

/// Thư mục chứa part (`word/document.xml` → `word`).
pub fn part_dir(part: &str) -> &str {
    part.rsplit_once('/').map_or("", |(d, _)| d)
}

/// Part liên quan loại `kind`; chưa có thì tạo với phần tử gốc `root` và đăng ký quan hệ + ContentType.
pub fn ensure_related(
    pkg: &mut Package,
    from: &str,
    kind: &str,
    file_name: &str,
    root: Element,
) -> Result<String> {
    if let Some(part) = related_one(pkg, from, kind)? {
        return Ok(part);
    }
    let dir = part_dir(from);
    let part = if dir.is_empty() {
        file_name.to_string()
    } else {
        format!("{dir}/{file_name}")
    };
    pkg.set_xml(
        &part,
        &Document {
            root,
            prolog: Vec::new(),
        },
    );
    pkg.ensure_override(&part, &content_type(kind))?;
    pkg.add_relationship(from, &rel_type(kind), file_name)?;
    Ok(part)
}

/// Phần tử gốc mới cho part Word, khai báo namespace `w` và `r`.
pub fn new_root(name: &str) -> Element {
    Element::new(format!("w:{name}"))
        .with_attr("xmlns:w", NS_W)
        .with_attr("xmlns:r", NS_R)
}

/// `word/styles.xml`, tạo nếu thiếu.
pub fn ensure_styles(pkg: &mut Package, main: &str) -> Result<String> {
    ensure_related(pkg, main, "styles", "styles.xml", new_root("styles"))
}

/// `word/settings.xml`, tạo nếu thiếu.
pub fn ensure_settings(pkg: &mut Package, main: &str) -> Result<String> {
    ensure_related(pkg, main, "settings", "settings.xml", new_root("settings"))
}

/// Mọi "mạch chữ" của tài liệu: thân, header, footer, chú thích, bình luận.
pub fn story_parts(pkg: &Package, main: &str) -> Result<Vec<String>> {
    let mut parts = vec![main.to_string()];
    for kind in ["header", "footer", "footnotes", "endnotes", "comments"] {
        for part in related(pkg, main, kind)? {
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
    }
    Ok(parts)
}

/// Header/footer của tài liệu.
pub fn header_footer_parts(pkg: &Package, main: &str) -> Result<Vec<String>> {
    let mut parts = related(pkg, main, "header")?;
    parts.extend(related(pkg, main, "footer")?);
    Ok(parts)
}

/// cm → twip (1/1440 inch).
pub fn cm_to_twips(cm: f64) -> i64 {
    (cm * 1440.0 / 2.54).round() as i64
}

/// pt → twip.
pub fn pt_to_twips(pt: f64) -> i64 {
    (pt * 20.0).round() as i64
}

/// pt → nửa điểm (đơn vị của `w:sz`).
pub fn pt_to_half_points(pt: f64) -> i64 {
    (pt * 2.0).round() as i64
}

/// Phần tử `w:tên` với `w:val`.
pub fn w_val(name: &str, value: impl Into<String>) -> Element {
    Element::new(format!("w:{name}")).with_attr("w:val", value)
}

/// Thuộc tính bật/tắt kiểu `w:b`: có mặt mà không có `w:val` (hoặc `true`/`1`/`on`) là bật.
pub fn on_off(e: Option<&Element>) -> bool {
    match e {
        None => false,
        Some(e) => !matches!(e.attr_local("val"), Some("0" | "false" | "off")),
    }
}

/// `w:pPr` của đoạn, tạo ở đầu nếu thiếu.
pub fn ppr_mut(p: &mut Element) -> &mut Element {
    props_mut(p, "pPr")
}

/// `w:rPr` của run, tạo ở đầu nếu thiếu.
pub fn rpr_mut(r: &mut Element) -> &mut Element {
    props_mut(r, "rPr")
}

fn props_mut<'a>(e: &'a mut Element, name: &str) -> &'a mut Element {
    if e.child(name).is_none() {
        let full = e.sibling_name(name);
        e.children.insert(0, Node::Element(Element::new(full)));
    }
    e.child_mut(name).expect("vừa chèn")
}

/// Đặt (thay) phần tử con `name` trong `w:pPr` theo đúng thứ tự schema.
pub fn set_ppr_child(ppr: &mut Element, child: Element) {
    set_ordered(ppr, child, schema::PPR);
}

/// Đặt (thay) phần tử con trong `w:rPr` theo đúng thứ tự schema.
pub fn set_rpr_child(rpr: &mut Element, child: Element) {
    set_ordered(rpr, child, schema::RPR);
}

/// Thay con cùng tên cục bộ nếu có, không thì chèn đúng thứ tự.
pub fn set_ordered(parent: &mut Element, child: Element, order: &[&str]) {
    let name = child.local().to_string();
    if let Some(slot) = parent.children.iter_mut().find_map(|n| match n {
        Node::Element(e) if e.local() == name => Some(e),
        _ => None,
    }) {
        *slot = child;
    } else {
        parent.insert_ordered(child, order);
    }
}

/// Font cho mọi bảng chữ của run (Latin, phức hợp, Đông Á), bỏ font theo theme.
pub fn fonts_element(font: &str) -> Element {
    Element::new("w:rFonts")
        .with_attr("w:ascii", font)
        .with_attr("w:hAnsi", font)
        .with_attr("w:cs", font)
        .with_attr("w:eastAsia", font)
}

/// Đặt font và cỡ chữ vào một `w:rPr`.
pub fn set_font_size(rpr: &mut Element, font: &str, size_pt: f64) {
    set_rpr_child(rpr, fonts_element(font));
    let half = pt_to_half_points(size_pt).to_string();
    set_rpr_child(rpr, w_val("sz", half.clone()));
    set_rpr_child(rpr, w_val("szCs", half));
}

/// Thân tài liệu (`w:body`).
pub fn body_mut(doc: &mut Document) -> Result<&mut Element> {
    doc.root
        .child_mut("body")
        .ok_or_else(|| OfficeError::MissingPart {
            part: "w:body".into(),
        })
}

pub fn body(doc: &Document) -> Result<&Element> {
    doc.root
        .child("body")
        .ok_or_else(|| OfficeError::MissingPart {
            part: "w:body".into(),
        })
}

/// Phần tử có chứa thứ hiện ra trên trang (chữ, hình, tab, ký hiệu).
pub fn has_visible_content(e: &Element) -> bool {
    let mut found = false;
    e.walk(&mut |x| {
        if found {
            return;
        }
        match x.local() {
            "t" => found = !x.text().is_empty(),
            "drawing" | "pict" | "object" | "tab" | "sym" | "fldSimple" | "instrText" => {
                found = true
            }
            _ => {}
        }
    });
    found
}

/// Mọi đoạn văn `w:p` (kể cả trong bảng, textbox) của một cây, theo thứ tự tài liệu.
pub fn for_each_paragraph_mut(e: &mut Element, f: &mut dyn FnMut(&mut Element)) {
    for child in e.elements_mut() {
        if child.local() == "p" {
            f(child);
        }
        for_each_paragraph_mut(child, f);
    }
}

/// Mọi run `w:r` trong cây.
pub fn for_each_run_mut(e: &mut Element, f: &mut dyn FnMut(&mut Element)) {
    for child in e.elements_mut() {
        if child.local() == "r" {
            f(child);
        }
        for_each_run_mut(child, f);
    }
}

/// Đặt `xml:space="preserve"` khi chữ có khoảng trắng đầu/cuối (Word bỏ chúng nếu thiếu).
pub fn fix_space_attr(t: &mut Element) {
    let text = t.text();
    if text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) {
        t.set_attr("xml:space", "preserve");
    }
}

/// Run chỉ chứa chữ.
pub fn text_run(text: &str, rpr: Option<Element>) -> Element {
    let mut r = Element::new("w:r");
    if let Some(rpr) = rpr {
        r.children.push(Node::Element(rpr));
    }
    let mut t = Element::new("w:t").with_text(text);
    fix_space_attr(&mut t);
    r.children.push(Node::Element(t));
    r
}

/// Các run tạo một trường phức hợp (`begin`, mã trường, `separate`, kết quả, `end`).
pub fn field_runs(instr: &str, result: &str, rpr: Option<&Element>, dirty: bool) -> Vec<Element> {
    let run = |inner: Element| {
        let mut r = Element::new("w:r");
        if let Some(rpr) = rpr {
            r.children.push(Node::Element(rpr.clone()));
        }
        r.children.push(Node::Element(inner));
        r
    };
    let mut begin = Element::new("w:fldChar").with_attr("w:fldCharType", "begin");
    if dirty {
        begin.set_attr("w:dirty", "true");
    }
    let mut instr_el = Element::new("w:instrText").with_text(format!(" {instr} "));
    instr_el.set_attr("xml:space", "preserve");
    let mut out = vec![
        run(begin),
        run(instr_el),
        run(Element::new("w:fldChar").with_attr("w:fldCharType", "separate")),
    ];
    if !result.is_empty() {
        out.push(run(Element::new("w:t").with_text(result)));
    }
    out.push(run(
        Element::new("w:fldChar").with_attr("w:fldCharType", "end")
    ));
    out
}

/// Part `settings.xml`: đặt phần tử bật/tắt theo đúng thứ tự schema.
pub fn set_setting(settings: &mut Element, name: &str, on: bool) {
    if on {
        let el = Element::new(format!("w:{name}"));
        set_ordered(settings, el, schema::SETTINGS);
    } else {
        settings.remove_children(&[name]);
    }
}
