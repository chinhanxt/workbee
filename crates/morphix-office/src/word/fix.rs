//! Sửa lỗi định dạng nhanh (_TLW_FIXWORDFORMATTING) và đổi ngoặc kép (_TLW_CONVERTQUOTES).

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{Outcome, QuoteOptions, QuoteStyle, WordFixOptions};
use crate::xml::{Element, Node};

use super::common::{body_mut, fix_space_attr, has_visible_content, main_part};
use super::pages::{paragraph_sect, split_paragraph};

/// Đường dẫn (từ `w:p`) tới ngắt dòng mềm đầu tiên (`w:br` không loại hoặc `textWrapping`).
fn first_soft_break(e: &Element, path: &mut Vec<usize>) -> Option<Vec<usize>> {
    for (i, node) in e.children.iter().enumerate() {
        let Node::Element(c) = node else { continue };
        path.push(i);
        let found = match c.local() {
            "br" if matches!(c.attr_local("type"), None | Some("textWrapping")) => {
                Some(path.clone())
            }
            "p" | "pPr" | "rPr" | "drawing" | "pict" | "object" => None,
            _ => first_soft_break(c, path),
        };
        path.pop();
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Tách đoạn tại mọi ngắt dòng mềm (Shift+Enter → Enter) trong một vùng chứa đoạn. Trả số ngắt đã đổi.
fn split_soft_breaks(container: &mut Element) -> usize {
    let mut count = 0;
    let old = std::mem::take(&mut container.children);
    for node in old {
        match node {
            Node::Element(mut p) if p.local() == "p" => loop {
                match first_soft_break(&p, &mut Vec::new()) {
                    Some(path) => {
                        let (left, right) = split_paragraph(&p, &path, true);
                        container.children.push(Node::Element(left));
                        p = right;
                        count += 1;
                    }
                    None => {
                        container.children.push(Node::Element(p));
                        break;
                    }
                }
            },
            Node::Element(mut other) => {
                count += split_soft_breaks(&mut other);
                container.children.push(Node::Element(other));
            }
            other => container.children.push(other),
        }
    }
    count
}

/// Gom các `w:t` theo đoạn (không lấy đoạn lồng trong textbox của đoạn khác).
fn text_groups(
    e: &Element,
    path: &mut Vec<usize>,
    current: &mut Vec<Vec<usize>>,
    out: &mut Vec<Vec<Vec<usize>>>,
) {
    for (i, node) in e.children.iter().enumerate() {
        let Node::Element(c) = node else { continue };
        path.push(i);
        match c.local() {
            "p" => {
                let mut mine = Vec::new();
                text_groups(c, path, &mut mine, out);
                if !mine.is_empty() {
                    out.push(mine);
                }
            }
            "t" => current.push(path.clone()),
            "instrText" | "delText" | "pPr" | "rPr" => {}
            _ => text_groups(c, path, current, out),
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

/// Sửa từng `w:t` của mỗi đoạn theo thứ tự, mang trạng thái qua các run.
fn edit_texts<S>(
    root: &mut Element,
    init: impl Fn(&[String]) -> S,
    mut f: impl FnMut(&mut S, &str) -> String,
) {
    let mut groups = Vec::new();
    let mut stray = Vec::new();
    text_groups(root, &mut Vec::new(), &mut stray, &mut groups);
    if !stray.is_empty() {
        groups.push(stray);
    }
    for group in groups {
        let texts: Vec<String> = group.iter().map(|p| at_mut(root, p).text()).collect();
        let mut state = init(&texts);
        for (path, text) in group.iter().zip(&texts) {
            let new = f(&mut state, text);
            if &new != text {
                let t = at_mut(root, path);
                t.set_text(new);
                fix_space_attr(t);
            }
        }
    }
}

/// Nhiều dấu cách liền nhau (kể cả qua ranh giới run) thành một. Trả số dấu cách đã bỏ.
fn collapse_spaces(root: &mut Element) -> usize {
    let mut removed = 0;
    edit_texts(
        root,
        |_| false,
        |prev_space, text| {
            let mut out = String::with_capacity(text.len());
            for c in text.chars() {
                if c == ' ' && *prev_space {
                    removed += 1;
                    continue;
                }
                *prev_space = c == ' ';
                out.push(c);
            }
            out
        },
    );
    removed
}

/// Sửa bảng: bỏ đoạn trống giữa hai bảng liền nhau (cùng section) để chúng nối lại, cho phép
/// dòng sang trang, bỏ bảng nổi, bỏ "giữ với đoạn sau"/"ngắt trang trước" trong bảng; bỏ đoạn
/// trống và ngắt trang thừa ở cuối tài liệu (gây trang trắng). Trả (đoạn đã bỏ, bảng đã sửa).
fn fix_tables(body: &mut Element) -> (usize, usize) {
    let mut removed = 0;
    // Đoạn trống giữa hai bảng.
    let indices: Vec<usize> = body
        .children
        .iter()
        .enumerate()
        .filter_map(|(i, n)| matches!(n, Node::Element(_)).then_some(i))
        .collect();
    let mut drop = vec![false; body.children.len()];
    let mut i = 0;
    while i < indices.len() {
        let is_tbl =
            |idx: usize| matches!(&body.children[idx], Node::Element(e) if e.local() == "tbl");
        if is_tbl(indices[i]) {
            let mut j = i + 1;
            while j < indices.len() {
                match &body.children[indices[j]] {
                    Node::Element(e)
                        if e.local() == "p"
                            && !has_visible_content(e)
                            && paragraph_sect(e).is_none() =>
                    {
                        j += 1
                    }
                    _ => break,
                }
            }
            if j > i + 1 && j < indices.len() && is_tbl(indices[j]) {
                for k in i + 1..j {
                    drop[indices[k]] = true;
                    removed += 1;
                }
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    let mut index = 0;
    body.children.retain(|_| {
        let keep = !drop[index];
        index += 1;
        keep
    });

    // Đoạn trống / ngắt trang thừa ở cuối.
    loop {
        let blocks: Vec<usize> = body
            .children
            .iter()
            .enumerate()
            .filter_map(|(i, n)| match n {
                Node::Element(e) if e.local() != "sectPr" => Some(i),
                _ => None,
            })
            .collect();
        let [.., before, last] = blocks[..] else {
            break;
        };
        let (Node::Element(prev), Node::Element(tail)) =
            (&body.children[before], &body.children[last])
        else {
            break;
        };
        let tail_empty =
            tail.local() == "p" && !has_visible_content(tail) && paragraph_sect(tail).is_none();
        if tail_empty && prev.local() == "p" && paragraph_sect(prev).is_none() {
            body.children.remove(last);
            removed += 1;
        } else {
            if tail_empty && !tail.descendants("br").is_empty() {
                if let Node::Element(t) = &mut body.children[last] {
                    t.children
                        .retain(|n| !matches!(n, Node::Element(r) if r.local() == "r"));
                }
            }
            break;
        }
    }

    let mut tables = 0;
    for node in body.children.iter_mut() {
        let Node::Element(tbl) = node else { continue };
        if tbl.local() != "tbl" {
            continue;
        }
        tables += 1;
        if let Some(tbl_pr) = tbl.child_mut("tblPr") {
            tbl_pr.remove_children(&["tblpPr", "tblOverlap"]);
        }
        tbl.walk_mut(&mut |e| match e.local() {
            "trPr" => {
                e.remove_children(&["cantSplit"]);
            }
            "pPr" => {
                e.remove_children(&["keepNext", "pageBreakBefore"]);
            }
            _ => {}
        });
    }
    (removed, tables)
}

pub fn fix(pkg: &mut Package, o: &WordFixOptions) -> Result<Outcome> {
    if !o.line_breaks && !o.whitespace && !o.split_tables {
        return Err(OfficeError::Invalid("Chưa chọn lỗi nào cần sửa.".into()));
    }
    let main = main_part(pkg)?;
    let mut doc = pkg.xml(&main)?;
    let body = body_mut(&mut doc)?;
    let mut notes = Vec::new();
    if o.line_breaks {
        let n = split_soft_breaks(body);
        notes.push(format!("{n} ngắt dòng mềm thành xuống đoạn"));
    }
    if o.whitespace {
        let n = collapse_spaces(body);
        notes.push(format!("bỏ {n} dấu cách thừa"));
    }
    if o.split_tables {
        let (removed, tables) = fix_tables(body);
        notes.push(format!("sửa {tables} bảng, bỏ {removed} đoạn trống thừa"));
    }
    pkg.set_xml(&main, &doc);
    Ok(Outcome::modified(format!("Đã sửa: {}.", notes.join("; "))))
}

pub fn quotes(pkg: &mut Package, o: &QuoteOptions) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let mut doc = pkg.xml(&main)?;
    let body = body_mut(&mut doc)?;
    let mut changed = 0;
    match o.style {
        QuoteStyle::Curly => {
            // Như mẫu "(*)" của bản gốc: ghép cặp nháy thẳng trong đoạn; dấu lẻ cuối cùng giữ nguyên.
            edit_texts(
                body,
                |texts| {
                    let total: usize = texts.iter().map(|t| t.matches('"').count()).sum();
                    (total / 2 * 2, 0usize)
                },
                |(pairs, seen), text| {
                    text.chars()
                        .map(|c| {
                            if c == '"' && *seen < *pairs {
                                let open = *seen % 2 == 0;
                                *seen += 1;
                                changed += 1;
                                if open {
                                    '\u{201C}'
                                } else {
                                    '\u{201D}'
                                }
                            } else {
                                c
                            }
                        })
                        .collect()
                },
            );
        }
        QuoteStyle::Straight => {
            edit_texts(
                body,
                |_| (),
                |_, text| {
                    text.chars()
                        .map(|c| match c {
                            '\u{201C}' | '\u{201D}' => {
                                changed += 1;
                                '"'
                            }
                            other => other,
                        })
                        .collect()
                },
            );
        }
    }
    pkg.set_xml(&main, &doc);
    let target = match o.style {
        QuoteStyle::Curly => "“...”",
        QuoteStyle::Straight => "\"...\"",
    };
    Ok(Outcome::modified(format!(
        "Đã đổi {changed} dấu ngoặc kép sang {target}."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::Document;

    fn body(xml: &str) -> Element {
        let src = format!(r#"<w:document xmlns:w="urn:w"><w:body>{xml}</w:body></w:document>"#);
        Document::parse(src.as_bytes(), "d")
            .unwrap()
            .root
            .child("body")
            .unwrap()
            .clone()
    }

    #[test]
    fn soft_breaks_become_paragraphs() {
        let mut b = body(
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>A</w:t><w:br/><w:t>B</w:t><w:br w:type="textWrapping"/><w:t>C</w:t></w:r></w:p>"#,
        );
        assert_eq!(split_soft_breaks(&mut b), 2);
        let texts: Vec<_> = b.children_named("p").map(|p| p.text()).collect();
        assert_eq!(texts, ["A", "B", "C"]);
        assert!(b
            .children_named("p")
            .all(|p| p.descendants("jc").len() == 1));
    }

    #[test]
    fn spaces_collapse_across_runs() {
        let mut b = body(
            r#"<w:p><w:r><w:t xml:space="preserve">a  </w:t></w:r><w:r><w:t xml:space="preserve"> b</w:t></w:r></w:p>"#,
        );
        assert_eq!(collapse_spaces(&mut b), 2);
        assert_eq!(b.text(), "a b");
    }

    #[test]
    fn empty_paragraph_between_tables_is_removed() {
        let tbl = r#"<w:tbl><w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
        let mut b = body(&format!("{tbl}<w:p/>{tbl}<w:p><w:r><w:t>end</w:t></w:r></w:p><w:p/><w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>"));
        let (removed, tables) = fix_tables(&mut b);
        assert_eq!(tables, 2);
        assert_eq!(removed, 3);
        assert!(b.descendants("cantSplit").is_empty());
        assert_eq!(b.elements().count(), 3);
    }
}
