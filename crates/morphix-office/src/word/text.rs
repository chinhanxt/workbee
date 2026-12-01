//! Biến đổi chữ trong mọi mạch chữ của tài liệu: đổi bảng mã, đổi hoa/thường.
//!
//! Chữ của một đoạn được ghép lại, biến đổi một lần (để "hoa đầu câu" và ký tự VNI hai byte nằm
//! vắt qua hai run vẫn đúng), rồi chia lại cho từng `w:t` theo vị trí tương ứng nên định dạng của
//! từng run được giữ.

use std::collections::HashMap;

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{CaseMode, CaseOptions, EncodingOptions, Outcome, VnEncoding};
use crate::vn;
use crate::xml::{Element, Node};

use super::common::{fix_space_attr, main_part, related_one, story_parts};

/// Font của style: (font riêng, style cha).
#[derive(Default)]
pub(crate) struct StyleFonts {
    styles: HashMap<String, (Option<String>, Option<String>)>,
    default_paragraph: Option<String>,
    doc_default: Option<String>,
}

fn rfonts_name(rpr: Option<&Element>) -> Option<String> {
    let fonts = rpr?.child("rFonts")?;
    fonts
        .attr_local("ascii")
        .or_else(|| fonts.attr_local("hAnsi"))
        .map(str::to_string)
}

impl StyleFonts {
    pub(crate) fn load(pkg: &Package, main: &str) -> Result<StyleFonts> {
        let mut out = StyleFonts::default();
        let Some(part) = related_one(pkg, main, "styles")? else {
            return Ok(out);
        };
        let doc = pkg.xml(&part)?;
        out.doc_default = doc
            .root
            .child("docDefaults")
            .and_then(|d| d.child("rPrDefault"))
            .and_then(|r| rfonts_name(r.child("rPr")));
        for s in doc.root.children_named("style") {
            let Some(id) = s.attr_local("styleId") else {
                continue;
            };
            if s.attr_local("type") == Some("paragraph")
                && matches!(s.attr_local("default"), Some("1" | "true" | "on"))
            {
                out.default_paragraph = Some(id.to_string());
            }
            let based = s
                .child("basedOn")
                .and_then(|b| b.attr_local("val"))
                .map(str::to_string);
            out.styles
                .insert(id.to_string(), (rfonts_name(s.child("rPr")), based));
        }
        Ok(out)
    }

    fn style_font(&self, id: &str) -> Option<String> {
        let mut current = Some(id.to_string());
        for _ in 0..16 {
            let (font, based) = self.styles.get(current.as_deref()?)?;
            if let Some(f) = font {
                return Some(f.clone());
            }
            current = based.clone();
        }
        None
    }

    /// Font thật của một run: run → style ký tự → style đoạn → mặc định tài liệu.
    pub(crate) fn resolve(&self, run_rpr: Option<&Element>, para_style: Option<&str>) -> String {
        if let Some(f) = rfonts_name(run_rpr) {
            return f;
        }
        if let Some(id) = run_rpr
            .and_then(|r| r.child("rStyle"))
            .and_then(|s| s.attr_local("val"))
        {
            if let Some(f) = self.style_font(id) {
                return f;
            }
        }
        let para = para_style
            .map(str::to_string)
            .or_else(|| self.default_paragraph.clone());
        if let Some(f) = para.and_then(|id| self.style_font(&id)) {
            return f;
        }
        self.doc_default.clone().unwrap_or_default()
    }
}

/// Một mẩu chữ: `w:t` hoặc `w:softHyphen` (khi được tính là ký tự U+00AD).
struct Seg {
    path: Vec<usize>,
    soft: bool,
    font: String,
}

/// Bối cảnh khi gom mẩu chữ.
struct Ctx<'a> {
    fonts: &'a StyleFonts,
    soft: bool,
}

