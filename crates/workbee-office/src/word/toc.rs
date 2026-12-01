//! Chữ đầu trang/chân trang và mục lục (TLW_APPLYHEADERANDTOC, _SAFEUPDATEHEADERFOOTER,
//! TLW_UPDATEONLYTOC).

use std::collections::HashMap;

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{Outcome, WordHeaderTocOptions};
use crate::xml::{Document, Element, Node};

use super::common::{
    body_mut, content_type, ensure_settings, ensure_styles, field_runs, main_part, new_root,
    part_dir, ppr_mut, rel_type, set_font_size, set_ordered, set_ppr_child, set_rpr_child,
    text_run, w_val, NS_R,
};
use super::format::{ensure_normal_style, style_mut};
use super::pages::{block_at, block_indices, page_map, paragraph_sect, split_for_insert};
use super::schema;
use super::sections::{ensure_body_sect, pg_mar};

/// `w:sectPr` của section đầu tiên trong thân.
fn first_sect_mut(body: &mut Element) -> &mut Element {
    let index = body
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(e) if (e.local() == "p" && paragraph_sect(e).is_some()) || e.local() == "sectPr"))
        .expect("thân luôn có sectPr");
    let Node::Element(e) = &mut body.children[index] else {
        unreachable!()
    };
    if e.local() == "sectPr" {
        e
    } else {
        e.child_mut("pPr")
            .and_then(|p| p.child_mut("sectPr"))
            .expect("đã kiểm")
    }
}

fn has_page_field(root: &Element) -> bool {
    let instr = root
        .descendants("instrText")
        .iter()
        .any(|i| i.text().to_uppercase().contains("PAGE"));
    instr
        || root.descendants("fldSimple").iter().any(|f| {
            f.attr_local("instr")
                .is_some_and(|i| i.to_uppercase().contains("PAGE"))
        })
}

