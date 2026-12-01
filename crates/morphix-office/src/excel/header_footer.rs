//! Số trang ở header/footer của sheet (thay `PageSetup.CenterFooter...` của bản AutoIt).
//!
//! Chuỗi header/footer của Excel chia ba phần bằng mã `&L`, `&C`, `&R`; `&P` là số trang,
//! `&N` là tổng số trang, `&"Font,Kiểu"` và `&12` là font và cỡ chữ, `&&` là ký tự `&`.

use crate::error::Result;
use crate::package::Package;
use crate::task::{ExcelPageFormat, ExcelPageNumberOptions, Outcome, PagePosition};
use crate::xml::Element;

use super::schema::{HEADER_FOOTER, WORKSHEET};
use super::sheets::{cm_to_inch, drop_if_empty, num, page_margins, target_sheets};

/// Ba phần trái/giữa/phải của một chuỗi header/footer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sections {
    pub left: String,
    pub center: String,
    pub right: String,
}

impl Sections {
    /// Tách chuỗi theo `&L`/`&C`/`&R`. Chữ đứng trước mọi mã phần thuộc phần giữa (như Excel).
    pub fn parse(s: &str) -> Sections {
        let mut out = Sections::default();
        let mut current = 1usize;
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '&' {
                out.slot(current).push(c);
                continue;
            }
            match chars.peek().copied() {
                Some('L') | Some('l') => {
                    chars.next();
                    current = 0;
                }
                Some('C') | Some('c') => {
                    chars.next();
                    current = 1;
                }
                Some('R') | Some('r') => {
                    chars.next();
                    current = 2;
                }
                Some('"') => {
                    // Mã font `&"Tên,Kiểu"`: chép nguyên tới dấu nháy đóng.
                    let slot = out.slot(current);
                    slot.push('&');
                    slot.push(chars.next().unwrap_or('"'));
                    for f in chars.by_ref() {
                        slot.push(f);
                        if f == '"' {
                            break;
                        }
                    }
                }
                Some(next) => {
                    chars.next();
                    let slot = out.slot(current);
                    slot.push('&');
                    slot.push(next);
                }
                None => out.slot(current).push('&'),
            }
        }
        out
    }

    fn slot(&mut self, index: usize) -> &mut String {
        match index {
            0 => &mut self.left,
            2 => &mut self.right,
            _ => &mut self.center,
        }
    }

    /// Ghép lại; phần rỗng không ghi mã.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for (code, text) in [("&L", &self.left), ("&C", &self.center), ("&R", &self.right)] {
            if !text.is_empty() {
                out.push_str(code);
                out.push_str(text);
            }
        }
        out
    }

    fn map(&mut self, f: impl Fn(&str) -> String) {
        self.left = f(&self.left);
        self.center = f(&self.center);
        self.right = f(&self.right);
    }
}

/// Mã số trang theo định dạng, kèm font và cỡ chữ: `&"Times New Roman,Regular"&11Trang &P / &N`.
pub fn page_code(format: ExcelPageFormat, font: &str, size: f64) -> String {
    let body = match format {
        ExcelPageFormat::TrangNOfTotal => "Trang &P / &N",
        ExcelPageFormat::TrangN => "Trang &P",
        ExcelPageFormat::NOfTotal => "&P / &N",
        ExcelPageFormat::Arabic => "&P",
    };
    let size = if size > 0.0 { size.round() as u32 } else { 11 };
    let font = font.trim();
    let font = if font.is_empty() { "Times New Roman" } else { font };
    // WHY dấu cách: cỡ chữ đứng ngay trước chữ số sẽ dính vào số trang (`&11` + `1` = `&111`);
    // mọi định dạng ở đây đều bắt đầu bằng chữ hoặc `&P` nên không cần.
    format!("&\"{font},Regular\"&{size}{body}")
}

/// Bỏ số trang khỏi một phần; phần chỉ còn mã định dạng thì thành rỗng.
pub fn strip_page_numbers(section: &str) -> String {
    if !section.contains("&P") && !section.contains("&N") {
        return section.to_string();
    }
    let mut s = section.to_string();
    for pattern in [
        "Trang &P / &N",
        "Trang &P/&N",
        "Trang &P",
        "Page &P of &N",
        "Page &P",
        "&P / &N",
        "&P/&N",
        "&P of &N",
        "&P",
        "&N",
    ] {
        s = s.replace(pattern, "");
    }
    if only_formatting(&s) {
        String::new()
    } else {
        s.trim().to_string()
    }
}

