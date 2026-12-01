//! Ranh giới trang và chèn Section Break theo trang.
//!
//! WHY: không có Word để tính bố cục, nên trang được xác định từ các dấu có sẵn trong file:
//! ngắt trang (`w:br w:type="page"`), `w:pageBreakBefore`, Section Break sang trang mới, và
//! `w:lastRenderedPageBreak` mà Word/LibreOffice ghi lại ở lần lưu gần nhất. Hai dấu liền nhau
//! không có nội dung ở giữa (ví dụ ngắt trang và dấu "đã hiển thị" ngay sau nó) là cùng một ranh giới.

use crate::error::{OfficeError, Result};
use crate::xml::{Element, Node};

use super::common::{has_visible_content, on_off, ppr_mut};
use super::schema;

/// Nơi một trang mới bắt đầu, tính theo chỉ số nút trong `w:body`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Break {
    /// Trang bắt đầu ở đầu khối `block`.
    Block { block: usize },
    /// Trang bắt đầu giữa đoạn `block`, tại phần tử có đường dẫn `path` (chỉ số con tính từ `w:p`).
    /// `is_br`: phần tử đó là ngắt trang, trang mới bắt đầu sau nó.
    InParagraph {
        block: usize,
        path: Vec<usize>,
        is_br: bool,
    },
    /// Trang bắt đầu bên trong bảng hoặc khối không tách được.
    Inside { block: usize },
}

/// Bản đồ trang của thân tài liệu.
#[derive(Debug, Clone, Default)]
pub struct PageMap {
    /// Ranh giới thứ k là đầu trang k+2.
    pub breaks: Vec<Break>,
    /// File có dấu `w:lastRenderedPageBreak` (Word/LibreOffice đã dàn trang khi lưu).
    pub rendered: bool,
}

impl PageMap {
    /// Số trang biết được (tối thiểu, khi file thiếu dấu dàn trang).
    pub fn page_count(&self) -> usize {
        self.breaks.len() + 1
    }

    /// Trang (đánh từ 1) chứa đầu khối `block`.
    pub fn page_of_block(&self, block: usize) -> usize {
        1 + self
            .breaks
            .iter()
            .filter(|b| match b {
                Break::Block { block: s } => *s <= block,
                Break::InParagraph { block: s, .. } | Break::Inside { block: s } => *s < block,
            })
            .count()
    }

    /// Ranh giới bắt đầu trang `page` (≥ 2).
    pub fn start_of(&self, page: usize) -> Option<&Break> {
        page.checked_sub(2).and_then(|i| self.breaks.get(i))
    }
}

#[derive(Debug)]
enum Tok {
    Content,
    Boundary(Break, bool),
}

/// Phần tử đứng ở một nút của `w:body`.
pub fn block_at(body: &Element, index: usize) -> Option<&Element> {
    match body.children.get(index) {
        Some(Node::Element(e)) => Some(e),
        _ => None,
    }
}

fn block_at_mut(body: &mut Element, index: usize) -> Option<&mut Element> {
    match body.children.get_mut(index) {
        Some(Node::Element(e)) => Some(e),
        _ => None,
    }
}

/// Chỉ số các nút phần tử của body (bỏ `w:sectPr` cuối).
pub fn block_indices(body: &Element) -> Vec<usize> {
    body.children
        .iter()
        .enumerate()
        .filter_map(|(i, n)| match n {
            Node::Element(e) if e.local() != "sectPr" => Some(i),
            _ => None,
        })
        .collect()
}

/// Section Break của đoạn có làm sang trang mới không (mặc định `nextPage`).
pub fn section_breaks_page(sect: &Element) -> bool {
    !matches!(
        sect.child("type").and_then(|t| t.attr_local("val")),
        Some("continuous" | "nextColumn")
    )
}

/// `w:sectPr` nằm trong `w:pPr` của đoạn.
pub fn paragraph_sect(p: &Element) -> Option<&Element> {
    p.child("pPr").and_then(|ppr| ppr.child("sectPr"))
}