fn collect(
    e: &Element,
    path: &mut Vec<usize>,
    ctx: &Ctx,
    para_style: Option<&str>,
    run_rpr: Option<&Element>,
    current: &mut Vec<Seg>,
    groups: &mut Vec<Vec<Seg>>,
) {
    for (index, node) in e.children.iter().enumerate() {
        let Node::Element(c) = node else { continue };
        path.push(index);
        match c.local() {
            "p" => {
                let style = c
                    .child("pPr")
                    .and_then(|p| p.child("pStyle"))
                    .and_then(|s| s.attr_local("val"));
                let mut mine = Vec::new();
                collect(c, path, ctx, style, None, &mut mine, groups);
                if !mine.is_empty() {
                    groups.push(mine);
                }
            }
            "r" => collect(c, path, ctx, para_style, c.child("rPr"), current, groups),
            "t" => current.push(Seg {
                path: path.clone(),
                soft: false,
                font: ctx.fonts.resolve(run_rpr, para_style),
            }),
            "softHyphen" if ctx.soft => current.push(Seg {
                path: path.clone(),
                soft: true,
                font: ctx.fonts.resolve(run_rpr, para_style),
            }),
            // Mã trường, chữ đã xoá, thuộc tính: không phải chữ hiển thị.
            "instrText" | "delText" | "pPr" | "rPr" | "sectPr" => {}
            _ => collect(c, path, ctx, para_style, run_rpr, current, groups),
        }
        path.pop();
    }
}

fn at_mut<'a>(root: &'a mut Element, path: &[usize]) -> &'a mut Element {
    let mut e = root;
    for &i in path {
        e = match &mut e.children[i] {
            Node::Element(c) => c,
            _ => unreachable!("đường dẫn trỏ tới phần tử"),
        };
    }
    e
}

fn at<'a>(root: &'a Element, path: &[usize]) -> &'a Element {
    let mut e = root;
    for &i in path {
        e = match &e.children[i] {
            Node::Element(c) => c,
            _ => unreachable!("đường dẫn trỏ tới phần tử"),
        };
    }
    e
}

/// Chia chữ đã biến đổi theo mẩu: vị trí cắt của mẩu i là độ dài biến đổi của phần đầu tới hết
/// mẩu i (biến đổi theo tiền tố), nên ký tự ghép từ hai mẩu rơi đúng vào mẩu chứa phần đầu.
fn redistribute(texts: &[String], f: &dyn Fn(&str) -> String) -> Vec<String> {
    let joined: String = texts.concat();
    let out: Vec<char> = f(&joined).chars().collect();
    if texts.len() == 1 {
        return vec![out.into_iter().collect()];
    }
    let mut result = Vec::with_capacity(texts.len());
    let mut prefix = String::new();
    let mut last_cut = 0usize;
    for (i, t) in texts.iter().enumerate() {
        prefix.push_str(t);
        let cut = if i + 1 == texts.len() {
            out.len()
        } else if texts.len() > 400 {
            // WHY: đoạn quá nhiều mẩu thì cắt theo độ dài gốc để tránh chi phí bậc hai.
            (last_cut + t.chars().count()).min(out.len())
        } else {
            f(&prefix).chars().count().min(out.len())
        };
        let cut = cut.max(last_cut);
        result.push(out[last_cut..cut].iter().collect());
        last_cut = cut;
    }
    result
}

/// Hàm biến đổi chữ.
pub type TextFn<'a> = &'a dyn Fn(&str) -> String;
/// Đổi tên font; `None` = giữ font.
pub type FontMap<'a> = &'a dyn Fn(&str) -> Option<String>;
/// Sửa thêm một mẩu theo font gốc của nó.
pub type PostFn<'a> = &'a dyn Fn(&str, &str) -> String;

/// Cách biến đổi chữ cho mọi mạch chữ.
pub(crate) struct Transform<'a> {
    pub f: TextFn<'a>,
    /// Mẩu nào được biến đổi, theo font thật của nó.
    pub eligible: &'a dyn Fn(&str) -> bool,
    /// Sửa thêm từng mẩu sau khi chia lại (theo font gốc).
    pub post: Option<PostFn<'a>>,
    /// Coi `w:softHyphen` là ký tự U+00AD (chữ "ư" của TCVN3).
    pub soft_hyphen: bool,
    pub font_map: Option<FontMap<'a>>,
}

