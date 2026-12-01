//! Đánh số trang và xoá số trang (TLW_APPLYPAGENUMBER, _ADDPAGENUMBERS, _INSERTPAGEFIELD,
//! _CLEARALLPAGENUMBERS).
//!
//! Khác bản gốc: bản gốc xoá sạch chữ ở mọi header/footer và gộp mọi section trước khi đánh số;
//! ở đây chỉ thay header (hoặc footer) mang số trang và giữ nguyên các section (trang xoay ngang
//! vẫn còn).

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{Outcome, PagePosition, WordPageFormat, WordPageNumberOptions};
use crate::xml::{Element, Node};

use super::common::{
    body_mut, cm_to_twips, content_type, ensure_settings, field_runs, has_visible_content,
    header_footer_parts, main_part, new_root, ppr_mut, rel_type, set_font_size, set_ordered,
    set_ppr_child, set_setting, text_run, w_val, NS_R,
};
use super::pages::{insert_section_break, page_map, paragraph_sect};
use super::schema;
use super::sections::{ensure_body_sect, for_each_sect_mut, pg_mar};

const PAGE_FIELDS: &[&str] = &["PAGE", "NUMPAGES", "SECTIONPAGES"];
const MARK: &str = "morphix-num";

fn is_page_instr(instr: &str) -> bool {
    instr
        .split_whitespace()
        .next()
        .is_some_and(|w| PAGE_FIELDS.contains(&w.to_ascii_uppercase().as_str()))
}

/// Run có `w:fldChar` loại nào.
fn fld_char_type(run: &Element) -> Option<String> {
    run.descendants("fldChar")
        .first()
        .and_then(|f| f.attr_local("fldCharType"))
        .map(str::to_string)
}