fn scan_paragraph(p: &Element, block: usize, path: &mut Vec<usize>, out: &mut Vec<Tok>) {
    for (index, node) in p.children.iter().enumerate() {
        let Node::Element(e) = node else { continue };
        path.push(index);
        match e.local() {
            "pPr" | "rPr" | "p" => {}
            "t" => {
                if !e.text().is_empty() {
                    out.push(Tok::Content);
                }
            }
            "drawing" | "pict" | "object" | "tab" | "sym" | "fldSimple" => out.push(Tok::Content),
            "br" => {
                if e.attr_local("type") == Some("page") {
                    out.push(Tok::Boundary(
                        Break::InParagraph {
                            block,
                            path: path.clone(),
                            is_br: true,
                        },
                        true,
                    ));
                }
            }
            "lastRenderedPageBreak" => out.push(Tok::Boundary(
                Break::InParagraph {
                    block,
                    path: path.clone(),
                    is_br: false,
                },
                false,
            )),
            _ => scan_paragraph(e, block, path, out),
        }
        path.pop();
    }
}

fn scan_inside(e: &Element, block: usize, out: &mut Vec<Tok>) {
    for child in e.elements() {
        match child.local() {
            "br" if child.attr_local("type") == Some("page") => {
                out.push(Tok::Boundary(Break::Inside { block }, true));
                out.push(Tok::Content);
            }
            "lastRenderedPageBreak" => {
                out.push(Tok::Boundary(Break::Inside { block }, false));
                out.push(Tok::Content);
            }
            "pageBreakBefore" if on_off(Some(child)) => {
                out.push(Tok::Boundary(Break::Inside { block }, true));
                out.push(Tok::Content);
            }
            _ => scan_inside(child, block, out),
        }
    }
}

/// Dựng bản đồ trang từ thân tài liệu.
pub fn page_map(body: &Element) -> PageMap {
    let blocks = block_indices(body);
    let mut tokens = Vec::new();
    for (pos, &index) in blocks.iter().enumerate() {
        let e = block_at(body, index).expect("chỉ số khối hợp lệ");
        if e.local() == "p" {
            if on_off(e.child("pPr").and_then(|ppr| ppr.child("pageBreakBefore"))) {
                tokens.push(Tok::Boundary(Break::Block { block: index }, true));
            }
            scan_paragraph(e, index, &mut Vec::new(), &mut tokens);
            if let Some(sect) = paragraph_sect(e) {
                if section_breaks_page(sect) {
                    if let Some(&next) = blocks.get(pos + 1) {
                        tokens.push(Tok::Boundary(Break::Block { block: next }, true));
                    }
                }
            }
        } else {
            tokens.push(Tok::Content);
            scan_inside(e, index, &mut tokens);
            tokens.push(Tok::Content);
        }
    }
    let rendered = tokens.iter().any(|t| matches!(t, Tok::Boundary(_, false)));
    let mut breaks: Vec<(Break, bool)> = Vec::new();
    let mut content_since = false;
    for tok in tokens {
        match tok {
            Tok::Content => content_since = true,
            Tok::Boundary(b, explicit) => {
                if content_since {
                    breaks.push((b, explicit));
                    content_since = false;
                } else if let Some(last) = breaks.last_mut() {
                    // WHY ưu tiên dấu tường minh: tách section ở ngắt trang thì bỏ được chính ngắt đó.
                    if explicit && !last.1 {
                        *last = (b, explicit);
                    }
                }
                // Ranh giới trước mọi nội dung là đầu trang 1: bỏ qua.
            }
        }
    }
    PageMap {
        breaks: breaks.into_iter().map(|(b, _)| b).collect(),
        rendered,
    }
}

/// Phân tích chuỗi trang người dùng nhập (`3`, `3,5,8`, `7-10`, `3,5,7-10`) thành danh sách
/// tăng dần, không trùng. Giống `_PARSEPAGENUMBERS` của bản gốc: mục sai thì bỏ qua.
pub fn parse_page_list(input: &str) -> Result<Vec<u32>> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    let mut pages = Vec::new();
    for part in cleaned.split([',', ';']).filter(|p| !p.is_empty()) {
        if let Some((a, b)) = part.split_once('-') {
            if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) {
                if a > 0 && b >= a && b - a < 10_000 {
                    pages.extend(a..=b);
                }
            }
        } else if let Ok(n) = part.parse::<u32>() {
            if n > 0 {
                pages.push(n);
            }
        }
    }
    pages.sort_unstable();
    pages.dedup();
    if pages.is_empty() {
        return Err(OfficeError::Invalid(format!(
            "Danh sách trang \"{input}\" không hợp lệ. Nhập ví dụ: 3 hoặc 3,5,7-10."
        )));
    }
    Ok(pages)
}