/// Đặt chữ cho header (hoặc footer) mặc định của section 1, như _SAFEUPDATEHEADERFOOTER: có số
/// trang thì chèn chữ + tab trước số trang, không thì thay toàn bộ bằng chữ căn giữa.
fn set_header_text(
    pkg: &mut Package,
    main: &str,
    doc: &mut Document,
    header: bool,
    text: &str,
) -> Result<()> {
    let kind = if header { "header" } else { "footer" };
    let ref_name = if header {
        "headerReference"
    } else {
        "footerReference"
    };
    let body = body_mut(doc)?;
    let sect = first_sect_mut(body);
    // Lề header quá sát/vượt lề trang thì kéo về giữa lề, như bản gốc.
    {
        let mar = pg_mar(sect);
        let edge_key = if header { "w:top" } else { "w:bottom" };
        let dist_key = if header { "w:header" } else { "w:footer" };
        let edge: i64 = mar
            .attr(edge_key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(1134);
        let dist: i64 = mar
            .attr(dist_key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(720);
        if dist >= edge - 100 {
            mar.set_attr(dist_key, (edge.abs() / 2).to_string());
        }
    }
    let existing = sect
        .children_named(ref_name)
        .find(|r| r.attr_local("type") == Some("default"))
        .and_then(|r| r.attr("r:id").map(str::to_string));
    let rels = pkg.relationships(main)?;
    let part = existing
        .and_then(|id| rels.iter().find(|r| r.id == id).map(|r| r.target.clone()))
        .filter(|p| pkg.has(p));
    let part = match part {
        Some(p) => p,
        None => {
            let dir = part_dir(main);
            let file = (1..)
                .map(|n| format!("{kind}{n}.xml"))
                .find(|f| {
                    !pkg.has(&if dir.is_empty() {
                        f.clone()
                    } else {
                        format!("{dir}/{f}")
                    })
                })
                .expect("luôn có tên trống");
            let full = if dir.is_empty() {
                file.clone()
            } else {
                format!("{dir}/{file}")
            };
            pkg.set_xml(
                &full,
                &Document {
                    root: new_root(if header { "hdr" } else { "ftr" })
                        .with_child(Element::new("w:p")),
                    prolog: Vec::new(),
                },
            );
            pkg.ensure_override(&full, &content_type(kind))?;
            let id = pkg.add_relationship(main, &rel_type(kind), &file)?;
            sect.remove_children(&[ref_name]);
            sect.insert_ordered(
                Element::new(format!("w:{ref_name}"))
                    .with_attr("w:type", "default")
                    .with_attr("r:id", id),
                schema::SECTPR,
            );
            full
        }
    };
    pkg.edit_xml(&part, |hf| {
        let root = &mut hf.root;
        let with_number = has_page_field(root);
        let spacing = Element::new("w:spacing")
            .with_attr("w:before", "0")
            .with_attr("w:after", "0")
            .with_attr("w:line", "240")
            .with_attr("w:lineRule", "auto");
        if with_number {
            let is_p = |n: &Node| matches!(n, Node::Element(e) if e.local() == "p");
            let index = root
                .children
                .iter()
                .position(|n| is_p(n) && matches!(n, Node::Element(e) if has_page_field(e)))
                .or_else(|| root.children.iter().position(is_p));
            if let Some(Node::Element(p)) = index.map(|i| &mut root.children[i]) {
                let ppr = ppr_mut(p);
                set_ppr_child(ppr, spacing);
                set_ppr_child(ppr, w_val("jc", "left"));
                let at = p.children.iter().position(|n| !matches!(n, Node::Element(e) if e.local() == "pPr")).unwrap_or(p.children.len());
                let tab = Element::new("w:r").with_child(Element::new("w:tab"));
                p.children.insert(at, Node::Element(tab));
                p.children.insert(at, Node::Element(text_run(text, None)));
            }
        } else {
            let mut p = Element::new("w:p");
            let ppr = ppr_mut(&mut p);
            set_ppr_child(ppr, spacing);
            set_ppr_child(ppr, w_val("jc", "center"));
            p.children.push(Node::Element(text_run(text, None)));
            root.children.retain(|n| !matches!(n, Node::Element(e) if e.local() == "p" || e.local() == "tbl" || e.local() == "sdt"));
            root.children.push(Node::Element(p));
        }
        Ok(())
    })?;
    Ok(())
}

/// Cấp đề mục (1..9) của mỗi style đoạn: theo `w:outlineLvl` của style (và style cha) hoặc tên Heading.
fn outline_levels(styles: &Element) -> HashMap<String, u8> {
    let mut own: HashMap<String, (Option<u8>, Option<String>)> = HashMap::new();
    for s in styles.children_named("style") {
        let Some(id) = s.attr_local("styleId") else {
            continue;
        };
        let mut level = s
            .child("pPr")
            .and_then(|p| p.child("outlineLvl"))
            .and_then(|o| o.attr_local("val"))
            .and_then(|v| v.parse::<u8>().ok())
            .filter(|v| *v < 9)
            .map(|v| v + 1);
        if level.is_none() {
            let name = s
                .child("name")
                .and_then(|n| n.attr_local("val"))
                .unwrap_or_default()
                .to_lowercase();
            for prefix in ["heading ", "tiêu đề "] {
                if let Some(n) = name.strip_prefix(prefix).and_then(|n| n.parse::<u8>().ok()) {
                    level = Some(n);
                }
            }
        }
        let based = s
            .child("basedOn")
            .and_then(|b| b.attr_local("val"))
            .map(str::to_string);
        own.insert(id.to_string(), (level, based));
    }
    let mut out = HashMap::new();
    for id in own.keys() {
        let mut current = Some(id.clone());
        for _ in 0..16 {
            let Some(cur) = current.clone() else { break };
            let Some((level, based)) = own.get(&cur) else {
                break;
            };
            if let Some(l) = level {
                out.insert(id.clone(), *l);
                break;
            }
            current = based.clone();
        }
    }
    out
}

fn paragraph_level(p: &Element, levels: &HashMap<String, u8>) -> Option<u8> {
    let ppr = p.child("pPr");
    if let Some(v) = ppr
        .and_then(|x| x.child("outlineLvl"))
        .and_then(|o| o.attr_local("val"))
        .and_then(|v| v.parse::<u8>().ok())
    {
        return (v < 9).then_some(v + 1);
    }
    ppr.and_then(|x| x.child("pStyle"))
        .and_then(|s| s.attr_local("val"))
        .and_then(|id| levels.get(id).copied())
}

/// Style "toc N" cho các dòng mục lục (thụt theo cấp).
fn ensure_toc_styles(styles: &mut Element, levels: u8) {
    let normal = ensure_normal_style(styles);
    for level in 1..=levels {
        let id = format!("TOC{level}");
        if style_mut(styles, &id).is_some() {
            continue;
        }
        let style = Element::new("w:style")
            .with_attr("w:type", "paragraph")
            .with_attr("w:styleId", id)
            .with_child(w_val("name", format!("toc {level}")))
            .with_child(w_val("basedOn", normal.clone()))
            .with_child(w_val("next", normal.clone()))
            .with_child(w_val("uiPriority", "39"))
            .with_child(Element::new("w:unhideWhenUsed"))
            .with_child(
                Element::new("w:pPr")
                    .with_child(Element::new("w:spacing").with_attr("w:after", "100"))
                    .with_child(
                        Element::new("w:ind")
                            .with_attr("w:left", ((level as i64 - 1) * 280).to_string()),
                    ),
            );
        styles.insert_ordered(style, schema::STYLES);
    }
}

fn text_width(body: &mut Element) -> i64 {
    let sect = first_sect_mut(body);
    let w: i64 = sect
        .child("pgSz")
        .and_then(|s| s.attr("w:w"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(11906);
    let mar = pg_mar(sect);
    let left: i64 = mar
        .attr("w:left")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1701);
    let right: i64 = mar
        .attr("w:right")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1134);
    (w - left - right).max(2000)
}

struct Entry {
    level: u8,
    text: String,
    page: usize,
}

fn toc_blocks(entries: &[Entry], levels: u8, width: i64, page_break: bool) -> Vec<Element> {
    let mut blocks = Vec::new();
    // Tiêu đề "MỤC LỤC": Times New Roman 13 đậm, căn giữa, như bản gốc.
    let mut title_rpr = Element::new("w:rPr");
    set_font_size(&mut title_rpr, "Times New Roman", 13.0);
    set_rpr_child(&mut title_rpr, Element::new("w:b"));
    set_rpr_child(&mut title_rpr, w_val("color", "000000"));
    let mut title = Element::new("w:p");
    {
        let ppr = ppr_mut(&mut title);
        set_ppr_child(ppr, w_val("jc", "center"));
    }
    title
        .children
        .push(Node::Element(text_run("MỤC LỤC", Some(title_rpr))));
    blocks.push(title);

    let instr = format!("TOC \\o \"1-{levels}\" \\h \\z \\u");
    let mut field = field_runs(&instr, "", None, true);
    let end = field.pop().expect("có run end");
    let tabs = Element::new("w:tabs").with_child(
        Element::new("w:tab")
            .with_attr("w:val", "right")
            .with_attr("w:leader", "dot")
            .with_attr("w:pos", width.to_string()),
    );
    if entries.is_empty() {
        let mut p = Element::new("w:p");
        for r in field {
            p.children.push(Node::Element(r));
        }
        p.children.push(Node::Element(text_run(
            "Mục lục sẽ được cập nhật khi mở bằng Word (hoặc bấm F9).",
            None,
        )));
        p.children.push(Node::Element(end));
        blocks.push(p);
    } else {
        let last = entries.len() - 1;
        for (i, entry) in entries.iter().enumerate() {
            let mut p = Element::new("w:p");
            {
                let ppr = ppr_mut(&mut p);
                set_ppr_child(ppr, w_val("pStyle", format!("TOC{}", entry.level)));
                set_ppr_child(ppr, tabs.clone());
            }
            if i == 0 {
                for r in field.drain(..) {
                    p.children.push(Node::Element(r));
                }
            }
            p.children.push(Node::Element(text_run(&entry.text, None)));
            p.children.push(Node::Element(
                Element::new("w:r").with_child(Element::new("w:tab")),
            ));
            p.children
                .push(Node::Element(text_run(&entry.page.to_string(), None)));
            if i == last {
                p.children.push(Node::Element(end.clone()));
            }
            blocks.push(p);
        }
    }
    if page_break {
        blocks.push(Element::new("w:p").with_child(
            Element::new("w:r").with_child(Element::new("w:br").with_attr("w:type", "page")),
        ));
    }
    blocks
}

pub fn header_toc(pkg: &mut Package, o: &WordHeaderTocOptions) -> Result<Outcome> {
    let header = o.header.trim();
    let footer = o.footer.trim();
    if header.is_empty() && footer.is_empty() && !o.insert_toc {
        return Err(OfficeError::Invalid(
            "Chưa nhập chữ đầu trang/chân trang và chưa chọn chèn mục lục.".into(),
        ));
    }
    let main = main_part(pkg)?;
    let mut doc = pkg.xml(&main)?;
    if doc.root.attr("xmlns:r").is_none() {
        doc.root.set_attr("xmlns:r", NS_R);
    }
    ensure_body_sect(body_mut(&mut doc)?);
    let mut notes = Vec::new();
    if !header.is_empty() {
        set_header_text(pkg, &main, &mut doc, true, header)?;
        notes.push("đặt chữ đầu trang".to_string());
    }
    if !footer.is_empty() {
        set_header_text(pkg, &main, &mut doc, false, footer)?;
        notes.push("đặt chữ chân trang".to_string());
    }
    if o.insert_toc {
        let levels = o.toc_levels.clamp(1, 9);
        let styles = ensure_styles(pkg, &main)?;
        let level_map = pkg.edit_xml(&styles, |s| {
            ensure_toc_styles(&mut s.root, levels);
            Ok(outline_levels(&s.root))
        })?;
        let body = body_mut(&mut doc)?;
        let map = page_map(body);
        let total = map.page_count();
        let page = (o.toc_page.max(1)) as usize;
        // Đề mục và trang ước tính (Word tính lại khi mở file nhờ `updateFields`).
        let blocks = block_indices(body);
        let mut raw: Vec<(usize, u8, String, usize)> = Vec::new();
        for &b in &blocks {
            let e = block_at(body, b).expect("khối");
            if e.local() != "p" {
                continue;
            }
            if let Some(level) = paragraph_level(e, &level_map).filter(|l| *l <= levels) {
                let text = e.text().trim().to_string();
                if !text.is_empty() {
                    raw.push((b, level, text, map.page_of_block(b)));
                }
            }
        }
        let page_break = o.page_break_after || page <= total;
        let width = text_width(body);
        let at = if page <= 1 {
            blocks.first().copied().unwrap_or(0)
        } else if page > total {
            // Như bản gốc: trang chưa có thì thêm ngắt trang ở cuối rồi đặt mục lục ở đó.
            let end = body
                .children
                .iter()
                .position(|n| matches!(n, Node::Element(e) if e.local() == "sectPr"))
                .unwrap_or(body.children.len());
            body.children.insert(
                end,
                Node::Element(
                    Element::new("w:p").with_child(
                        Element::new("w:r")
                            .with_child(Element::new("w:br").with_attr("w:type", "page")),
                    ),
                ),
            );
            end + 1
        } else {
            let b = map.start_of(page).expect("trang trong phạm vi").clone();
            split_for_insert(body, &b, page)?
        };
        let entries: Vec<Entry> = raw
            .into_iter()
            .map(|(b, level, text, p)| Entry {
                level,
                text,
                page: if b >= at && page_break { p + 1 } else { p },
            })
            .collect();
        let count = entries.len();
        for (offset, block) in toc_blocks(&entries, levels, width, page_break)
            .into_iter()
            .enumerate()
        {
            body.children.insert(at + offset, Node::Element(block));
        }
        notes.push(format!(
            "chèn mục lục {levels} cấp ({count} đề mục) ở trang {page}"
        ));
        let settings = ensure_settings(pkg, &main)?;
        pkg.edit_xml(&settings, |s| {
            set_ordered(
                &mut s.root,
                Element::new("w:updateFields").with_attr("w:val", "true"),
                schema::SETTINGS,
            );
            Ok(())
        })?;
    }
    pkg.set_xml(&main, &doc);
    Ok(Outcome::modified(format!("Đã {}.", notes.join(", "))))
}

pub fn update_toc(pkg: &mut Package) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let mut doc = pkg.xml(&main)?;
    // Thứ tự các phần tử trường trong tài liệu, để biết `begin` nào mở trường TOC.
    let mut order: Vec<(bool, String)> = Vec::new();
    doc.root.walk(&mut |e| match e.local() {
        "fldChar" => order.push((
            true,
            e.attr_local("fldCharType").unwrap_or_default().to_string(),
        )),
        "instrText" => order.push((false, e.text())),
        _ => {}
    });
    let mut toc_begins = Vec::new();
    let mut begin_index = 0usize;
    let mut i = 0;
    while i < order.len() {
        if order[i].0 && order[i].1 == "begin" {
            let mut instr = String::new();
            let mut j = i + 1;
            while j < order.len() && !order[j].0 {
                instr.push_str(&order[j].1);
                j += 1;
            }
            if instr.trim_start().to_uppercase().starts_with("TOC") {
                toc_begins.push(begin_index);
            }
            begin_index += 1;
        }
        i += 1;
    }
    let mut seen = 0usize;
    let mut marked = 0usize;
    doc.root.walk_mut(&mut |e| {
        if e.local() == "fldChar" && e.attr_local("fldCharType") == Some("begin") {
            if toc_begins.contains(&seen) {
                e.set_attr("w:dirty", "true");
                marked += 1;
            }
            seen += 1;
        } else if e.local() == "fldSimple"
            && e.attr_local("instr")
                .is_some_and(|i| i.trim_start().to_uppercase().starts_with("TOC"))
        {
            e.set_attr("w:dirty", "true");
            marked += 1;
        }
    });
    if marked == 0 {
        return Ok(Outcome::unchanged(
            "Không tìm thấy mục lục nào trong file để cập nhật.",
        ));
    }
    pkg.set_xml(&main, &doc);
    let settings = ensure_settings(pkg, &main)?;
    pkg.edit_xml(&settings, |s| {
        set_ordered(
            &mut s.root,
            Element::new("w:updateFields").with_attr("w:val", "true"),
            schema::SETTINGS,
        );
        Ok(())
    })?;
    Ok(Outcome::modified(format!(
        "Đã đánh dấu cập nhật {marked} mục lục: Word sẽ tính lại số trang khi mở file."
    )))
}