/// Xoá trường số trang trong các con trực tiếp của `container`. Trả số trường đã xoá.
fn strip_fields_in(container: &mut Element) -> usize {
    let mut removed = 0;
    // fldSimple
    let before = container.children.len();
    container.children.retain(|n| {
        !matches!(n, Node::Element(e) if e.local() == "fldSimple" && e.attr_local("instr").is_some_and(is_page_instr))
    });
    removed += before - container.children.len();

    // Trường phức hợp: begin … instrText … separate … end, có thể lồng nhau.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    for (index, node) in container.children.iter().enumerate() {
        let Node::Element(e) = node else { continue };
        if e.local() != "r" {
            continue;
        }
        if let Some(kind) = fld_char_type(e) {
            match kind.as_str() {
                "begin" => stack.push((index, String::new())),
                "end" => {
                    if let Some((start, instr)) = stack.pop() {
                        if is_page_instr(&instr) && stack.is_empty() {
                            ranges.push((start, index));
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some((_, instr)) = stack.last_mut() {
            for it in e.descendants("instrText") {
                instr.push_str(&it.text());
            }
        }
    }
    for &(start, end) in ranges.iter().rev() {
        container.children.drain(start..=end);
        removed += 1;
    }
    for child in container.elements_mut() {
        if child.local() != "p" && child.local() != "r" {
            removed += strip_fields_in(child);
        }
    }
    removed
}

/// Chữ chỉ còn "Trang", "/", "-"... sau khi bỏ số trang thì xoá luôn cho khỏi lơ lửng.
fn is_leftover_label(text: &str) -> bool {
    let lower = text.to_lowercase();
    let stripped = lower
        .replace("trang", "")
        .replace("page", "")
        .replace("of", "")
        .replace("trên", "");
    stripped
        .chars()
        .all(|c| c.is_whitespace() || "/-–—|().,:".contains(c))
}

fn clear_text_runs(p: &mut Element) {
    p.children.retain(|n| match n {
        Node::Element(e) => !(e.local() == "r" && !e.descendants("t").is_empty()),
        _ => true,
    });
}

/// Xoá số trang trong một part header/footer. Trả số trường đã xoá.
fn strip_part(root: &mut Element) -> usize {
    fn strip_tree(e: &mut Element) -> usize {
        let mut n = 0;
        for child in e.elements_mut() {
            if child.local() == "p" {
                let k = strip_fields_in(child);
                if k > 0 && is_leftover_label(&child.text()) {
                    clear_text_runs(child);
                }
                n += k;
            } else {
                n += strip_tree(child);
            }
        }
        n
    }
    let removed = strip_tree(root);
    // Đoạn rỗng ở cấp cao nhất: bỏ, nhưng part phải còn ít nhất một đoạn.
    let total_p = root.children_named("p").count();
    let mut kept = 0;
    let mut empty_seen = 0;
    root.children.retain(|n| match n {
        Node::Element(e) if e.local() == "p" => {
            let keep = has_visible_content(e);
            if !keep {
                empty_seen += 1;
            }
            if keep || (kept == 0 && empty_seen == total_p) {
                kept += 1;
                true
            } else {
                false
            }
        }
        _ => true,
    });
    if root.children_named("p").count() == 0 && root.children_named("tbl").count() == 0 {
        root.children.push(Node::Element(Element::new("w:p")));
    }
    removed
}

/// Bỏ số trang ở mọi header/footer; trả số trường đã xoá.
fn strip_all(pkg: &mut Package, main: &str) -> Result<usize> {
    let mut removed = 0;
    for part in header_footer_parts(pkg, main)? {
        removed += pkg.edit_xml(&part, |doc| Ok(strip_part(&mut doc.root)))?;
    }
    Ok(removed)
}

pub fn remove_page_numbers(pkg: &mut Package) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let removed = strip_all(pkg, &main)?;
    let mut restarts = 0;
    pkg.edit_xml(&main, |doc| {
        let body = body_mut(doc)?;
        for_each_sect_mut(body, &mut |sect| {
            if let Some(pg) = sect.child_mut("pgNumType") {
                if pg.remove_attr("w:start").is_some() {
                    restarts += 1;
                }
            }
        });
        Ok(())
    })?;
    if removed == 0 && restarts == 0 {
        return Ok(Outcome::unchanged(
            "Không tìm thấy số trang nào trong file.",
        ));
    }
    Ok(Outcome::modified(format!(
        "Đã xoá {removed} trường số trang ở header/footer."
    )))
}

fn field_switch(format: WordPageFormat) -> &'static str {
    match format {
        WordPageFormat::RomanLower => " \\* roman",
        WordPageFormat::RomanUpper => " \\* ROMAN",
        WordPageFormat::LetterLower => " \\* alphabetic",
        WordPageFormat::LetterUpper => " \\* ALPHABETIC",
        _ => "",
    }
}

fn num_fmt(format: WordPageFormat) -> &'static str {
    match format {
        WordPageFormat::RomanLower => "lowerRoman",
        WordPageFormat::RomanUpper => "upperRoman",
        WordPageFormat::LetterLower => "lowerLetter",
        WordPageFormat::LetterUpper => "upperLetter",
        _ => "decimal",
    }
}

fn format_name(format: WordPageFormat) -> &'static str {
    match format {
        WordPageFormat::Arabic => "1, 2, 3",
        WordPageFormat::TrangN => "Trang 1, Trang 2",
        WordPageFormat::NOfTotal => "1/n",
        WordPageFormat::TrangNOfTotal => "Trang 1/n",
        WordPageFormat::RomanLower => "i, ii, iii",
        WordPageFormat::RomanUpper => "I, II, III",
        WordPageFormat::LetterLower => "a, b, c",
        WordPageFormat::LetterUpper => "A, B, C",
    }
}

fn position_name(p: PagePosition) -> &'static str {
    match p {
        PagePosition::TopLeft => "đầu trang bên trái",
        PagePosition::TopCenter => "đầu trang ở giữa",
        PagePosition::TopRight => "đầu trang bên phải",
        PagePosition::BottomLeft => "cuối trang bên trái",
        PagePosition::BottomCenter => "cuối trang ở giữa",
        PagePosition::BottomRight => "cuối trang bên phải",
    }
}

fn align_of(p: PagePosition) -> &'static str {
    match p {
        PagePosition::TopLeft | PagePosition::BottomLeft => "left",
        PagePosition::TopCenter | PagePosition::BottomCenter => "center",
        PagePosition::TopRight | PagePosition::BottomRight => "right",
    }
}

