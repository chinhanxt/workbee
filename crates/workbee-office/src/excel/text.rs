//! Biến đổi mọi chữ của workbook (đổi bảng mã tiếng Việt, đổi hoa/thường).
//!
//! Áp cho chuỗi dùng chung, chuỗi trong ô (`inlineStr`) và bình luận. Không đụng công thức, kết quả
//! công thức (`t="str"`), tên sheet hay Name, vì đổi chúng làm hỏng tham chiếu.

use crate::error::Result;
use crate::package::Package;
use std::collections::HashMap;

use crate::task::{CaseMode, CaseOptions, EncodingOptions, Outcome, VnEncoding};
use crate::xml::Element;

use super::sheets::list_sheets;
use super::styles::{shared_strings_part, styles_part};

pub type TextFn<'a> = &'a dyn Fn(&str) -> String;
pub type FontFn<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Đổi chữ trong một mục chuỗi (`si`, `is`, `text`) gồm `t` trực tiếp và/hoặc các run `r/t`.
///
/// Nhiều run: biến đổi cả chuỗi ghép để giữ ngữ cảnh (hoa đầu câu), rồi chia lại theo số ký tự
/// từng run; nếu số ký tự đổi (đổi bảng mã VNI dùng 2 ký tự cho 1 chữ) thì biến đổi từng run riêng.
pub fn transform_item(item: &mut Element, f: TextFn, font_map: Option<FontFn>) -> bool {
    let texts: Vec<String> = item
        .elements()
        .filter_map(|e| match e.local() {
            "t" => Some(e.text()),
            "r" => Some(e.child("t").map(Element::text).unwrap_or_default()),
            _ => None,
        })
        .collect();
    let mut changed = false;
    if !texts.is_empty() {
        let new_texts: Vec<String> = if texts.len() == 1 {
            vec![f(&texts[0])]
        } else {
            let whole = f(&texts.concat());
            let total: usize = texts.iter().map(|t| t.chars().count()).sum();
            if whole.chars().count() == total {
                let mut chars = whole.chars();
                texts
                    .iter()
                    .map(|t| chars.by_ref().take(t.chars().count()).collect())
                    .collect()
            } else {
                texts.iter().map(|t| f(t)).collect()
            }
        };
        let mut queue = new_texts.into_iter();
        for e in item.elements_mut() {
            let target = match e.local() {
                "t" => Some(&mut *e),
                "r" => e.child_mut("t"),
                _ => None,
            };
            let Some(t) = target else {
                continue;
            };
            let Some(new) = queue.next() else {
                break;
            };
            if t.text() != new {
                set_t(t, new);
                changed = true;
            }
        }
    }
    if let Some(map) = font_map {
        for run in item.elements_mut().filter(|e| e.local() == "r") {
            if let Some(font) = run.child_mut("rPr").and_then(|p| p.child_mut("rFont")) {
                if let Some(new) = font.attr("val").and_then(map) {
                    font.set_attr("val", new);
                    changed = true;
                }
            }
        }
    }
    changed
}

/// Đặt chữ cho `t`, giữ khoảng trắng đầu/cuối bằng `xml:space="preserve"`.
fn set_t(t: &mut Element, text: String) {
    if text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) {
        t.set_attr("xml:space", "preserve");
    }
    t.set_text(text);
}