fn is_props(e: &Element) -> bool {
    matches!(e.local(), "pPr" | "rPr")
}

/// Có phần tử nào ngoài thuộc tính (`w:pPr`, `w:rPr`).
fn has_payload(e: &Element) -> bool {
    e.children.iter().any(|n| match n {
        Node::Element(c) => !is_props(c),
        Node::Text(t) => !t.trim().is_empty(),
        Node::Raw(_) => false,
    })
}

/// Tách `e` tại đường dẫn `path`: bên trái giữ mọi thứ trước phần tử ở `path`, bên phải giữ phần
/// tử đó (trừ khi `drop`) và mọi thứ sau. Thuộc tính `pPr`/`rPr` được chép sang bên phải.
pub fn split_at(e: &Element, path: &[usize], drop: bool) -> (Element, Element) {
    let mut left = Element {
        name: e.name.clone(),
        attrs: e.attrs.clone(),
        children: Vec::new(),
    };
    let mut right = left.clone();
    let k = path[0];
    for (index, node) in e.children.iter().enumerate() {
        if index < k {
            left.children.push(node.clone());
            if let Node::Element(c) = node {
                if is_props(c) {
                    right.children.push(node.clone());
                }
            }
        } else if index == k {
            match node {
                Node::Element(c) if path.len() > 1 => {
                    let (l, r) = split_at(c, &path[1..], drop);
                    if has_payload(&l) {
                        left.children.push(Node::Element(l));
                    }
                    if has_payload(&r) {
                        right.children.push(Node::Element(r));
                    }
                }
                _ if drop => {}
                _ => right.children.push(node.clone()),
            }
        } else {
            right.children.push(node.clone());
        }
    }
    (left, right)
}

/// Tách đoạn `p` tại `path`: trả (đoạn trước, đoạn sau). Section Break của đoạn gốc (nếu có)
/// thuộc về đoạn sau vì nó đánh dấu cuối đoạn gốc.
pub fn split_paragraph(p: &Element, path: &[usize], drop: bool) -> (Element, Element) {
    let (mut left, right) = split_at(p, path, drop);
    if let Some(ppr) = left.child_mut("pPr") {
        ppr.remove_children(&["sectPr"]);
    }
    (left, right)
}

/// `w:sectPr` chi phối nội dung đứng trước khối `block`: Section Break đầu tiên kể từ khối
/// `from` trở đi, hoặc `w:sectPr` cuối thân.
fn governing_sect_index(body: &Element, from: usize) -> Option<usize> {
    for (index, node) in body.children.iter().enumerate().skip(from) {
        if let Node::Element(e) = node {
            if e.local() == "sectPr" || (e.local() == "p" && paragraph_sect(e).is_some()) {
                return Some(index);
            }
        }
    }
    None
}

fn sect_at_mut(body: &mut Element, index: usize) -> Option<&mut Element> {
    let e = block_at_mut(body, index)?;
    if e.local() == "sectPr" {
        Some(e)
    } else {
        e.child_mut("pPr").and_then(|ppr| ppr.child_mut("sectPr"))
    }
}

/// Lấy bản sao `w:sectPr` cho nửa trước của section bị tách, và sửa bản gốc (nửa sau) để
/// nó bắt đầu ở trang mới, không đánh lại số trang, không có trang đầu khác biệt.
fn split_section_props(body: &mut Element, from: usize) -> Element {
    let Some(index) = governing_sect_index(body, from) else {
        return Element::new("w:sectPr");
    };
    let original = sect_at_mut(body, index).expect("vừa tìm thấy");
    let copy = original.clone();
    original.remove_children(&["titlePg", "type"]);
    if let Some(pg) = original.child_mut("pgNumType") {
        pg.remove_attr("w:start");
    }
    copy
}