/// Đoạn chứa số trang theo định dạng đã chọn.
fn number_paragraph(o: &WordPageNumberOptions, align: &str) -> Element {
    let mut rpr = Element::new("w:rPr");
    set_font_size(&mut rpr, &o.font, o.font_size);
    let mut p = Element::new("w:p");
    {
        let ppr = ppr_mut(&mut p);
        set_ppr_child(
            ppr,
            Element::new("w:spacing")
                .with_attr("w:before", "0")
                .with_attr("w:after", "0"),
        );
        set_ppr_child(ppr, w_val("jc", align));
        set_ppr_child(ppr, rpr.clone());
    }
    let prefix = matches!(
        o.format,
        WordPageFormat::TrangN | WordPageFormat::TrangNOfTotal
    );
    let total = matches!(
        o.format,
        WordPageFormat::NOfTotal | WordPageFormat::TrangNOfTotal
    );
    let switch = field_switch(o.format);
    if prefix {
        p.children
            .push(Node::Element(text_run("Trang ", Some(rpr.clone()))));
    }
    for r in field_runs(&format!("PAGE{switch}"), "1", Some(&rpr), false) {
        p.children.push(Node::Element(r));
    }
    if total {
        p.children
            .push(Node::Element(text_run("/", Some(rpr.clone()))));
        for r in field_runs(&format!("NUMPAGES{switch}"), "1", Some(&rpr), false) {
            p.children.push(Node::Element(r));
        }
    }
    p
}

/// Tạo part header/footer mới chứa `paragraph`; trả Id quan hệ từ part chính.
fn add_hf_part(pkg: &mut Package, main: &str, header: bool, paragraph: Element) -> Result<String> {
    let kind = if header { "header" } else { "footer" };
    let dir = super::common::part_dir(main);
    let file = (1..)
        .map(|n| format!("{kind}{n}.xml"))
        .find(|f| {
            let full = if dir.is_empty() {
                f.clone()
            } else {
                format!("{dir}/{f}")
            };
            !pkg.has(&full)
        })
        .expect("luôn có tên trống");
    let part = if dir.is_empty() {
        file.clone()
    } else {
        format!("{dir}/{file}")
    };
    let root = new_root(if header { "hdr" } else { "ftr" }).with_child(paragraph);
    pkg.set_xml(
        &part,
        &crate::xml::Document {
            root,
            prolog: Vec::new(),
        },
    );
    pkg.ensure_override(&part, &content_type(kind))?;
    pkg.add_relationship(main, &rel_type(kind), &file)
}

fn reference(header: bool, kind: &str, id: &str) -> Element {
    let name = if header {
        "w:headerReference"
    } else {
        "w:footerReference"
    };
    Element::new(name)
        .with_attr("w:type", kind)
        .with_attr("r:id", id)
}

struct Refs {
    number: String,
    even: Option<String>,
    empty: String,
}

fn set_refs(sect: &mut Element, header: bool, refs: &[(&str, &str)]) {
    let local = if header {
        "headerReference"
    } else {
        "footerReference"
    };
    sect.remove_children(&[local]);
    for (kind, id) in refs {
        sect.insert_ordered(reference(header, kind, id), schema::SECTPR);
    }
}

fn set_page_num_type(sect: &mut Element, fmt: &str, start: Option<u32>) {
    let mut pg = sect
        .child("pgNumType")
        .cloned()
        .unwrap_or_else(|| Element::new("w:pgNumType"));
    pg.set_attr("w:fmt", fmt);
    match start {
        Some(s) => pg.set_attr("w:start", s.to_string()),
        None => {
            pg.remove_attr("w:start");
        }
    }
    set_ordered(sect, pg, schema::SECTPR);
}

fn set_title_pg(sect: &mut Element, on: bool) {
    if on {
        set_ordered(sect, Element::new("w:titlePg"), schema::SECTPR);
    } else {
        sect.remove_children(&["titlePg"]);
    }
}

