//! Tiện ích WordprocessingML dùng chung cho trộn thư, kiểm thể thức và mẫu văn bản:
//! đọc chữ của đoạn, phân giải style để biết định dạng thật của chữ, dựng đoạn/run mới.

use std::collections::HashMap;

use crate::error::Result;
use crate::package::Package;
use crate::xml::{Element, Node};

pub const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub const REL_HEADER: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
pub const REL_FOOTER: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer";
pub const REL_STYLES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
pub const REL_SETTINGS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
pub const REL_THEME: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
pub const CT_DOCUMENT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
pub const CT_TEMPLATE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";
pub const CT_DOCUMENT_MACRO: &str = "application/vnd.ms-word.document.macroEnabled.main+xml";
pub const CT_TEMPLATE_MACRO: &str = "application/vnd.ms-word.template.macroEnabledTemplate.main+xml";
pub const CT_HEADER: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
pub const CT_FOOTER: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";

/// Thứ tự con của `w:rPr` theo ECMA-376 (rút gọn những phần tử hay gặp).
pub const RPR_ORDER: &[&str] = &[
    "rStyle", "rFonts", "b", "bCs", "i", "iCs", "caps", "smallCaps", "strike", "dstrike", "outline",
    "shadow", "emboss", "imprint", "noProof", "snapToGrid", "vanish", "webHidden", "color", "spacing",
    "w", "kern", "position", "sz", "szCs", "highlight", "u", "effect", "bdr", "shd", "fitText",
    "vertAlign", "rtl", "cs", "em", "lang", "eastAsianLayout", "specVanish", "oMath",
];

/// Thứ tự con của `w:pPr` theo ECMA-376.
pub const PPR_ORDER: &[&str] = &[
    "pStyle", "keepNext", "keepLines", "pageBreakBefore", "framePr", "widowControl", "numPr",
    "suppressLineNumbers", "pBdr", "shd", "tabs", "suppressAutoHyphens", "kinsoku", "wordWrap",
    "overflowPunct", "topLinePunct", "autoSpaceDE", "autoSpaceDN", "bidi", "adjustRightInd",
    "snapToGrid", "spacing", "ind", "contextualSpacing", "mirrorIndents", "suppressOverlap", "jc",
    "textDirection", "textAlignment", "textboxTightWrap", "outlineLvl", "divId", "cnfStyle", "rPr",
    "sectPr", "pPrChange",
];

/// Phần tử chứa nội dung không thuộc dòng chữ của đoạn (hình, hộp chữ): bỏ qua khi đọc chữ.
const OPAQUE: &[&str] = &["drawing", "pict", "AlternateContent", "object", "fldData", "instrText", "delText"];

/// Mọi run (`w:r`) thuộc dòng chữ của đoạn, theo thứ tự, kể cả run trong hyperlink/ins/smartTag.
pub fn runs(p: &Element) -> Vec<&Element> {
    fn collect<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
        for child in e.elements() {
            match child.local() {
                "r" => out.push(child),
                "pPr" | "del" | "moveFrom" => {}
                name if OPAQUE.contains(&name) => {}
                _ => collect(child, out),
            }
        }
    }
    let mut out = Vec::new();
    collect(p, &mut out);
    out
}

/// Chữ của một run: `w:t`, tab thành `\t`, ngắt dòng thành `\n`.
pub fn run_text(r: &Element) -> String {
    let mut out = String::new();
    for child in r.elements() {
        match child.local() {
            "t" => out.push_str(&child.text()),
            "tab" => out.push('\t'),
            "br" | "cr" => out.push('\n'),
            "noBreakHyphen" => out.push('-'),
            "softHyphen" => out.push('\u{AD}'),
            _ => {}
        }
    }
    out
}

/// Chữ của cả đoạn (không gồm hộp chữ, trường đã xoá, mã trường).
pub fn para_text(p: &Element) -> String {
    runs(p).iter().map(|r| run_text(r)).collect()
}

/// Mọi đoạn (`w:p`) trong phần tử, theo thứ tự tài liệu, kể cả đoạn trong bảng; bỏ đoạn trong hộp chữ.
pub fn paragraphs(e: &Element) -> Vec<&Element> {
    fn collect<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
        for child in e.elements() {
            match child.local() {
                "p" => out.push(child),
                name if OPAQUE.contains(&name) => {}
                _ => collect(child, out),
            }
        }
    }
    let mut out = Vec::new();
    collect(e, &mut out);
    out
}