/// Bỏ ngắt trang ở cuối đoạn (nếu sau nó không còn nội dung) để Section Break thay vào chỗ đó
/// không đẩy ra một trang trắng.
fn drop_trailing_page_break(p: &mut Element) {
    fn last_br_path(e: &Element, path: &mut Vec<usize>, found: &mut Option<Vec<usize>>) {
        for (i, node) in e.children.iter().enumerate() {
            if let Node::Element(c) = node {
                path.push(i);
                match c.local() {
                    "br" if c.attr_local("type") == Some("page") => *found = Some(path.clone()),
                    "t" if !c.text().is_empty() => *found = None,
                    "drawing" | "pict" | "object" | "tab" | "sym" => *found = None,
                    "pPr" | "rPr" => {}
                    _ => last_br_path(c, path, found),
                }
                path.pop();
            }
        }
    }
    let mut found = None;
    last_br_path(p, &mut Vec::new(), &mut found);
    if let Some(path) = found {
        let (left, _) = split_at(p, &path, true);
        *p = left;
    }
}

/// Đặt Section Break `sect` vào cuối nội dung trước khối `block`. Trả chỉ số khối mở đầu trang
/// mới sau khi chèn, và `false` nếu đã có Section Break ở đó (không chèn thêm).
fn place_before_block(body: &mut Element, block: usize, sect: Element) -> (usize, bool) {
    let prev = (0..block)
        .rev()
        .find(|&i| matches!(body.children.get(i), Some(Node::Element(_))));
    let Some(prev) = prev else {
        return (block, false);
    };
    let prev_el = block_at_mut(body, prev).expect("phần tử");
    if prev_el.local() == "p" {
        if paragraph_sect(prev_el).is_some() {
            return (block, false);
        }
        drop_trailing_page_break(prev_el);
        let ppr = ppr_mut(prev_el);
        ppr.insert_ordered(sect, schema::PPR);
        (block, true)
    } else {
        // WHY đoạn rỗng: sau bảng không có đoạn nào để mang Section Break.
        let mut p = Element::new("w:p");
        ppr_mut(&mut p).children.push(Node::Element(sect));
        body.children.insert(block, Node::Element(p));
        (block + 1, true)
    }
}

/// Chèn Section Break (sang trang mới) tại ranh giới `b`. Trả chỉ số khối đầu trang mới.
pub fn insert_section_break(body: &mut Element, b: &Break, page: usize) -> Result<usize> {
    match b {
        Break::Inside { .. } => Err(OfficeError::Invalid(format!(
            "Trang {page} bắt đầu giữa một bảng hoặc khối không tách được, nên không tạo được section riêng cho nó."
        ))),
        Break::Block { block } => {
            let has_existing = (0..*block)
                .rev()
                .find_map(|i| block_at(body, i))
                .is_some_and(|e| e.local() == "p" && paragraph_sect(e).is_some());
            if has_existing {
                return Ok(*block);
            }
            let from = block.saturating_sub(1);
            let sect = split_section_props(body, from);
            Ok(place_before_block(body, *block, sect).0)
        }
        Break::InParagraph { block, path, is_br } => {
            let p = block_at(body, *block).expect("đoạn").clone();
            let (left, right) = split_paragraph(&p, path, *is_br);
            let left_has = has_visible_content(&left);
            let right_has = has_visible_content(&right) || paragraph_sect(&right).is_some();
            if !left_has {
                // Trang mới bắt đầu ngay đầu đoạn.
                body.children[*block] = Node::Element(right);
                let sect = split_section_props(body, block.saturating_sub(1));
                return Ok(place_before_block(body, *block, sect).0);
            }
            let sect = split_section_props(body, *block);
            let mut left = left;
            ppr_mut(&mut left).insert_ordered(sect, schema::PPR);
            if !right_has && !has_payload(&right) {
                body.children[*block] = Node::Element(left);
                return Ok(block + 1);
            }
            body.children[*block] = Node::Element(left);
            body.children.insert(block + 1, Node::Element(right));
            Ok(block + 1)
        }
    }
}

