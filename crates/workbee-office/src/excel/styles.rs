//! Part styles.xml và sharedStrings.xml của workbook.

use crate::error::Result;
use crate::package::Package;
use crate::xml::{Document, Element, Node};

use super::sheets::workbook_part;

const REL_STYLES: &str = "/styles";
const REL_SHARED_STRINGS: &str = "/sharedStrings";
const CT_STYLES: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml";
const NS_MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_STYLES_FULL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";

fn related_part(pkg: &Package, suffix: &str) -> Result<Option<String>> {
    let wb = workbook_part(pkg)?;
    Ok(pkg
        .relationships(&wb)?
        .into_iter()
        .find(|r| !r.external && r.rel_type.ends_with(suffix) && pkg.has(&r.target))
        .map(|r| r.target))
}

/// Part styles.xml nếu có.
pub fn styles_part(pkg: &Package) -> Result<Option<String>> {
    related_part(pkg, REL_STYLES)
}

/// Part sharedStrings.xml nếu có.
pub fn shared_strings_part(pkg: &Package) -> Result<Option<String>> {
    related_part(pkg, REL_SHARED_STRINGS)
}

/// Part styles.xml; file chưa có (hiếm, do phần mềm khác tạo) thì dựng bảng style tối thiểu hợp lệ.
pub fn ensure_styles(pkg: &mut Package) -> Result<String> {
    if let Some(part) = styles_part(pkg)? {
        return Ok(part);
    }
    let wb = workbook_part(pkg)?;
    let dir = wb.rsplit_once('/').map_or("", |(d, _)| d);
    let part = if dir.is_empty() {
        "styles.xml".to_string()
    } else {
        format!("{dir}/styles.xml")
    };
    let root = Element::new("styleSheet")
        .with_attr("xmlns", NS_MAIN)
        .with_child(
            Element::new("fonts").with_attr("count", "1").with_child(
                Element::new("font")
                    .with_child(Element::new("sz").with_attr("val", "11"))
                    .with_child(Element::new("name").with_attr("val", "Calibri")),
            ),
        )
        .with_child(
            Element::new("fills")
                .with_attr("count", "2")
                .with_child(Element::new("fill").with_child(Element::new("patternFill").with_attr("patternType", "none")))
                .with_child(Element::new("fill").with_child(Element::new("patternFill").with_attr("patternType", "gray125"))),
        )
        .with_child(
            Element::new("borders").with_attr("count", "1").with_child(
                Element::new("border")
                    .with_child(Element::new("left"))
                    .with_child(Element::new("right"))
                    .with_child(Element::new("top"))
                    .with_child(Element::new("bottom"))
                    .with_child(Element::new("diagonal")),
            ),
        )
        .with_child(
            Element::new("cellStyleXfs").with_attr("count", "1").with_child(
                Element::new("xf")
                    .with_attr("numFmtId", "0")
                    .with_attr("fontId", "0")
                    .with_attr("fillId", "0")
                    .with_attr("borderId", "0"),
            ),
        )
        .with_child(
            Element::new("cellXfs").with_attr("count", "1").with_child(
                Element::new("xf")
                    .with_attr("numFmtId", "0")
                    .with_attr("fontId", "0")
                    .with_attr("fillId", "0")
                    .with_attr("borderId", "0")
                    .with_attr("xfId", "0"),
            ),
        )
        .with_child(
            Element::new("cellStyles").with_attr("count", "1").with_child(
                Element::new("cellStyle")
                    .with_attr("name", "Normal")
                    .with_attr("xfId", "0")
                    .with_attr("builtinId", "0"),
            ),
        );
    pkg.set_xml(&part, &Document { root, prolog: Vec::new() });
    pkg.ensure_override(&part, CT_STYLES)?;
    let target = part.strip_prefix(&format!("{dir}/")).unwrap_or(&part).to_string();
    pkg.add_relationship(&wb, REL_STYLES_FULL, &target)?;
    Ok(part)
}

/// Cập nhật thuộc tính `count` theo số phần tử con thực có.
pub fn set_count(parent: &mut Element) {
    let n = parent.elements().count();
    if parent.attr("count").is_some() || n > 0 {
        parent.set_attr("count", n.to_string());
    }
}

/// Chữ hiển thị của một mục chuỗi (`si`, `is`, `text` của bình luận): ghép `t` trực tiếp và `r/t`,
/// bỏ phiên âm `rPh`.
pub fn string_item_text(item: &Element) -> String {
    let mut out = String::new();
    for e in item.elements() {
        match e.local() {
            "t" => out.push_str(&e.text()),
            "r" => {
                if let Some(t) = e.child("t") {
                    out.push_str(&t.text());
                }
            }
            _ => {}
        }
    }
    out
}

/// Thêm phần tử con và trả chỉ số (0-based) của nó trong số các phần tử cùng tên.
pub fn push_counted(parent: &mut Element, child: Element) -> usize {
    let index = parent.elements().count();
    parent.children.push(Node::Element(child));
    set_count(parent);
    index
}