/// Như `paragraphs` nhưng cho phép sửa: gọi `f` lần lượt trên từng đoạn.
pub fn for_each_paragraph_mut(e: &mut Element, f: &mut dyn FnMut(&mut Element)) {
    for child in e.elements_mut() {
        match child.local() {
            "p" => f(child),
            name if OPAQUE.contains(&name) => {}
            _ => for_each_paragraph_mut(child, f),
        }
    }
}

/// Gọi `f` trên mọi run thuộc dòng chữ của đoạn.
pub fn for_each_run_mut(p: &mut Element, f: &mut dyn FnMut(&mut Element)) {
    for child in p.elements_mut() {
        match child.local() {
            "r" => f(child),
            "pPr" | "del" | "moveFrom" => {}
            name if OPAQUE.contains(&name) => {}
            _ => for_each_run_mut(child, f),
        }
    }
}

/// Giá trị bật/tắt kiểu `<w:b/>`, `<w:b w:val="0"/>`.
pub fn on_off(e: &Element) -> bool {
    !matches!(e.attr("w:val"), Some("0" | "false" | "off"))
}

/// Phần tử `w:tên w:val="..."`.
pub fn w_val(name: &str, value: impl Into<String>) -> Element {
    Element::new(format!("w:{name}")).with_attr("w:val", value)
}

/// Đặt (thay) con `child` trong `parent` theo đúng thứ tự schema.
pub fn set_ordered(parent: &mut Element, child: Element, order: &[&str]) {
    let local = child.local().to_string();
    parent.remove_children(&[local.as_str()]);
    parent.insert_ordered(child, order);
}

/// `w:pPr` của đoạn, tạo nếu chưa có (luôn là con đầu).
pub fn ppr_mut(p: &mut Element) -> &mut Element {
    if p.child("pPr").is_none() {
        p.children.insert(0, Node::Element(Element::new("w:pPr")));
    }
    p.child_mut("pPr").expect("vừa chèn")
}

/// `w:rPr` của run, tạo nếu chưa có (luôn là con đầu).
pub fn rpr_mut(r: &mut Element) -> &mut Element {
    if r.child("rPr").is_none() {
        r.children.insert(0, Node::Element(Element::new("w:rPr")));
    }
    r.child_mut("rPr").expect("vừa chèn")
}

/// Giữ `xml:space="preserve"` khi chữ có khoảng trắng đầu/cuối.
pub fn text_element(text: &str) -> Element {
    let mut t = Element::new("w:t").with_text(text);
    if text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) {
        t.set_attr("xml:space", "preserve");
    }
    t
}

/// Thay toàn bộ chữ của run (giữ rPr), tab/xuống dòng thành phần tử tương ứng.
pub fn set_run_text(r: &mut Element, text: &str) {
    r.children.retain(|n| {
        !matches!(n, Node::Element(e) if matches!(e.local(), "t" | "tab" | "br" | "cr" | "softHyphen" | "noBreakHyphen"))
    });
    let mut first = true;
    for line in text.split('\n') {
        if !first {
            r.children.push(Node::Element(Element::new("w:br")));
        }
        first = false;
        for (i, piece) in line.split('\t').enumerate() {
            if i > 0 {
                r.children.push(Node::Element(Element::new("w:tab")));
            }
            if !piece.is_empty() {
                r.children.push(Node::Element(text_element(piece)));
            }
        }
    }
}

/// Định dạng chữ khi dựng run mới.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RunStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Cỡ chữ (pt); 0 = theo style.
    pub size: f64,
}

impl RunStyle {
    pub fn size(size: f64) -> Self {
        RunStyle {
            size,
            ..RunStyle::default()
        }
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }
}

/// `w:rPr` cho kiểu chữ (font Times New Roman luôn ghi rõ để không phụ thuộc máy).
pub fn rpr(style: RunStyle) -> Element {
    let mut e = Element::new("w:rPr").with_child(
        Element::new("w:rFonts")
            .with_attr("w:ascii", "Times New Roman")
            .with_attr("w:hAnsi", "Times New Roman")
            .with_attr("w:cs", "Times New Roman"),
    );
    if style.bold {
        e = e.with_child(Element::new("w:b")).with_child(Element::new("w:bCs"));
    }
    if style.italic {
        e = e.with_child(Element::new("w:i")).with_child(Element::new("w:iCs"));
    }
    if style.size > 0.0 {
        let half = (style.size * 2.0).round() as i64;
        e = e
            .with_child(w_val("sz", half.to_string()))
            .with_child(w_val("szCs", half.to_string()));
    }
    if style.underline {
        e = e.with_child(w_val("u", "single"));
    }
    e
}