/// Tách đoạn (nếu cần) để có một chỉ số khối bắt đầu đúng tại ranh giới `b`; không thêm
/// Section Break. Dùng để chèn nội dung (mục lục) vào đầu một trang.
pub fn split_for_insert(body: &mut Element, b: &Break, page: usize) -> Result<usize> {
    match b {
        Break::Inside { .. } => Err(OfficeError::Invalid(format!(
            "Trang {page} bắt đầu giữa một bảng, không chèn được nội dung vào đầu trang đó."
        ))),
        Break::Block { block } => Ok(*block),
        Break::InParagraph { block, path, is_br } => {
            let p = block_at(body, *block).expect("đoạn").clone();
            let (mut left, right) = split_paragraph(&p, path, *is_br);
            if *is_br {
                // WHY: giữ ngắt trang ở cuối đoạn trước để nội dung chèn vào nằm đầu trang mới.
                let br_run = Element::new("w:r")
                    .with_child(Element::new("w:br").with_attr("w:type", "page"));
                left.children.push(Node::Element(br_run));
            }
            if !has_visible_content(&left) && !*is_br {
                return Ok(*block);
            }
            body.children[*block] = Node::Element(left);
            body.children.insert(block + 1, Node::Element(right));
            Ok(block + 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::Document;

    fn body_of(xml: &str) -> Element {
        let src = format!(
            r#"<w:document xmlns:w="urn:w"><w:body>{xml}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#
        );
        Document::parse(src.as_bytes(), "d")
            .unwrap()
            .root
            .child("body")
            .unwrap()
            .clone()
    }

    #[test]
    fn parses_page_lists_like_the_original() {
        assert_eq!(parse_page_list("3, 5,7-9,5").unwrap(), vec![3, 5, 7, 8, 9]);
        assert_eq!(parse_page_list("x,2").unwrap(), vec![2]);
        assert!(parse_page_list("abc").is_err());
    }

    #[test]
    fn explicit_and_rendered_breaks_merge() {
        let body = body_of(
            r#"<w:p><w:r><w:t>A</w:t><w:br w:type="page"/></w:r></w:p><w:p><w:r><w:lastRenderedPageBreak/><w:t>B</w:t></w:r></w:p><w:p><w:r><w:t>C</w:t><w:lastRenderedPageBreak/><w:t>D</w:t></w:r></w:p>"#,
        );
        let map = page_map(&body);
        assert!(map.rendered);
        assert_eq!(map.page_count(), 3);
        assert!(matches!(
            map.breaks[0],
            Break::InParagraph {
                block: 0,
                is_br: true,
                ..
            }
        ));
        assert!(matches!(
            map.breaks[1],
            Break::InParagraph {
                block: 2,
                is_br: false,
                ..
            }
        ));
        assert_eq!(map.page_of_block(1), 2);
    }

    #[test]
    fn inserts_section_break_mid_paragraph() {
        let mut body = body_of(
            r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>C</w:t><w:lastRenderedPageBreak/><w:t>D</w:t></w:r></w:p>"#,
        );
        let map = page_map(&body);
        let start = insert_section_break(&mut body, &map.breaks[0], 2).unwrap();
        assert_eq!(start, 1);
        let first = block_at(&body, 0).unwrap();
        assert!(paragraph_sect(first).is_some());
        assert_eq!(first.text(), "C");
        let second = block_at(&body, 1).unwrap();
        assert_eq!(second.text(), "D");
        assert!(second.descendants("b").len() == 1);
        assert!(second.child("pPr").unwrap().child("jc").is_some());
    }

    #[test]
    fn page_break_is_replaced_by_section_break() {
        let mut body = body_of(
            r#"<w:p><w:r><w:t>A</w:t><w:br w:type="page"/></w:r></w:p><w:p><w:r><w:t>B</w:t></w:r></w:p>"#,
        );
        let map = page_map(&body);
        assert!(!map.rendered);
        let start = insert_section_break(&mut body, &map.breaks[0], 2).unwrap();
        assert_eq!(start, 1);
        let first = block_at(&body, 0).unwrap();
        assert!(first.descendants("br").is_empty());
        assert!(paragraph_sect(first).is_some());
    }

    #[test]
    fn section_after_table_gets_its_own_paragraph() {
        let mut body = body_of(
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>B</w:t></w:r></w:p>"#,
        );
        let map = page_map(&body);
        assert_eq!(map.breaks, vec![Break::Block { block: 1 }]);
        let start = insert_section_break(&mut body, &map.breaks[0], 2).unwrap();
        assert_eq!(start, 2);
        assert!(paragraph_sect(block_at(&body, 1).unwrap()).is_some());
    }
}