fn transform_root(root: &mut Element, fonts: &StyleFonts, t: &Transform) -> usize {
    let mut groups = Vec::new();
    let mut stray = Vec::new();
    let ctx = Ctx {
        fonts,
        soft: t.soft_hyphen,
    };
    collect(
        root,
        &mut Vec::new(),
        &ctx,
        None,
        None,
        &mut stray,
        &mut groups,
    );
    if !stray.is_empty() {
        groups.push(stray);
    }
    let mut changed = 0;
    for group in groups {
        let segs: Vec<&Seg> = group.iter().filter(|s| (t.eligible)(&s.font)).collect();
        if segs.is_empty() {
            continue;
        }
        let texts: Vec<String> = segs
            .iter()
            .map(|s| {
                if s.soft {
                    "\u{ad}".to_string()
                } else {
                    at(root, &s.path).text()
                }
            })
            .collect();
        let mut new = redistribute(&texts, t.f);
        if let Some(post) = t.post {
            for (text, seg) in new.iter_mut().zip(&segs) {
                *text = post(text, &seg.font);
            }
        }
        if new == texts {
            continue;
        }
        changed += 1;
        for (seg, text) in segs.iter().zip(new) {
            let e = at_mut(root, &seg.path);
            if seg.soft {
                // Ký tự mềm đã thành chữ thật (thường là "ư"): đổi phần tử thành `w:t`.
                *e = Element::new("w:t").with_text(text);
            } else {
                e.set_text(text);
            }
            fix_space_attr(e);
        }
    }
    changed
}

/// Gộp các `w:t` đứng liền nhau trong cùng run (sau khi `w:softHyphen` thành chữ).
fn merge_adjacent_texts(root: &mut Element) {
    root.walk_mut(&mut |e| {
        if e.local() != "r" {
            return;
        }
        let old = std::mem::take(&mut e.children);
        for node in old {
            let is_t = matches!(&node, Node::Element(c) if c.local() == "t");
            if is_t {
                if let Some(Node::Element(prev)) = e.children.last_mut() {
                    if prev.local() == "t" {
                        let Node::Element(cur) = node else {
                            unreachable!()
                        };
                        let joined = prev.text() + &cur.text();
                        prev.set_text(joined);
                        fix_space_attr(prev);
                        continue;
                    }
                }
            }
            e.children.push(node);
        }
    });
}

fn map_fonts(root: &mut Element, map: &dyn Fn(&str) -> Option<String>) {
    root.walk_mut(&mut |e| {
        if e.local() != "rFonts" {
            return;
        }
        for key in ["w:ascii", "w:hAnsi", "w:cs", "w:eastAsia"] {
            if let Some(new) = e.attr(key).and_then(map) {
                e.set_attr(key, new);
            }
        }
    });
}

/// Áp `t` lên mọi mạch chữ (thân, header, footer, chú thích, bình luận) và đổi font nếu cần.
/// Trả số đoạn đã đổi.
pub(crate) fn apply_transform(pkg: &mut Package, t: &Transform) -> Result<usize> {
    let main = main_part(pkg)?;
    let fonts = StyleFonts::load(pkg, &main)?;
    let mut changed = 0;
    for part in story_parts(pkg, &main)? {
        changed += pkg.edit_xml(&part, |doc| {
            let n = transform_root(&mut doc.root, &fonts, t);
            if t.soft_hyphen && n > 0 {
                merge_adjacent_texts(&mut doc.root);
            }
            if let Some(map) = t.font_map {
                map_fonts(&mut doc.root, map);
            }
            Ok(n)
        })?;
    }
    if let Some(map) = t.font_map {
        for kind in ["styles", "numbering", "fontTable"] {
            if let Some(part) = related_one(pkg, &main, kind)? {
                pkg.edit_xml(&part, |doc| {
                    map_fonts(&mut doc.root, map);
                    if kind == "fontTable" {
                        for font in doc.root.elements_mut() {
                            if let Some(new) = font.attr("w:name").and_then(map) {
                                font.set_attr("w:name", new);
                            }
                        }
                    }
                    Ok(())
                })?;
            }
        }
    }
    Ok(changed)
}

/// Biến đổi mọi chữ bằng `f`, đổi font qua `font_map` (nếu có). Trả số đoạn đã đổi.
pub fn transform_text(
    pkg: &mut Package,
    f: TextFn<'_>,
    font_map: Option<FontMap<'_>>,
) -> Result<usize> {
    apply_transform(
        pkg,
        &Transform {
            f,
            eligible: &|_| true,
            post: None,
            soft_hyphen: false,
            font_map,
        },
    )
}

fn is_unicode_side(enc: VnEncoding) -> bool {
    matches!(
        enc,
        VnEncoding::Unicode | VnEncoding::UnicodeComposite | VnEncoding::Viqr
    )
}