/// Biến đổi mọi chữ của workbook; trả số mục chữ và font đã đổi.
pub fn transform_strings(pkg: &mut Package, f: TextFn, font_map: Option<FontFn>) -> Result<usize> {
    let mut count = 0usize;
    if let Some(part) = shared_strings_part(pkg)? {
        pkg.edit_xml(&part, |doc| {
            for si in doc.root.elements_mut().filter(|e| e.local() == "si") {
                if transform_item(si, f, font_map) {
                    count += 1;
                }
            }
            Ok(())
        })?;
    }
    for sheet in list_sheets(pkg)? {
        let mut doc = pkg.xml(&sheet.part)?;
        let mut sheet_changed = 0usize;
        if let Some(data) = doc.root.child_mut("sheetData") {
            for row in data.elements_mut().filter(|e| e.local() == "row") {
                for cell in row.elements_mut().filter(|e| e.local() == "c") {
                    if cell.attr("t") != Some("inlineStr") {
                        continue;
                    }
                    if let Some(is) = cell.child_mut("is") {
                        if transform_item(is, f, font_map) {
                            sheet_changed += 1;
                        }
                    }
                }
            }
        }
        if sheet_changed > 0 {
            count += sheet_changed;
            pkg.set_xml(&sheet.part, &doc);
        }
    }
    let comment_parts: Vec<String> = pkg
        .part_names()
        .filter(|n| {
            let file = n.rsplit('/').next().unwrap_or(n);
            n.starts_with("xl/") && file.starts_with("comments") && file.ends_with(".xml")
        })
        .map(str::to_string)
        .collect();
    for part in comment_parts {
        pkg.edit_xml(&part, |doc| {
            if let Some(list) = doc.root.child_mut("commentList") {
                for comment in list.elements_mut().filter(|e| e.local() == "comment") {
                    if let Some(text) = comment.child_mut("text") {
                        if transform_item(text, f, font_map) {
                            count += 1;
                        }
                    }
                }
            }
            Ok(())
        })?;
    }
    if let (Some(map), Some(part)) = (font_map, styles_part(pkg)?) {
        pkg.edit_xml(&part, |doc| {
            let mut fonts: Vec<&mut Element> = Vec::new();
            for e in doc.root.elements_mut() {
                match e.local() {
                    "fonts" => fonts.extend(e.elements_mut().filter(|x| x.local() == "font")),
                    "dxfs" => {
                        for dxf in e.elements_mut().filter(|x| x.local() == "dxf") {
                            fonts.extend(dxf.elements_mut().filter(|x| x.local() == "font"));
                        }
                    }
                    _ => {}
                }
            }
            for font in fonts {
                if let Some(name) = font.child_mut("name") {
                    if let Some(new) = name.attr("val").and_then(map) {
                        name.set_attr("val", new);
                        count += 1;
                    }
                }
            }
            Ok(())
        })?;
    }
    Ok(count)
}

pub fn convert_encoding(pkg: &mut Package, o: &EncodingOptions) -> Result<Outcome> {
    if o.from == o.to {
        return Ok(Outcome::unchanged("Bảng mã nguồn và đích giống nhau."));
    }
    let (from, to) = (o.from, o.to);
    let convert = move |s: &str| crate::vn::convert(s, from, to);
    let unicode_font = o.unicode_font.clone();
    let fonts = move |name: &str| crate::vn::font_for(to, name, &unicode_font);
    // Ba bước: đổi chữ, viết hoa phần dùng font TCVN3 chữ hoa (lúc tên font còn nguyên), rồi đổi font.
    let mut count = transform_strings(pkg, &convert, None)?;
    if from == VnEncoding::Tcvn3 && is_unicode_family(to) {
        count += uppercase_tcvn3_upper_fonts(pkg)?;
    }
    if o.change_font {
        let keep = |s: &str| s.to_string();
        count += transform_strings(pkg, &keep, Some(&fonts))?;
    }
    if count == 0 {
        return Ok(Outcome::unchanged("Không có chữ nào cần đổi bảng mã."));
    }
    Ok(Outcome::modified(format!(
        "Đã đổi bảng mã {} → {} cho {count} mục chữ/font.",
        from.label(),
        to.label()
    )))
}

fn is_unicode_family(enc: VnEncoding) -> bool {
    matches!(
        enc,
        VnEncoding::Unicode | VnEncoding::UnicodeComposite | VnEncoding::Viqr
    )
}

fn to_upper(s: &str) -> String {
    crate::vn::change_case(s, CaseMode::Upper)
}

/// Viết hoa phần chữ của mục `item` hiển thị bằng font TCVN3 chữ hoa. `default_upper`: font của ô
/// là font chữ hoa (áp cho `t` trực tiếp và run không ghi font riêng).
fn uppercase_item(item: &mut Element, default_upper: bool) -> bool {
    let mut changed = false;
    for e in item.elements_mut() {
        let upper = match e.local() {
            "t" => default_upper,
            "r" => match e.child("rPr").and_then(|p| p.child("rFont")).and_then(|f| f.attr("val")) {
                Some(font) => crate::vn::is_tcvn3_upper_font(font),
                None => default_upper,
            },
            _ => false,
        };
        if !upper {
            continue;
        }
        let target = if e.local() == "t" { Some(e) } else { e.child_mut("t") };
        if let Some(t) = target {
            let new = to_upper(&t.text());
            if new != t.text() {
                set_t(t, new);
                changed = true;
            }
        }
    }
    changed
}