pub fn page_numbers(pkg: &mut Package, o: &WordPageNumberOptions) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let header = o.position.is_header();
    strip_all(pkg, &main)?;

    let settings = ensure_settings(pkg, &main)?;
    pkg.edit_xml(&settings, |s| {
        set_setting(&mut s.root, "evenAndOddHeaders", o.different_odd_even);
        Ok(())
    })?;

    let (odd_align, even_align) = if o.different_odd_even {
        ("right", Some("left"))
    } else {
        (align_of(o.position), None)
    };
    let refs = Refs {
        number: add_hf_part(pkg, &main, header, number_paragraph(o, odd_align))?,
        even: match even_align {
            Some(a) => Some(add_hf_part(pkg, &main, header, number_paragraph(o, a))?),
            None => None,
        },
        empty: add_hf_part(pkg, &main, header, Element::new("w:p"))?,
    };

    let mut doc = pkg.xml(&main)?;
    if doc.root.attr("xmlns:r").is_none() {
        doc.root.set_attr("xmlns:r", NS_R);
    }
    let body = body_mut(&mut doc)?;
    ensure_body_sect(body);

    // Bỏ qua N trang đầu: N = 1 dùng "trang đầu khác biệt"; N ≥ 2 tách section ở đầu trang N+1.
    let skip = o.skip_pages as usize;
    if skip >= 2 {
        let map = page_map(body);
        let total = map.page_count();
        if skip >= total {
            return Err(OfficeError::Invalid(if map.rendered {
                format!("Số trang bỏ qua ({skip}) lớn hơn hoặc bằng tổng số trang ({total}).")
            } else {
                format!(
                    "Không xác định được trang {}: file chưa lưu thông tin dàn trang. Hãy mở và lưu lại file bằng Word/LibreOffice rồi thử lại.",
                    skip + 1
                )
            }));
        }
        let start_block = insert_section_break(body, &map.breaks[skip - 1], skip + 1)?;
        if let Some(Node::Element(e)) = body.children.get_mut(start_block) {
            e.set_attr(MARK, "1");
        }
    }

    // Section đầu tiên được đánh số: section chứa khối đánh dấu (hoặc section 1).
    let mut first_numbered = 0;
    let mut section = 0;
    for node in body.children.iter_mut() {
        let Node::Element(e) = node else { continue };
        if e.remove_attr(MARK).is_some() {
            first_numbered = section;
        }
        if e.local() == "p" && paragraph_sect(e).is_some() {
            section += 1;
        }
    }

    let distance = cm_to_twips(o.distance_cm).to_string();
    let fmt = num_fmt(o.format);
    let first_start = if skip == 1 {
        o.start_number.saturating_sub(1)
    } else {
        o.start_number
    };
    let title_first = o.different_first || skip == 1;
    let mut index = 0;
    let mut sections = 0;
    for_each_sect_mut(body, &mut |sect| {
        let mar = pg_mar(sect);
        mar.set_attr("w:header", distance.clone());
        mar.set_attr("w:footer", distance.clone());
        let mut numbered: Vec<(&str, &str)> = vec![("default", refs.number.as_str())];
        if let Some(even) = &refs.even {
            numbered.push(("even", even.as_str()));
        }
        if index < first_numbered {
            let mut blank: Vec<(&str, &str)> = vec![("default", refs.empty.as_str())];
            if refs.even.is_some() {
                blank.push(("even", refs.empty.as_str()));
            }
            if sect.child("titlePg").is_some() {
                blank.push(("first", refs.empty.as_str()));
            }
            set_refs(sect, header, &blank);
            if let Some(pg) = sect.child_mut("pgNumType") {
                pg.remove_attr("w:start");
            }
        } else if index == first_numbered {
            if title_first {
                numbered.push(("first", refs.empty.as_str()));
            }
            set_refs(sect, header, &numbered);
            set_title_pg(sect, title_first);
            set_page_num_type(sect, fmt, Some(first_start));
        } else {
            if o.link_previous {
                set_refs(sect, header, &[]);
            } else {
                set_refs(sect, header, &numbered);
            }
            set_title_pg(sect, false);
            set_page_num_type(sect, fmt, None);
        }
        index += 1;
        sections += 1;
    });
    pkg.set_xml(&main, &doc);

    let skip_note = match skip {
        0 => String::new(),
        n => format!(", bỏ qua {n} trang đầu"),
    };
    Ok(Outcome::modified(format!(
        "Đã đánh số trang kiểu \"{}\" ở {} cho {sections} section, bắt đầu từ {}{skip_note}.",
        format_name(o.format),
        position_name(o.position),
        o.start_number
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::Document;

    #[test]
    fn strips_complex_and_simple_page_fields_and_leftover_label() {
        let xml = r#"<w:ftr xmlns:w="urn:w"><w:p><w:r><w:t>Trang </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>3</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t>/</w:t></w:r><w:fldSimple w:instr=" NUMPAGES "><w:r><w:t>9</w:t></w:r></w:fldSimple></w:p><w:p><w:r><w:t>Công ty ABC</w:t></w:r></w:p></w:ftr>"#;
        let mut doc = Document::parse(xml.as_bytes(), "f").unwrap();
        assert_eq!(strip_part(&mut doc.root), 2);
        assert_eq!(doc.root.text(), "Công ty ABC");
        assert_eq!(doc.root.children_named("p").count(), 1);
    }

    #[test]
    fn keeps_non_page_fields() {
        let xml = r#"<w:hdr xmlns:w="urn:w"><w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> DATE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:hdr>"#;
        let mut doc = Document::parse(xml.as_bytes(), "h").unwrap();
        assert_eq!(strip_part(&mut doc.root), 0);
        assert_eq!(doc.root.descendants("instrText").len(), 1);
    }
}
