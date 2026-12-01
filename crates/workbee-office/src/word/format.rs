//! Định dạng chung: font, cỡ, khổ giấy, lề, giãn dòng (TLW_APPLYSETTINGSTOFILE), style Normal của
//! template (TLW__UPDATENORMALTEMPLATEEX) và Heading theo Nghị định 30 (_CREATEND30STYLES).

use crate::error::Result;
use crate::package::Package;
use crate::task::{IndentKind, Outcome, Paper, WordFormatOptions};
use crate::xml::Element;

use super::common::{
    body_mut, cm_to_twips, ensure_settings, ensure_styles, for_each_paragraph_mut,
    for_each_run_mut, header_footer_parts, main_part, ppr_mut, pt_to_twips, rpr_mut, set_font_size,
    set_ordered, set_ppr_child, set_rpr_child, set_setting, w_val,
};
use super::schema;
use super::sections::{ensure_body_sect, for_each_sect_mut, set_margins, set_paper};

/// `w:spacing` của đoạn: giãn dòng theo bội số, cách trước/sau theo pt.
fn spacing_element(existing: Option<&Element>, line: f64, before: f64, after: f64) -> Element {
    let mut sp = existing
        .cloned()
        .unwrap_or_else(|| Element::new("w:spacing"));
    for key in [
        "w:beforeAutospacing",
        "w:afterAutospacing",
        "w:beforeLines",
        "w:afterLines",
    ] {
        sp.remove_attr(key);
    }
    sp.set_attr("w:before", pt_to_twips(before).to_string());
    sp.set_attr("w:after", pt_to_twips(after).to_string());
    sp.set_attr("w:line", ((line * 240.0).round() as i64).to_string());
    sp.set_attr("w:lineRule", "auto");
    sp
}

/// `w:ind` của đoạn theo kiểu thụt lề. Giữ lề trái/phải sẵn có (trừ khi thụt treo).
fn indent_element(existing: Option<&Element>, kind: IndentKind, cm: f64) -> Element {
    let mut ind = existing.cloned().unwrap_or_else(|| Element::new("w:ind"));
    for key in [
        "w:firstLine",
        "w:hanging",
        "w:firstLineChars",
        "w:hangingChars",
    ] {
        ind.remove_attr(key);
    }
    let value = cm_to_twips(cm).to_string();
    match kind {
        IndentKind::None => ind.set_attr("w:firstLine", "0"),
        IndentKind::FirstLine => ind.set_attr("w:firstLine", value),
        IndentKind::Hanging => {
            // WHY lề trái bằng độ treo: chỉ đặt `hanging` thì dòng đầu lùi ra ngoài lề giấy.
            ind.remove_attr("w:start");
            ind.set_attr("w:left", value.clone());
            ind.set_attr("w:hanging", value);
        }
    }
    ind
}

/// Áp giãn dòng, cách đoạn, thụt lề vào một `w:pPr`.
fn apply_paragraph(ppr: &mut Element, o: &WordFormatOptions, with_indent: bool) {
    let sp = spacing_element(
        ppr.child("spacing"),
        o.line_spacing,
        o.space_before,
        o.space_after,
    );
    set_ppr_child(ppr, sp);
    if with_indent {
        let ind = indent_element(ppr.child("ind"), o.indent, o.indent_cm);
        set_ppr_child(ppr, ind);
    }
}

/// Style đoạn mặc định (Normal / "Chuẩn"); tạo nếu thiếu. Trả styleId.
pub fn ensure_normal_style(styles: &mut Element) -> String {
    let existing = styles.elements().find(|s| {
        s.local() == "style"
            && s.attr_local("type") == Some("paragraph")
            && matches!(s.attr_local("default"), Some("1" | "true" | "on"))
    });
    if let Some(s) = existing {
        return s.attr_local("styleId").unwrap_or("Normal").to_string();
    }
    let style = Element::new("w:style")
        .with_attr("w:type", "paragraph")
        .with_attr("w:default", "1")
        .with_attr("w:styleId", "Normal")
        .with_child(w_val("name", "Normal"))
        .with_child(Element::new("w:qFormat"));
    styles.insert_ordered(style, schema::STYLES);
    "Normal".into()
}

/// Style theo styleId.
pub fn style_mut<'a>(styles: &'a mut Element, id: &str) -> Option<&'a mut Element> {
    styles
        .elements_mut()
        .find(|s| s.local() == "style" && s.attr_local("styleId") == Some(id))
}

/// `w:pPr`/`w:rPr` trong một `w:style`, tạo đúng chỗ nếu thiếu.
fn style_props<'a>(style: &'a mut Element, name: &str) -> &'a mut Element {
    style.child_or_insert_ordered(name, schema::STYLE)
}