pub fn run(text: &str, style: RunStyle) -> Element {
    let mut r = Element::new("w:r").with_child(rpr(style));
    set_run_text(&mut r, text);
    r
}

/// Căn lề đoạn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Both,
}

/// Định dạng đoạn khi dựng đoạn mới.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ParaStyle {
    pub align: Align,
    /// Cách đoạn trước/sau (pt).
    pub before: f64,
    pub after: f64,
    /// Giãn dòng bội số (0 = theo style).
    pub line: f64,
    /// Thụt dòng đầu (cm).
    pub first_line_cm: f64,
    pub keep_next: bool,
}

impl ParaStyle {
    pub fn align(align: Align) -> Self {
        ParaStyle {
            align,
            ..ParaStyle::default()
        }
    }

    pub fn spacing(mut self, before: f64, after: f64) -> Self {
        self.before = before;
        self.after = after;
        self
    }

    pub fn first_line(mut self, cm: f64) -> Self {
        self.first_line_cm = cm;
        self
    }

    pub fn line(mut self, line: f64) -> Self {
        self.line = line;
        self
    }
}

pub fn ppr(style: ParaStyle) -> Element {
    let mut e = Element::new("w:pPr");
    if style.keep_next {
        e = e.with_child(Element::new("w:keepNext"));
    }
    let mut spacing = Element::new("w:spacing")
        .with_attr("w:before", ((style.before * 20.0).round() as i64).to_string())
        .with_attr("w:after", ((style.after * 20.0).round() as i64).to_string());
    if style.line > 0.0 {
        spacing.set_attr("w:line", ((style.line * 240.0).round() as i64).to_string());
        spacing.set_attr("w:lineRule", "auto");
    }
    e = e.with_child(spacing);
    if style.first_line_cm > 0.0 {
        e = e.with_child(
            Element::new("w:ind")
                .with_attr("w:firstLine", ((style.first_line_cm * 567.0).round() as i64).to_string()),
        );
    }
    let jc = match style.align {
        Align::Left => None,
        Align::Center => Some("center"),
        Align::Right => Some("right"),
        Align::Both => Some("both"),
    };
    if let Some(jc) = jc {
        e = e.with_child(w_val("jc", jc));
    }
    e
}

/// Đoạn gồm các run cho sẵn.
pub fn para(style: ParaStyle, runs: Vec<Element>) -> Element {
    let mut p = Element::new("w:p").with_child(ppr(style));
    for r in runs {
        p.children.push(Node::Element(r));
    }
    p
}

/// Đoạn một run.
pub fn para_text_run(text: &str, p: ParaStyle, r: RunStyle) -> Element {
    if text.is_empty() {
        return para(p, Vec::new());
    }
    para(p, vec![run(text, r)])
}

// ---------------------------------------------------------------- phân giải style

/// Định dạng chữ có thể vắng (để xếp chồng docDefaults → style → trực tiếp).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RProps {
    pub font: Option<String>,
    pub size: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub caps: Option<bool>,
    pub underline: Option<bool>,
}

impl RProps {
    fn overlay(&mut self, other: &RProps) {
        if other.font.is_some() {
            self.font.clone_from(&other.font);
        }
        if other.size.is_some() {
            self.size = other.size;
        }
        if other.bold.is_some() {
            self.bold = other.bold;
        }
        if other.italic.is_some() {
            self.italic = other.italic;
        }
        if other.caps.is_some() {
            self.caps = other.caps;
        }
        if other.underline.is_some() {
            self.underline = other.underline;
        }
    }
}

/// Định dạng đoạn có thể vắng.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PProps {
    /// (giá trị line, lineRule).
    pub line: Option<(i64, String)>,
    pub before: Option<i64>,
    pub after: Option<i64>,
    pub jc: Option<String>,
    pub border_bottom: Option<bool>,
}