/// Chuỗi chỉ gồm mã font/cỡ/kiểu chữ và khoảng trắng.
fn only_formatting(s: &str) -> bool {
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c != '&' {
            return false;
        }
        match chars.next() {
            Some('"') => {
                for f in chars.by_ref() {
                    if f == '"' {
                        break;
                    }
                }
            }
            Some(d) if d.is_ascii_digit() => {
                while chars.peek().is_some_and(|x| x.is_ascii_digit()) {
                    chars.next();
                }
            }
            // Màu chữ `&KRRGGBB`.
            Some('K') => {
                for _ in 0..6 {
                    if chars.peek().is_some_and(|x| x.is_ascii_alphanumeric()) {
                        chars.next();
                    }
                }
            }
            Some('B' | 'I' | 'U' | 'E' | 'S' | 'X' | 'Y') => {}
            _ => return false,
        }
    }
    true
}

fn strip_string(s: &str) -> String {
    let mut sections = Sections::parse(s);
    sections.map(strip_page_numbers);
    sections.render()
}

/// Thêm hoặc xoá số trang trên các sheet đích.
pub fn page_numbers(pkg: &mut Package, o: &ExcelPageNumberOptions) -> Result<Outcome> {
    let sheets = target_sheets(pkg, o.all_sheets)?;
    if sheets.is_empty() {
        return Ok(Outcome::unchanged("File không có sheet dữ liệu nào."));
    }
    let code = page_code(o.format, &o.font, o.font_size);
    let mut changed = 0usize;
    for sheet in &sheets {
        let did = pkg.edit_xml(&sheet.part, |doc| {
            if o.remove {
                Ok(remove_from_sheet(&mut doc.root))
            } else {
                add_to_sheet(&mut doc.root, o, &code);
                Ok(true)
            }
        })?;
        if did {
            changed += 1;
        }
    }
    if o.remove && changed == 0 {
        return Ok(Outcome::unchanged("Không có số trang nào để xoá."));
    }
    let verb = if o.remove { "Đã xoá số trang" } else { "Đã thêm số trang" };
    Ok(Outcome::modified(format!("{verb} cho {changed} sheet.")))
}

fn add_to_sheet(root: &mut Element, o: &ExcelPageNumberOptions, code: &str) {
    let header = o.position.is_header();
    {
        let margins = page_margins(root);
        margins.set_attr(if header { "header" } else { "footer" }, num(cm_to_inch(o.distance_cm)));
    }
    let hf = root.child_or_insert_ordered("headerFooter", WORKSHEET);
    // WHY bỏ trang chẵn: bản gốc tắt "OddAndEvenPagesHeaderFooter", nên chuỗi trang chẵn không còn dùng.
    hf.remove_children(&["evenHeader", "evenFooter"]);
    hf.remove_attr("differentOddEven");
    for name in ["oddHeader", "oddFooter", "firstHeader", "firstFooter"] {
        if let Some(e) = hf.child_mut(name) {
            let cleaned = strip_string(&e.text());
            e.set_text(cleaned);
        }
    }
    let target = if header { "oddHeader" } else { "oddFooter" };
    let existing = hf.child(target).map(Element::text).unwrap_or_default();
    let mut sections = Sections::parse(&existing);
    match o.position {
        PagePosition::TopLeft | PagePosition::BottomLeft => sections.left = code.to_string(),
        PagePosition::TopCenter | PagePosition::BottomCenter => sections.center = code.to_string(),
        PagePosition::TopRight | PagePosition::BottomRight => sections.right = code.to_string(),
    }
    hf.child_or_insert_ordered(target, HEADER_FOOTER)
        .set_text(sections.render());
    if o.different_first {
        hf.set_attr("differentFirst", "1");
        // Trang đầu giữ phần chữ khác của header/footer nhưng không có số trang.
        for (odd, first) in [("oddHeader", "firstHeader"), ("oddFooter", "firstFooter")] {
            let text = hf.child(odd).map(|e| strip_string(&e.text())).unwrap_or_default();
            if text.is_empty() {
                hf.remove_children(&[first]);
            } else {
                hf.child_or_insert_ordered(first, HEADER_FOOTER).set_text(text);
            }
        }
    } else {
        hf.remove_attr("differentFirst");
        hf.remove_children(&["firstHeader", "firstFooter"]);
    }
    prune_empty_strings(hf);
}