/// Sửa styles.xml: docDefaults (font, cỡ) và style Normal (font, cỡ, giãn dòng, thụt lề).
fn apply_styles(styles: &mut Element, o: &WordFormatOptions) {
    let defaults = styles.child_or_insert_ordered("docDefaults", schema::STYLES);
    let rpr_default = defaults.child_or_insert_ordered("rPrDefault", schema::DOC_DEFAULTS);
    let rpr = rpr_default.child_or_insert("rPr");
    set_font_size(rpr, &o.font, o.font_size);
    defaults.child_or_insert_ordered("pPrDefault", schema::DOC_DEFAULTS);

    let normal_id = ensure_normal_style(styles);
    let normal = style_mut(styles, &normal_id).expect("vừa bảo đảm");
    set_font_size(style_props(normal, "rPr"), &o.font, o.font_size);
    apply_paragraph(style_props(normal, "pPr"), o, true);
}

fn apply_page_setup(
    body: &mut Element,
    paper: Paper,
    margins: Option<&crate::task::Margins>,
) -> usize {
    ensure_body_sect(body);
    let mut n = 0;
    for_each_sect_mut(body, &mut |sect| {
        set_paper(sect, paper);
        if let Some(m) = margins {
            set_margins(sect, m);
        }
        n += 1;
    });
    n
}

fn paper_name(p: Paper) -> &'static str {
    match p {
        Paper::Keep => "giữ khổ",
        Paper::A4 => "A4",
        Paper::A3 => "A3",
        Paper::A5 => "A5",
        Paper::Letter => "Letter",
        Paper::Legal => "Legal",
        Paper::B4 => "B4",
        Paper::B5 => "B5",
    }
}

pub fn format(pkg: &mut Package, o: &WordFormatOptions) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let styles = ensure_styles(pkg, &main)?;
    pkg.edit_xml(&styles, |doc| {
        apply_styles(&mut doc.root, o);
        Ok(())
    })?;

    let mut doc = pkg.xml(&main)?;
    let body = body_mut(&mut doc)?;
    apply_page_setup(body, o.paper, o.margins.as_ref());
    let mut paragraphs = 0;
    if o.apply_to_all_text {
        for_each_paragraph_mut(body, &mut |p| {
            paragraphs += 1;
            // WHY bỏ thụt lề của đoạn đánh số: thụt lề của danh sách nằm ở định nghĩa numbering,
            // ghi đè ở đoạn sẽ làm lệch số/ký hiệu đầu dòng.
            let numbered = p
                .child("pPr")
                .is_some_and(|ppr| ppr.child("numPr").is_some());
            let ppr = ppr_mut(p);
            apply_paragraph(ppr, o, !numbered);
            let mark = ppr.child_or_insert_ordered("rPr", schema::PPR);
            set_font_size(mark, &o.font, o.font_size);
        });
        for_each_run_mut(body, &mut |r| {
            set_font_size(rpr_mut(r), &o.font, o.font_size)
        });
    }
    pkg.set_xml(&main, &doc);

    if o.apply_to_all_text {
        for part in header_footer_parts(pkg, &main)? {
            pkg.edit_xml(&part, |hf| {
                for_each_run_mut(&mut hf.root, &mut |r| {
                    set_font_size(rpr_mut(r), &o.font, o.font_size)
                });
                Ok(())
            })?;
        }
    }

    if o.hide_spelling_errors {
        let settings = ensure_settings(pkg, &main)?;
        pkg.edit_xml(&settings, |s| {
            set_setting(&mut s.root, "hideSpellingErrors", true);
            set_setting(&mut s.root, "hideGrammaticalErrors", true);
            Ok(())
        })?;
    }

    let margins = match &o.margins {
        Some(m) => format!(", lề {}/{}/{}/{} cm", m.top, m.bottom, m.left, m.right),
        None => String::new(),
    };
    let scope = if o.apply_to_all_text {
        format!(" cho toàn bộ {paragraphs} đoạn")
    } else {
        " cho kiểu định dạng mặc định".to_string()
    };
    Ok(Outcome::modified(format!(
        "Đã đặt {} {}pt, giãn dòng {}, khổ {}{margins}{scope}.",
        o.font,
        o.font_size,
        o.line_spacing,
        paper_name(o.paper)
    )))
}

pub fn apply_defaults_to_template(pkg: &mut Package, o: &WordFormatOptions) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let styles = ensure_styles(pkg, &main)?;
    pkg.edit_xml(&styles, |doc| {
        apply_styles(&mut doc.root, o);
        Ok(())
    })?;
    pkg.edit_xml(&main, |doc| {
        let body = body_mut(doc)?;
        apply_page_setup(body, o.paper, o.margins.as_ref());
        Ok(())
    })?;
    if o.hide_spelling_errors {
        let settings = ensure_settings(pkg, &main)?;
        pkg.edit_xml(&settings, |s| {
            set_setting(&mut s.root, "hideSpellingErrors", true);
            set_setting(&mut s.root, "hideGrammaticalErrors", true);
            Ok(())
        })?;
    }
    Ok(Outcome::modified(format!(
        "Đã đặt mặc định cho template: {} {}pt, giãn dòng {}, khổ {}.",
        o.font,
        o.font_size,
        o.line_spacing,
        paper_name(o.paper)
    )))
}