impl PProps {
    fn overlay(&mut self, other: &PProps) {
        if other.line.is_some() {
            self.line.clone_from(&other.line);
        }
        if other.before.is_some() {
            self.before = other.before;
        }
        if other.after.is_some() {
            self.after = other.after;
        }
        if other.jc.is_some() {
            self.jc.clone_from(&other.jc);
        }
        if other.border_bottom.is_some() {
            self.border_bottom = other.border_bottom;
        }
    }
}

#[derive(Debug, Clone, Default)]
struct StyleDef {
    based_on: Option<String>,
    r: RProps,
    p: PProps,
}

/// Bảng style của tài liệu để tính định dạng thật của từng run.
#[derive(Debug, Clone, Default)]
pub struct StyleSheet {
    defaults_r: RProps,
    defaults_p: PProps,
    styles: HashMap<String, StyleDef>,
    default_para: Option<String>,
    minor_font: Option<String>,
    major_font: Option<String>,
}

/// Định dạng thật (đã đủ) của một run.
#[derive(Debug, Clone, PartialEq)]
pub struct Effective {
    pub font: String,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub caps: bool,
    pub underline: bool,
}

impl StyleSheet {
    pub fn load(pkg: &Package, main: &str) -> Result<StyleSheet> {
        let mut sheet = StyleSheet::default();
        let rels = pkg.relationships(main)?;
        if let Some(theme) = rels.iter().find(|r| r.rel_type == REL_THEME) {
            if let Some(doc) = pkg.xml_opt(&theme.target)? {
                let latin = |which: &str| {
                    doc.root
                        .descendants(which)
                        .first()
                        .and_then(|f| f.child("latin"))
                        .and_then(|l| l.attr("typeface"))
                        .map(str::to_string)
                };
                sheet.minor_font = latin("minorFont");
                sheet.major_font = latin("majorFont");
            }
        }
        let Some(styles) = rels.iter().find(|r| r.rel_type == REL_STYLES) else {
            return Ok(sheet);
        };
        let Some(doc) = pkg.xml_opt(&styles.target)? else {
            return Ok(sheet);
        };
        if let Some(defaults) = doc.root.child("docDefaults") {
            if let Some(r) = defaults.child("rPrDefault").and_then(|d| d.child("rPr")) {
                sheet.defaults_r = sheet.read_rpr(r);
            }
            if let Some(p) = defaults.child("pPrDefault").and_then(|d| d.child("pPr")) {
                sheet.defaults_p = read_ppr(p);
            }
        }
        for style in doc.root.children_named("style") {
            let Some(id) = style.attr("w:styleId") else {
                continue;
            };
            if style.attr("w:type") == Some("paragraph") && style.attr("w:default").is_some_and(|v| v == "1" || v == "true") {
                sheet.default_para = Some(id.to_string());
            }
            let def = StyleDef {
                based_on: style.child("basedOn").and_then(|b| b.attr("w:val")).map(str::to_string),
                r: style.child("rPr").map(|r| sheet.read_rpr(r)).unwrap_or_default(),
                p: style.child("pPr").map(read_ppr).unwrap_or_default(),
            };
            sheet.styles.insert(id.to_string(), def);
        }
        Ok(sheet)
    }

    fn read_rpr(&self, rpr: &Element) -> RProps {
        let mut out = RProps::default();
        if let Some(fonts) = rpr.child("rFonts") {
            out.font = fonts
                .attr("w:ascii")
                .or_else(|| fonts.attr("w:hAnsi"))
                .map(str::to_string)
                .or_else(|| match fonts.attr("w:asciiTheme").or_else(|| fonts.attr("w:hAnsiTheme")) {
                    Some(t) if t.starts_with("major") => self.major_font.clone(),
                    Some(_) => self.minor_font.clone(),
                    None => None,
                });
        }
        if let Some(sz) = rpr.child("sz").and_then(|s| s.attr("w:val")).and_then(|v| v.parse::<f64>().ok()) {
            out.size = Some(sz / 2.0);
        }
        out.bold = rpr.child("b").map(on_off);
        out.italic = rpr.child("i").map(on_off);
        out.caps = rpr.child("caps").map(on_off);
        out.underline = rpr.child("u").map(|u| u.attr("w:val") != Some("none"));
        out
    }