/// TCVN3 không có mã cho chữ hoa có dấu: chữ hoa được gõ bằng chữ thường trên font `.VnTimeH`...
/// Sau khi đổi sang Unicode, những chữ đó phải viết hoa thật, nếu không đổi font sẽ thành chữ thường.
///
/// Chuỗi dùng chung vừa được ô font chữ hoa vừa được ô font thường dùng thì nhân bản thành chuỗi mới
/// cho các ô font chữ hoa.
fn uppercase_tcvn3_upper_fonts(pkg: &mut Package) -> Result<usize> {
    let upper_xf: Vec<bool> = match styles_part(pkg)? {
        Some(part) => {
            let styles = pkg.xml(&part)?;
            let fonts: Vec<bool> = styles
                .root
                .child("fonts")
                .map(|f| {
                    f.children_named("font")
                        .map(|font| {
                            font.child("name")
                                .and_then(|n| n.attr("val"))
                                .is_some_and(crate::vn::is_tcvn3_upper_font)
                        })
                        .collect()
                })
                .unwrap_or_default();
            styles
                .root
                .child("cellXfs")
                .map(|x| {
                    x.children_named("xf")
                        .map(|xf| {
                            let id: usize = xf.attr("fontId").and_then(|v| v.parse().ok()).unwrap_or(0);
                            fonts.get(id).copied().unwrap_or(false)
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        None => Vec::new(),
    };
    let is_upper_cell = |cell: &Element| -> bool {
        let s: usize = cell.attr("s").and_then(|v| v.parse().ok()).unwrap_or(0);
        upper_xf.get(s).copied().unwrap_or(false)
    };
    let sheets = list_sheets(pkg)?;
    // (dùng bởi ô font chữ hoa, dùng bởi ô font thường) theo chỉ số chuỗi dùng chung.
    let mut usage: HashMap<usize, (bool, bool)> = HashMap::new();
    for sheet in &sheets {
        let doc = pkg.xml(&sheet.part)?;
        for cell in doc.root.descendants("c") {
            if cell.attr("t") != Some("s") || cell.child("f").is_some() {
                continue;
            }
            let Some(index) = cell.child("v").and_then(|v| v.text().trim().parse().ok()) else {
                continue;
            };
            let slot = usage.entry(index).or_default();
            if is_upper_cell(cell) {
                slot.0 = true;
            } else {
                slot.1 = true;
            }
        }
    }
    let mut count = 0usize;
    let mut moved: HashMap<usize, usize> = HashMap::new();
    if let Some(part) = shared_strings_part(pkg)? {
        pkg.edit_xml(&part, |doc| {
            let originals: Vec<Element> = doc.root.children_named("si").cloned().collect();
            let mut next = originals.len();
            for (index, si) in doc
                .root
                .elements_mut()
                .filter(|e| e.local() == "si")
                .enumerate()
            {
                let (by_upper, by_normal) = usage.get(&index).copied().unwrap_or((false, false));
                if by_upper && !by_normal {
                    if uppercase_item(si, true) {
                        count += 1;
                    }
                } else if uppercase_item(si, false) {
                    count += 1;
                }
            }
            for (i, original) in originals.iter().enumerate() {
                let (by_upper, by_normal) = usage.get(&i).copied().unwrap_or((false, false));
                if by_upper && by_normal {
                    let mut copy = original.clone();
                    if uppercase_item(&mut copy, true) {
                        doc.root.children.push(crate::xml::Node::Element(copy));
                        moved.insert(i, next);
                        next += 1;
                        count += 1;
                    }
                }
            }
            if !moved.is_empty() {
                doc.root.set_attr("uniqueCount", next.to_string());
            }
            Ok(())
        })?;
    }
    for sheet in &sheets {
        let mut doc = pkg.xml(&sheet.part)?;
        let mut changed = false;
        if let Some(data) = doc.root.child_mut("sheetData") {
            for row in data.elements_mut().filter(|e| e.local() == "row") {
                for cell in row.elements_mut().filter(|e| e.local() == "c") {
                    let upper = is_upper_cell(cell);
                    match cell.attr("t") {
                        Some("inlineStr") => {
                            if let Some(is) = cell.child_mut("is") {
                                if uppercase_item(is, upper) {
                                    changed = true;
                                    count += 1;
                                }
                            }
                        }
                        Some("s") if upper && cell.child("f").is_none() => {
                            let index = cell.child("v").and_then(|v| v.text().trim().parse::<usize>().ok());
                            if let Some(new) = index.and_then(|i| moved.get(&i)) {
                                if let Some(v) = cell.child_mut("v") {
                                    v.set_text(new.to_string());
                                    changed = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if changed {
            pkg.set_xml(&sheet.part, &doc);
        }
    }
    let comment_parts: Vec<String> = pkg
        .part_names()
        .filter(|n| {
            let file = n.rsplit('/').next().unwrap_or(n);
            n.starts_with("xl/") && file.starts_with("comments") && file.ends_with(".xml")
        })
        .map(str::to_string)
        .collect();
    for part in comment_parts {
        pkg.edit_xml(&part, |doc| {
            if let Some(list) = doc.root.child_mut("commentList") {
                for comment in list.elements_mut().filter(|e| e.local() == "comment") {
                    if let Some(text) = comment.child_mut("text") {
                        if uppercase_item(text, false) {
                            count += 1;
                        }
                    }
                }
            }
            Ok(())
        })?;
    }
    Ok(count)
}

pub fn change_case(pkg: &mut Package, o: &CaseOptions) -> Result<Outcome> {
    let mode = o.mode;
    let f = move |s: &str| crate::vn::change_case(s, mode);
    let count = transform_strings(pkg, &f, None)?;
    if count == 0 {
        return Ok(Outcome::unchanged("Không có chữ nào cần đổi hoa/thường."));
    }
    Ok(Outcome::modified(format!("Đã đổi hoa/thường cho {count} mục chữ.")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich(parts: &[&str]) -> Element {
        let mut si = Element::new("si");
        for p in parts {
            si = si.with_child(
                Element::new("r")
                    .with_child(Element::new("rPr").with_child(Element::new("rFont").with_attr("val", ".VnTime")))
                    .with_child(Element::new("t").with_text(*p)),
            );
        }
        si
    }

    #[test]
    fn keeps_run_boundaries_when_length_is_preserved() {
        let mut si = rich(&["xin ", "chào"]);
        let upper = |s: &str| s.to_uppercase();
        assert!(transform_item(&mut si, &upper, None));
        let texts: Vec<_> = si.children_named("r").map(|r| r.child("t").unwrap().text()).collect();
        assert_eq!(texts, ["XIN ", "CHÀO"]);
        assert_eq!(si.children_named("r").next().unwrap().child("t").unwrap().attr("xml:space"), Some("preserve"));
    }

    #[test]
    fn converts_each_run_when_length_changes_and_maps_fonts() {
        let mut si = rich(&["ab", "cd"]);
        let shrink = |s: &str| s.chars().step_by(2).collect::<String>();
        let fonts = |f: &str| (f == ".VnTime").then(|| "Times New Roman".to_string());
        assert!(transform_item(&mut si, &shrink, Some(&fonts)));
        let texts: Vec<_> = si.children_named("r").map(|r| r.child("t").unwrap().text()).collect();
        assert_eq!(texts, ["a", "c"]);
        let font = si.children_named("r").next().unwrap().child("rPr").unwrap().child("rFont").unwrap();
        assert_eq!(font.attr("val"), Some("Times New Roman"));
    }

    #[test]
    fn plain_item_is_transformed_once() {
        let mut si = Element::new("si").with_child(Element::new("t").with_text("abc"));
        let upper = |s: &str| s.to_uppercase();
        assert!(transform_item(&mut si, &upper, None));
        assert_eq!(si.child("t").unwrap().text(), "ABC");
        assert!(!transform_item(&mut si, &upper, None));
    }
}
