//! Section: đếm, xoá Section Break, đổi hướng giấy, xoay một số trang.

use std::collections::BTreeMap;

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{
    Margins, Orientation, Outcome, Paper, WordOrientationOptions, WordRotatePagesOptions,
};
use crate::xml::{Element, Node};

use super::common::{body, body_mut, cm_to_twips, has_visible_content, main_part};
use super::common::{ppr_mut, set_ppr_child};
use super::pages::{
    block_indices, insert_section_break, page_map, paragraph_sect, parse_page_list,
    section_breaks_page,
};
use super::schema;

/// Thuộc tính tạm đánh dấu khối mở đầu/kết thúc vùng trang cần xoay; bị xoá trước khi ghi.
const MARK: &str = "workbee-rot";

/// Mọi `w:sectPr` của thân theo thứ tự (Section Break trong đoạn, rồi `w:sectPr` cuối thân).
pub fn for_each_sect_mut(body: &mut Element, f: &mut dyn FnMut(&mut Element)) {
    for node in body.children.iter_mut() {
        let Node::Element(e) = node else { continue };
        if e.local() == "sectPr" {
            f(e);
        } else if e.local() == "p" {
            if let Some(sect) = e.child_mut("pPr").and_then(|ppr| ppr.child_mut("sectPr")) {
                f(sect);
            }
        }
    }
}

/// Số section của thân tài liệu.
pub fn section_count(body: &Element) -> usize {
    let breaks = body
        .elements()
        .filter(|e| e.local() == "p" && paragraph_sect(e).is_some())
        .count();
    breaks + 1
}

/// Đảm bảo thân có `w:sectPr` cuối (Word luôn ghi nó; file do công cụ khác tạo có thể thiếu).
pub fn ensure_body_sect(body: &mut Element) {
    if body.child("sectPr").is_none() {
        body.children.push(Node::Element(
            Element::new("w:sectPr")
                .with_child(
                    Element::new("w:pgSz")
                        .with_attr("w:w", "11906")
                        .with_attr("w:h", "16838"),
                )
                .with_child(
                    Element::new("w:pgMar")
                        .with_attr("w:top", "1134")
                        .with_attr("w:right", "1134")
                        .with_attr("w:bottom", "1134")
                        .with_attr("w:left", "1701")
                        .with_attr("w:header", "720")
                        .with_attr("w:footer", "720")
                        .with_attr("w:gutter", "0"),
                ),
        ));
    }
}

fn twips_attr(e: &Element, key: &str) -> Option<i64> {
    e.attr(key)
        .and_then(|v| v.parse::<f64>().ok())
        .map(|v| v as i64)
}

/// `w:pgSz` của section, tạo khổ A4 dọc nếu thiếu.
fn pg_sz(sect: &mut Element) -> &mut Element {
    if sect.child("pgSz").is_none() {
        sect.insert_ordered(
            Element::new("w:pgSz")
                .with_attr("w:w", "11906")
                .with_attr("w:h", "16838"),
            schema::SECTPR,
        );
    }
    sect.child_mut("pgSz").expect("vừa chèn")
}

/// Đặt hướng giấy, đổi chiều rộng/cao cho khớp.
pub fn set_orientation(sect: &mut Element, orientation: Orientation) {
    let sz = pg_sz(sect);
    let w = twips_attr(sz, "w:w").unwrap_or(11906);
    let h = twips_attr(sz, "w:h").unwrap_or(16838);
    let (short, long) = (w.min(h), w.max(h));
    match orientation {
        Orientation::Landscape => {
            sz.set_attr("w:w", long.to_string());
            sz.set_attr("w:h", short.to_string());
            sz.set_attr("w:orient", "landscape");
        }
        Orientation::Portrait => {
            sz.set_attr("w:w", short.to_string());
            sz.set_attr("w:h", long.to_string());
            sz.remove_attr("w:orient");
        }
    }
}

/// Hướng hiện tại của section.
pub fn orientation_of(sect: &Element) -> Orientation {
    match sect.child("pgSz") {
        Some(sz) => {
            let w = twips_attr(sz, "w:w").unwrap_or(11906);
            let h = twips_attr(sz, "w:h").unwrap_or(16838);
            if sz.attr_local("orient") == Some("landscape") || w > h {
                Orientation::Landscape
            } else {
                Orientation::Portrait
            }
        }
        None => Orientation::Portrait,
    }
}

/// Đặt khổ giấy, giữ hướng hiện tại của section.
pub fn set_paper(sect: &mut Element, paper: Paper) {
    let (Some((w, h)), Some(code)) = (paper.twips(), paper.code()) else {
        return;
    };
    let orientation = orientation_of(sect);
    let sz = pg_sz(sect);
    sz.set_attr("w:w", w.to_string());
    sz.set_attr("w:h", h.to_string());
    sz.set_attr("w:code", code.to_string());
    set_orientation(sect, orientation);
}