    fn chain(&self, id: &str) -> Vec<&StyleDef> {
        let mut out = Vec::new();
        let mut current = Some(id.to_string());
        // WHY giới hạn: basedOn vòng tròn trong file hỏng sẽ lặp mãi.
        for _ in 0..20 {
            let Some(def) = current.as_deref().and_then(|name| self.styles.get(name)) else {
                break;
            };
            out.push(def);
            current.clone_from(&def.based_on);
        }
        out.reverse();
        out
    }

    fn para_style_id<'a>(&'a self, p: &'a Element) -> Option<&'a str> {
        p.child("pPr")
            .and_then(|ppr| ppr.child("pStyle"))
            .and_then(|s| s.attr("w:val"))
            .or(self.default_para.as_deref())
    }

    /// Mã style của đoạn (ví dụ `Heading1`).
    pub fn paragraph_style<'a>(&'a self, p: &'a Element) -> Option<&'a str> {
        self.para_style_id(p)
    }

    /// Định dạng đoạn thật.
    pub fn paragraph(&self, p: &Element) -> PProps {
        let mut out = self.defaults_p.clone();
        if let Some(id) = self.para_style_id(p) {
            for def in self.chain(id) {
                out.overlay(&def.p);
            }
        }
        if let Some(ppr) = p.child("pPr") {
            out.overlay(&read_ppr(ppr));
        }
        out
    }

    /// Định dạng chữ thật của run `r` nằm trong đoạn `p`.
    pub fn run(&self, p: &Element, r: &Element) -> Effective {
        let mut acc = self.defaults_r.clone();
        if let Some(id) = self.para_style_id(p) {
            for def in self.chain(id) {
                acc.overlay(&def.r);
            }
        }
        if let Some(rpr) = r.child("rPr") {
            if let Some(id) = rpr.child("rStyle").and_then(|s| s.attr("w:val")) {
                for def in self.chain(id) {
                    acc.overlay(&def.r);
                }
            }
            acc.overlay(&self.read_rpr(rpr));
        }
        Effective {
            font: acc.font.or_else(|| self.minor_font.clone()).unwrap_or_else(|| "Calibri".into()),
            // WHY 10: không style nào ghi cỡ chữ thì Word dùng 10 pt.
            size: acc.size.unwrap_or(10.0),
            bold: acc.bold.unwrap_or(false),
            italic: acc.italic.unwrap_or(false),
            caps: acc.caps.unwrap_or(false),
            underline: acc.underline.unwrap_or(false),
        }
    }
}

fn read_ppr(ppr: &Element) -> PProps {
    let mut out = PProps::default();
    if let Some(spacing) = ppr.child("spacing") {
        if let Some(line) = spacing.attr("w:line").and_then(|v| v.parse::<i64>().ok()) {
            out.line = Some((line, spacing.attr("w:lineRule").unwrap_or("auto").to_string()));
        }
        out.before = spacing.attr("w:before").and_then(|v| v.parse().ok());
        out.after = spacing.attr("w:after").and_then(|v| v.parse().ok());
    }
    out.jc = ppr.child("jc").and_then(|j| j.attr("w:val")).map(str::to_string);
    out.border_bottom = ppr
        .child("pBdr")
        .map(|b| b.child("bottom").is_some_and(|bottom| bottom.attr("w:val") != Some("none")));
    out
}

/// So khớp không phân biệt dấu, hoa/thường, khoảng trắng và kiểu gạch nối.
pub fn fold(text: &str) -> String {
    let plain = crate::vn::remove_diacritics(text).to_lowercase();
    let mut out = String::with_capacity(plain.len());
    let mut space = false;
    for c in plain.chars() {
        let c = match c {
            '–' | '—' | '‑' | '−' => '-',
            '\u{a0}' | '\t' => ' ',
            _ => c,
        };
        if c == ' ' {
            if !space && !out.is_empty() {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_ignores_marks_case_and_dashes() {
        assert_eq!(fold("Độc lập – Tự do —  Hạnh phúc"), "doc lap - tu do - hanh phuc");
        assert_eq!(fold("CỘNG HOÀ XÃ HỘI"), fold("Cộng hòa xã hội"));
    }

    #[test]
    fn run_text_reads_tabs_and_breaks() {
        let mut r = Element::new("w:r");
        set_run_text(&mut r, "a\tb\nc ");
        assert_eq!(run_text(&r), "a\tb\nc ");
    }
}