fn remove_from_sheet(root: &mut Element) -> bool {
    let Some(hf) = root.child_mut("headerFooter") else {
        return false;
    };
    let mut changed = false;
    for name in HEADER_FOOTER {
        if let Some(e) = hf.child_mut(name) {
            let before = e.text();
            let after = strip_string(&before);
            if after != before {
                e.set_text(after);
                changed = true;
            }
        }
    }
    prune_empty_strings(hf);
    if hf.child("firstHeader").is_none() && hf.child("firstFooter").is_none() {
        hf.remove_attr("differentFirst");
    }
    if hf.child("evenHeader").is_none() && hf.child("evenFooter").is_none() {
        hf.remove_attr("differentOddEven");
    }
    drop_if_empty(root, "headerFooter");
    changed
}

/// Chuỗi header/footer rỗng thì bỏ hẳn phần tử (Excel không cần phần tử rỗng).
fn prune_empty_strings(hf: &mut Element) {
    hf.children.retain(|n| match n {
        crate::xml::Node::Element(e) if HEADER_FOOTER.contains(&e.local()) => !e.text().is_empty(),
        _ => true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_renders_sections() {
        let s = Sections::parse("&LCông ty&C&\"Arial,Bold\"&12Trang &P&RIn &D");
        assert_eq!(s.left, "Công ty");
        assert_eq!(s.center, "&\"Arial,Bold\"&12Trang &P");
        assert_eq!(s.right, "In &D");
        assert_eq!(Sections::parse(&s.render()), s);
        assert_eq!(Sections::parse("Chữ trơn").center, "Chữ trơn");
        assert_eq!(Sections::parse("A&&B").center, "A&&B");
    }

    #[test]
    fn page_code_matches_original_tool() {
        assert_eq!(
            page_code(ExcelPageFormat::TrangNOfTotal, "Times New Roman", 11.0),
            "&\"Times New Roman,Regular\"&11Trang &P / &N"
        );
        assert_eq!(page_code(ExcelPageFormat::Arabic, "", 0.0), "&\"Times New Roman,Regular\"&11&P");
    }

    #[test]
    fn strips_page_numbers_but_keeps_other_text() {
        assert_eq!(strip_page_numbers("&\"Times New Roman,Regular\"&11Trang &P / &N"), "");
        assert_eq!(strip_page_numbers("Bảng lương &P"), "Bảng lương");
        assert_eq!(strip_page_numbers("Công ty ABC"), "Công ty ABC");
        assert_eq!(strip_string("&LCông ty&CTrang &P / &N"), "&LCông ty");
    }

    #[test]
    fn adds_footer_and_first_page_without_number() {
        let mut root = Element::new("worksheet")
            .with_child(Element::new("sheetData"))
            .with_child(
                Element::new("headerFooter")
                    .with_child(Element::new("oddFooter").with_text("&LCông ty&C&P"))
                    .with_child(Element::new("evenFooter").with_text("&C&P")),
            );
        let o = ExcelPageNumberOptions {
            position: PagePosition::BottomRight,
            different_first: true,
            ..Default::default()
        };
        add_to_sheet(&mut root, &o, &page_code(o.format, &o.font, o.font_size));
        let names: Vec<_> = root.elements().map(|e| e.name.clone()).collect();
        assert_eq!(names, ["sheetData", "pageMargins", "headerFooter"]);
        assert_eq!(root.child("pageMargins").unwrap().attr("footer"), Some("0.255906"));
        let hf = root.child("headerFooter").unwrap();
        assert_eq!(hf.attr("differentFirst"), Some("1"));
        assert_eq!(
            hf.child("oddFooter").unwrap().text(),
            "&LCông ty&R&\"Times New Roman,Regular\"&11Trang &P / &N"
        );
        assert_eq!(hf.child("firstFooter").unwrap().text(), "&LCông ty");
        assert!(hf.child("evenFooter").is_none());
        assert!(remove_from_sheet(&mut root));
        let hf = root.child("headerFooter").unwrap();
        assert_eq!(hf.child("oddFooter").unwrap().text(), "&LCông ty");
    }
}