/// `w:pgMar` của section, tạo nếu thiếu.
pub fn pg_mar(sect: &mut Element) -> &mut Element {
    if sect.child("pgMar").is_none() {
        sect.insert_ordered(
            Element::new("w:pgMar")
                .with_attr("w:top", "1134")
                .with_attr("w:right", "1134")
                .with_attr("w:bottom", "1134")
                .with_attr("w:left", "1701")
                .with_attr("w:header", "720")
                .with_attr("w:footer", "720")
                .with_attr("w:gutter", "0"),
            schema::SECTPR,
        );
    }
    sect.child_mut("pgMar").expect("vừa chèn")
}

/// Đặt lề (cm). Lề giữ nguyên ý nghĩa: Trái vẫn là Trái kể cả khi khổ ngang.
pub fn set_margins(sect: &mut Element, m: &Margins) {
    let mar = pg_mar(sect);
    mar.set_attr("w:top", cm_to_twips(m.top).to_string());
    mar.set_attr("w:bottom", cm_to_twips(m.bottom).to_string());
    mar.set_attr("w:left", cm_to_twips(m.left).to_string());
    mar.set_attr("w:right", cm_to_twips(m.right).to_string());
    for (key, default) in [("w:header", "720"), ("w:footer", "720"), ("w:gutter", "0")] {
        if mar.attr(key).is_none() {
            mar.set_attr(key, default);
        }
    }
}

/// Bỏ mọi Section Break trong thân. Section Break sang trang mới được thay bằng ngắt trang
/// (`pageBreakBefore` ở đoạn sau, hoặc ngắt trang cuối đoạn khi sau nó là bảng) để các trang vẫn
/// tách như cũ. Đoạn chỉ để mang Section Break thì bỏ. Trả số đã bỏ.
pub fn strip_section_breaks(body: &mut Element) -> usize {
    let mut removed = 0;
    let mut i = 0;
    while i < body.children.len() {
        let page = match &body.children[i] {
            Node::Element(e) if e.local() == "p" => paragraph_sect(e).map(section_breaks_page),
            _ => None,
        };
        let Some(page) = page else {
            i += 1;
            continue;
        };
        removed += 1;
        let next =
            (i + 1..body.children.len()).find(|&j| matches!(body.children[j], Node::Element(_)));
        let next_kind = next.and_then(|j| match &body.children[j] {
            Node::Element(e) => Some(e.local().to_string()),
            _ => None,
        });
        let mut keep_with_break = false;
        if page {
            match (next, next_kind.as_deref()) {
                (Some(j), Some("p")) => {
                    if let Node::Element(n) = &mut body.children[j] {
                        set_ppr_child(ppr_mut(n), Element::new("w:pageBreakBefore"));
                    }
                }
                (Some(_), Some(kind)) if kind != "sectPr" => keep_with_break = true,
                _ => {}
            }
        }
        let Node::Element(e) = &mut body.children[i] else {
            unreachable!()
        };
        if let Some(ppr) = e.child_mut("pPr") {
            ppr.remove_children(&["sectPr"]);
        }
        if keep_with_break {
            e.children.push(Node::Element(
                Element::new("w:r").with_child(Element::new("w:br").with_attr("w:type", "page")),
            ));
        }
        // WHY: đoạn trống chỉ mang Section Break sẽ thành một dòng trắng thừa nếu giữ lại.
        let empty = !has_visible_content(e)
            && !e.elements().any(|c| {
                !matches!(
                    c.local(),
                    "pPr" | "proofErr" | "bookmarkStart" | "bookmarkEnd"
                )
            });
        if empty {
            body.children.remove(i);
        } else {
            i += 1;
        }
    }
    removed
}

fn orientation_name(o: Orientation) -> &'static str {
    match o {
        Orientation::Portrait => "khổ dọc",
        Orientation::Landscape => "khổ ngang",
    }
}

pub fn count_sections(pkg: &mut Package) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let doc = pkg.xml(&main)?;
    let n = section_count(body(&doc)?);
    Ok(Outcome::unchanged(format!("Có {n} section.")))
}

pub fn remove_sections(pkg: &mut Package) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let mut doc = pkg.xml(&main)?;
    let body = body_mut(&mut doc)?;
    let before = section_count(body);
    if before <= 1 {
        return Ok(Outcome::unchanged(
            "File chỉ có 1 section (không có Section Break nào).",
        ));
    }
    let removed = strip_section_breaks(body);
    ensure_body_sect(body);
    pkg.set_xml(&main, &doc);
    Ok(Outcome::modified(format!(
        "Đã xoá {removed} Section Break, tài liệu còn 1 section."
    )))
}