/// Có mẩu chữ nào dùng font thuộc bảng mã `enc` không (font cũ) — để chỉ đổi đúng phần chữ cũ
/// khi tài liệu lẫn chữ Unicode.
fn any_font_with(pkg: &Package, enc: Option<VnEncoding>) -> Result<bool> {
    let main = main_part(pkg)?;
    let fonts = StyleFonts::load(pkg, &main)?;
    for part in story_parts(pkg, &main)? {
        let doc = pkg.xml(&part)?;
        let mut groups = Vec::new();
        let mut stray = Vec::new();
        let ctx = Ctx {
            fonts: &fonts,
            soft: true,
        };
        collect(
            &doc.root,
            &mut Vec::new(),
            &ctx,
            None,
            None,
            &mut stray,
            &mut groups,
        );
        groups.push(stray);
        if groups
            .iter()
            .flatten()
            .any(|s| vn::encoding_for_font(&s.font) == enc)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn convert_encoding(pkg: &mut Package, o: &EncodingOptions) -> Result<Outcome> {
    if o.from == o.to {
        return Err(OfficeError::Invalid(
            "Bảng mã nguồn và bảng mã đích giống nhau.".into(),
        ));
    }
    let from = o.from;
    let to = o.to;
    // Chữ nguồn ở bảng mã cũ: chỉ đổi phần dùng font của bảng mã đó, nếu tài liệu có font như vậy.
    // Chữ nguồn Unicode: chỉ đổi phần không dùng font cũ.
    let restrict = if is_unicode_side(from) {
        any_font_with(pkg, None)?
    } else {
        any_font_with(pkg, Some(from))?
    };
    let eligible = move |font: &str| {
        if !restrict {
            return true;
        }
        let enc = vn::encoding_for_font(font);
        if is_unicode_side(from) {
            enc.is_none()
        } else {
            enc == Some(from)
        }
    };
    let f = move |s: &str| vn::convert(s, from, to);
    // TCVN3 không có mã chữ hoa có dấu: font .VnTimeH hiện chữ thường thành chữ hoa, nên khi về
    // Unicode phải viết hoa thật.
    let upper = move |s: &str, font: &str| {
        if from == VnEncoding::Tcvn3 && is_unicode_side(to) && vn::is_tcvn3_upper_font(font) {
            vn::change_case(s, CaseMode::Upper)
        } else {
            s.to_string()
        }
    };
    let unicode_font = o.unicode_font.clone();
    let font_map = move |font: &str| vn::font_for(to, font, &unicode_font);
    let n = apply_transform(
        pkg,
        &Transform {
            f: &f,
            eligible: &eligible,
            post: Some(&upper),
            soft_hyphen: from == VnEncoding::Tcvn3,
            font_map: if o.change_font { Some(&font_map) } else { None },
        },
    )?;
    Ok(Outcome::modified(format!(
        "Đã đổi bảng mã {} → {} cho {n} đoạn.",
        from.label(),
        to.label()
    )))
}

pub fn change_case(pkg: &mut Package, o: &CaseOptions) -> Result<Outcome> {
    let mode = o.mode;
    let f = move |s: &str| vn::change_case(s, mode);
    let n = transform_text(pkg, &f, None)?;
    let name = match mode {
        CaseMode::Upper => "CHỮ HOA",
        CaseMode::Lower => "chữ thường",
        CaseMode::Sentence => "Hoa đầu câu",
        CaseMode::Title => "Hoa Đầu Mỗi Từ",
        CaseMode::Toggle => "đảo hoa/thường",
    };
    Ok(Outcome::modified(format!(
        "Đã đổi sang {name} cho {n} đoạn."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redistribution_keeps_merged_character_in_first_run() {
        // "a" + "´" (hai mẩu) ghép thành "á": ký tự ghép thuộc mẩu đầu.
        let f = |s: &str| s.replace("a\u{301}", "á");
        let out = redistribute(&["xa".into(), "\u{301}b".into()], &f);
        assert_eq!(out, vec!["xá".to_string(), "b".to_string()]);
    }

    #[test]
    fn redistribution_sentence_case_across_runs() {
        let f = |s: &str| vn::change_case(s, CaseMode::Upper);
        let out = redistribute(&["ab".into(), "c".into()], &f);
        assert_eq!(out, vec!["AB".to_string(), "C".to_string()]);
    }
}