/// Thông số Heading theo NĐ30 như bản gốc: (đậm, nghiêng, IN HOA).
const ND30_LEVELS: [(bool, bool, bool); 4] = [
    (true, false, true),
    (true, false, false),
    (true, true, false),
    (false, true, false),
];

fn toggle(name: &str, on: bool) -> Element {
    let e = Element::new(format!("w:{name}"));
    if on {
        e
    } else {
        e.with_attr("w:val", "0")
    }
}

/// Tìm mọi style là Heading cấp `level`: styleId `HeadingN`, tên `heading N` hoặc tên Việt `Tiêu đề N`.
fn heading_ids(styles: &Element, level: usize) -> Vec<String> {
    let id = format!("Heading{level}");
    let names = [format!("heading {level}"), format!("tiêu đề {level}")];
    styles
        .elements()
        .filter(|s| s.local() == "style" && s.attr_local("type") == Some("paragraph"))
        .filter(|s| {
            s.attr_local("styleId") == Some(id.as_str())
                || s.child("name")
                    .and_then(|n| n.attr_local("val"))
                    .is_some_and(|n| names.contains(&n.to_lowercase()))
        })
        .filter_map(|s| s.attr_local("styleId").map(str::to_string))
        .collect()
}

pub fn nd30_headings(pkg: &mut Package) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let styles = ensure_styles(pkg, &main)?;
    pkg.edit_xml(&styles, |doc| {
        let root = &mut doc.root;
        let normal = ensure_normal_style(root);
        for (index, &(bold, italic, caps)) in ND30_LEVELS.iter().enumerate() {
            let level = index + 1;
            let mut ids = heading_ids(root, level);
            if ids.is_empty() {
                let id = format!("Heading{level}");
                root.insert_ordered(
                    Element::new("w:style")
                        .with_attr("w:type", "paragraph")
                        .with_attr("w:styleId", id.clone())
                        .with_child(w_val("name", format!("heading {level}"))),
                    schema::STYLES,
                );
                ids.push(id);
            }
            for id in ids {
                let style = style_mut(root, &id).expect("vừa tìm");
                style.remove_children(&["hidden", "semiHidden", "unhideWhenUsed", "autoRedefine"]);
                set_ordered(style, w_val("basedOn", normal.clone()), schema::STYLE);
                set_ordered(style, w_val("next", normal.clone()), schema::STYLE);
                set_ordered(style, w_val("uiPriority", level.to_string()), schema::STYLE);
                set_ordered(style, Element::new("w:qFormat"), schema::STYLE);

                let ppr = style_props(style, "pPr");
                let sp = spacing_element(ppr.child("spacing"), 1.5, 6.0, 0.0);
                set_ppr_child(ppr, sp);
                let mut ind = ppr
                    .child("ind")
                    .cloned()
                    .unwrap_or_else(|| Element::new("w:ind"));
                for key in ["w:hanging", "w:hangingChars", "w:firstLineChars"] {
                    ind.remove_attr(key);
                }
                ind.set_attr("w:firstLine", cm_to_twips(1.27).to_string());
                set_ppr_child(ppr, ind);
                set_ppr_child(ppr, w_val("outlineLvl", (level - 1).to_string()));

                let rpr = style_props(style, "rPr");
                set_font_size(rpr, "Times New Roman", 14.0);
                set_rpr_child(rpr, toggle("b", bold));
                set_rpr_child(rpr, toggle("bCs", bold));
                set_rpr_child(rpr, toggle("i", italic));
                set_rpr_child(rpr, toggle("iCs", italic));
                set_rpr_child(rpr, toggle("caps", caps));
                set_rpr_child(rpr, w_val("color", "000000"));
            }
        }
        // Bỏ cờ ẩn của Heading trong latentStyles để chúng hiện trong bộ style nhanh.
        if let Some(latent) = root.child_mut("latentStyles") {
            for e in latent.elements_mut() {
                let is_heading = e.attr_local("name").is_some_and(|n| {
                    matches!(
                        n.to_lowercase().as_str(),
                        "heading 1" | "heading 2" | "heading 3" | "heading 4"
                    )
                });
                if is_heading {
                    e.set_attr("w:semiHidden", "0");
                    e.set_attr("w:unhideWhenUsed", "0");
                    e.set_attr("w:qFormat", "1");
                }
            }
        }
        Ok(())
    })?;
    Ok(Outcome::modified(
        "Đã thiết lập đề mục cấp 1–4 theo NĐ30: Times New Roman 14, giãn dòng 1,5, cách trên 6pt, thụt đầu dòng 1,27 cm; cấp 1 IN HOA đậm, cấp 2 đậm, cấp 3 đậm nghiêng, cấp 4 nghiêng.",
    ))
}