pub fn orientation(pkg: &mut Package, o: &WordOrientationOptions) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let mut doc = pkg.xml(&main)?;
    let body = body_mut(&mut doc)?;
    ensure_body_sect(body);
    let mut n = 0;
    for_each_sect_mut(body, &mut |sect| {
        set_orientation(sect, o.orientation);
        set_margins(sect, &o.margins);
        n += 1;
    });
    pkg.set_xml(&main, &doc);
    Ok(Outcome::modified(format!(
        "Đã đổi {n} section sang {} và đặt lề {}/{}/{}/{} cm (trên/dưới/trái/phải).",
        orientation_name(o.orientation),
        o.margins.top,
        o.margins.bottom,
        o.margins.left,
        o.margins.right
    )))
}

pub fn reset_orientation(pkg: &mut Package) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let mut doc = pkg.xml(&main)?;
    let body = body_mut(&mut doc)?;
    let removed = strip_section_breaks(body);
    ensure_body_sect(body);
    for_each_sect_mut(body, &mut |sect| {
        set_orientation(sect, Orientation::Portrait)
    });
    pkg.set_xml(&main, &doc);
    Ok(Outcome::modified(format!(
        "Đã đưa toàn bộ về khổ dọc và xoá {removed} Section Break."
    )))
}

#[derive(Default, Clone, Copy)]
struct Role {
    start: bool,
    end: bool,
}

fn set_mark(body: &mut Element, index: usize, value: &str) {
    if let Some(Node::Element(e)) = body.children.get_mut(index) {
        e.set_attr(MARK, value);
    }
}

pub fn rotate_pages(pkg: &mut Package, o: &WordRotatePagesOptions) -> Result<Outcome> {
    let pages = parse_page_list(&o.pages)?;
    let main = main_part(pkg)?;
    let mut doc = pkg.xml(&main)?;
    let body = body_mut(&mut doc)?;
    ensure_body_sect(body);
    let map = page_map(body);
    let total = map.page_count();
    for &p in &pages {
        if p as usize > total {
            return Err(OfficeError::Invalid(if map.rendered {
                format!("Tài liệu chỉ có {total} trang, không có trang {p}.")
            } else {
                format!(
                    "Không xác định được trang {p}: file chưa lưu thông tin dàn trang. Hãy mở và lưu lại file bằng Word/LibreOffice rồi thử lại."
                )
            }));
        }
    }
    // Gom các trang liền nhau thành vùng [a, b].
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &p in &pages {
        let p = p as usize;
        match ranges.last_mut() {
            Some((_, b)) if *b + 1 == p => *b = p,
            _ => ranges.push((p, p)),
        }
    }
    // Ranh giới cần tạo Section Break: đầu trang a (nếu a ≥ 2) và đầu trang b+1 (nếu còn trang).
    let mut needed: BTreeMap<usize, Role> = BTreeMap::new();
    let mut starts_at_doc = false;
    for &(a, b) in &ranges {
        if a >= 2 {
            needed.entry(a - 2).or_default().start = true;
        } else {
            starts_at_doc = true;
        }
        if b < total {
            needed.entry(b - 1).or_default().end = true;
        }
    }
    for (&index, role) in needed.iter().rev() {
        let start_block = insert_section_break(body, &map.breaks[index], index + 2)?;
        if role.start {
            set_mark(body, start_block, "s");
        } else if role.end {
            set_mark(body, start_block, "e");
        }
    }
    if starts_at_doc {
        if let Some(&first) = block_indices(body).first() {
            set_mark(body, first, "s");
        }
    }
    // Áp hướng và lề cho mọi section có khối nằm trong vùng đánh dấu.
    let mut in_range = false;
    let mut section_hit = false;
    let mut rotated_sections = 0;
    for node in body.children.iter_mut() {
        let Node::Element(e) = node else { continue };
        match e.remove_attr(MARK).as_deref() {
            Some("s") => in_range = true,
            Some("e") => in_range = false,
            _ => {}
        }
        if e.local() == "sectPr" {
            if section_hit {
                set_orientation(e, o.orientation);
                set_margins(e, &o.margins);
                rotated_sections += 1;
            }
            section_hit = false;
            continue;
        }
        if in_range {
            section_hit = true;
        }
        if e.local() == "p" {
            if let Some(sect) = e.child_mut("pPr").and_then(|ppr| ppr.child_mut("sectPr")) {
                if section_hit {
                    set_orientation(sect, o.orientation);
                    set_margins(sect, &o.margins);
                    rotated_sections += 1;
                }
                section_hit = false;
            }
        }
    }
    pkg.set_xml(&main, &doc);
    let list: Vec<String> = pages.iter().map(u32::to_string).collect();
    Ok(Outcome::modified(format!(
        "Đã xoay trang {} sang {} ({rotated_sections} section).",
        list.join(", "),
        orientation_name(o.orientation)
    )))
}
