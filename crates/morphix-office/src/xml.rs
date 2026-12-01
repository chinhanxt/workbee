//! DOM XML tối giản, không làm mất dữ liệu, cho các part OOXML.
//!
//! WHY tự viết: các part Office mang khai báo namespace mà phần mềm khác cần dù không dùng tới
//! (`mc:Ignorable`), nên DOM phải giữ nguyên tên có tiền tố, thứ tự thuộc tính và mọi nút lạ
//! (comment, PI, CDATA). Tên phần tử và thuộc tính giữ nguyên dạng `tiền_tố:tên`.

use crate::error::{OfficeError, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    /// Chữ đã giải mã thực thể (`&amp;` → `&`).
    Text(String),
    /// Comment, PI, CDATA, DOCTYPE: ghi lại nguyên văn.
    Raw(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Element {
    /// Tên đầy đủ, ví dụ `w:p`.
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub root: Element,
    /// Nút đứng trước phần tử gốc (comment, PI) ngoài khai báo XML.
    pub prolog: Vec<Node>,
}

/// Phần sau dấu `:` của tên; tên không có tiền tố trả nguyên.
pub fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}

/// Tiền tố của tên (`w` trong `w:p`), rỗng nếu không có.
pub fn prefix(name: &str) -> &str {
    name.split_once(':').map_or("", |(p, _)| p)
}

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Element {
            name: name.into(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Tạo phần tử kèm thuộc tính, dạng builder.
    pub fn with_attr(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.set_attr(key, value);
        self
    }

    pub fn with_child(mut self, child: Element) -> Self {
        self.children.push(Node::Element(child));
        self
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.children.push(Node::Text(text.into()));
        self
    }

    pub fn local(&self) -> &str {
        local(&self.name)
    }

    pub fn prefix(&self) -> &str {
        prefix(&self.name)
    }

    /// Tên mới cùng tiền tố với phần tử này (`w:` → `w:tên`).
    pub fn sibling_name(&self, local_name: &str) -> String {
        let p = self.prefix();
        if p.is_empty() {
            local_name.to_string()
        } else {
            format!("{p}:{local_name}")
        }
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Đọc thuộc tính theo tên cục bộ (bỏ qua tiền tố).
    pub fn attr_local(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| local(k) == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        let value = value.into();
        if let Some(slot) = self.attrs.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            self.attrs.push((key, value));
        }
    }

    pub fn remove_attr(&mut self, key: &str) -> Option<String> {
        let index = self.attrs.iter().position(|(k, _)| k == key)?;
        Some(self.attrs.remove(index).1)
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|node| match node {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    /// Con trực tiếp đầu tiên có tên cục bộ `name`.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.local() == name)
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Element> {
        self.elements_mut().find(|e| e.local() == name)
    }

    /// Con trực tiếp tên `name`; chưa có thì tạo ở cuối (cùng tiền tố với cha).
    pub fn child_or_insert(&mut self, name: &str) -> &mut Element {
        if self.child(name).is_none() {
            let full = self.sibling_name(name);
            self.children.push(Node::Element(Element::new(full)));
        }
        self.child_mut(name).expect("vừa chèn")
    }

    /// Như `child_or_insert` nhưng chèn đúng vị trí theo thứ tự schema `order`
    /// (danh sách tên cục bộ). Phần tử không có trong `order` coi như đứng cuối.
    pub fn child_or_insert_ordered(&mut self, name: &str, order: &[&str]) -> &mut Element {
        if self.child(name).is_none() {
            let full = self.sibling_name(name);
            self.insert_ordered(Element::new(full), order);
        }
        self.child_mut(name).expect("vừa chèn")
    }

    /// Chèn `child` vào trước con đầu tiên có thứ hạng lớn hơn trong `order`.
    pub fn insert_ordered(&mut self, child: Element, order: &[&str]) {
        let rank = |n: &str| order.iter().position(|o| *o == n).unwrap_or(usize::MAX);
        let my_rank = rank(child.local());
        let position = self.children.iter().position(|node| match node {
            Node::Element(e) => rank(e.local()) > my_rank,
            _ => false,
        });
        match position {
            Some(index) => self.children.insert(index, Node::Element(child)),
            None => self.children.push(Node::Element(child)),
        }
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.elements().filter(move |e| e.local() == name)
    }

    /// Xoá mọi con trực tiếp có tên cục bộ thuộc `names`; trả số phần tử đã xoá.
    pub fn remove_children(&mut self, names: &[&str]) -> usize {
        let before = self.children.len();
        self.children
            .retain(|node| !matches!(node, Node::Element(e) if names.contains(&e.local())));
        before - self.children.len()
    }

    /// Duyệt sâu (tiền thứ tự) mọi phần tử con cháu, kể cả chính nó.
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Element)) {
        f(self);
        for e in self.elements() {
            e.walk(f);
        }
    }

    /// Duyệt sâu có quyền sửa; `f` chạy trên cha trước con.
    pub fn walk_mut(&mut self, f: &mut dyn FnMut(&mut Element)) {
        f(self);
        for e in self.elements_mut() {
            e.walk_mut(f);
        }
    }

    /// Mọi con cháu có tên cục bộ `name`.
    pub fn descendants<'a>(&'a self, name: &str) -> Vec<&'a Element> {
        let mut out = Vec::new();
        self.walk(&mut |e| {
            if e.local() == name {
                out.push(e);
            }
        });
        out
    }

    /// Ghép mọi đoạn chữ con cháu.
    pub fn text(&self) -> String {
        let mut out = String::new();
        fn collect(e: &Element, out: &mut String) {
            for node in &e.children {
                match node {
                    Node::Text(t) => out.push_str(t),
                    Node::Element(c) => collect(c, out),
                    Node::Raw(_) => {}
                }
            }
        }
        collect(self, &mut out);
        out
    }

    /// Thay toàn bộ con bằng một đoạn chữ.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.children = vec![Node::Text(text.into())];
    }
}

// ---------------------------------------------------------------- phân tích

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    part: &'a str,
}

impl<'a> Parser<'a> {
    fn err(&self, message: impl Into<String>) -> OfficeError {
        OfficeError::Xml {
            part: self.part.to_string(),
            message: format!("{} (vị trí {})", message.into(), self.pos),
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn starts_with(&self, s: &str) -> bool {
        self.rest().starts_with(s)
    }

    /// Đọc tới hết chuỗi `end` (kể cả nó), trả phần đã đọc kể cả `end`.
    fn take_until(&mut self, end: &str) -> Result<&'a str> {
        let rest = self.rest();
        let index = rest
            .find(end)
            .ok_or_else(|| self.err(format!("thiếu `{end}`")))?;
        let taken = &rest[..index + end.len()];
        self.pos += index + end.len();
        Ok(taken)
    }

    fn skip_ws(&mut self) {
        let rest = self.rest();
        let trimmed = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        self.pos += rest.len() - trimmed.len();
    }

    fn name(&mut self) -> Result<&'a str> {
        let rest = self.rest();
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/' || c == '=')
            .unwrap_or(rest.len());
        if end == 0 {
            return Err(self.err("tên thẻ rỗng"));
        }
        self.pos += end;
        Ok(&rest[..end])
    }

    /// Nút "lạ" bắt đầu bằng `<!` hoặc `<?`.
    fn raw_node(&mut self) -> Result<Option<Node>> {
        if self.starts_with("<!--") {
            return Ok(Some(Node::Raw(self.take_until("-->")?.to_string())));
        }
        if self.starts_with("<![CDATA[") {
            let raw = self.take_until("]]>")?;
            // WHY chữ thường: CDATA chỉ là cách viết khác của chữ; đổi thành Text để các phép
            // tìm/sửa chữ thấy nó. Khi ghi sẽ được thoát ký tự bình thường.
            let inner = &raw["<![CDATA[".len()..raw.len() - 3];
            return Ok(Some(Node::Text(inner.to_string())));
        }
        if self.starts_with("<?") {
            return Ok(Some(Node::Raw(self.take_until("?>")?.to_string())));
        }
        if self.starts_with("<!") {
            return Ok(Some(Node::Raw(self.take_until(">")?.to_string())));
        }
        Ok(None)
    }

    fn element(&mut self) -> Result<Element> {
        // đang đứng ở '<'
        self.pos += 1;
        let name = self.name()?.to_string();
        let mut element = Element::new(name);
        loop {
            self.skip_ws();
            if self.starts_with("/>") {
                self.pos += 2;
                return Ok(element);
            }
            if self.starts_with(">") {
                self.pos += 1;
                break;
            }
            let key = self.name()?.to_string();
            self.skip_ws();
            if !self.starts_with("=") {
                return Err(self.err(format!("thuộc tính `{key}` thiếu `=`")));
            }
            self.pos += 1;
            self.skip_ws();
            let quote = self
                .rest()
                .chars()
                .next()
                .filter(|c| *c == '"' || *c == '\'')
                .ok_or_else(|| self.err("giá trị thuộc tính thiếu dấu nháy"))?;
            self.pos += 1;
            let rest = self.rest();
            let end = rest
                .find(quote)
                .ok_or_else(|| self.err("giá trị thuộc tính không đóng"))?;
            let value = unescape(&rest[..end]);
            self.pos += end + 1;
            element.attrs.push((key, value));
        }
        // nội dung
        loop {
            if self.pos >= self.src.len() {
                return Err(self.err(format!("thẻ `{}` không đóng", element.name)));
            }
            if self.starts_with("</") {
                self.pos += 2;
                let close = self.name()?;
                if close != element.name {
                    return Err(self.err(format!(
                        "thẻ đóng `{close}` không khớp `{}`",
                        element.name
                    )));
                }
                self.skip_ws();
                if !self.starts_with(">") {
                    return Err(self.err("thẻ đóng thiếu `>`"));
                }
                self.pos += 1;
                return Ok(element);
            }
            if let Some(node) = self.raw_node()? {
                element.children.push(node);
                continue;
            }
            if self.starts_with("<") {
                let child = self.element()?;
                element.children.push(Node::Element(child));
                continue;
            }
            let rest = self.rest();
            let end = rest.find('<').unwrap_or(rest.len());
            element.children.push(Node::Text(unescape(&rest[..end])));
            self.pos += end;
        }
    }
}

/// Giải mã thực thể XML chuẩn và tham chiếu ký tự số.
pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        rest = &rest[index..];
        let Some(semi) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let entity = &rest[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => entity[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn escape_into(out: &mut String, s: &str, attr: bool) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\n' if attr => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' if attr => out.push_str("&#9;"),
            _ => out.push(c),
        }
    }
}

impl Document {
    pub fn parse(bytes: &[u8], part: &str) -> Result<Document> {
        let text = std::str::from_utf8(bytes)
            .map(|s| s.trim_start_matches('\u{feff}'))
            .map_err(|_| OfficeError::Xml {
                part: part.to_string(),
                message: "không phải UTF-8".into(),
            })?;
        let mut parser = Parser {
            src: text,
            pos: 0,
            part,
        };
        let mut prolog = Vec::new();
        loop {
            parser.skip_ws();
            if parser.pos >= text.len() {
                return Err(parser.err("không có phần tử gốc"));
            }
            if parser.starts_with("<?xml ") || parser.starts_with("<?xml?") {
                parser.take_until("?>")?;
                continue;
            }
            if let Some(node) = parser.raw_node()? {
                prolog.push(node);
                continue;
            }
            break;
        }
        let root = parser.element()?;
        Ok(Document { root, prolog })
    }

    /// Ghi ra bytes UTF-8 có khai báo XML chuẩn của Office.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = String::with_capacity(4096);
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n");
        for node in &self.prolog {
            write_node(&mut out, node);
        }
        write_element(&mut out, &self.root);
        out.into_bytes()
    }
}

fn write_node(out: &mut String, node: &Node) {
    match node {
        Node::Element(e) => write_element(out, e),
        Node::Text(t) => escape_into(out, t, false),
        Node::Raw(r) => out.push_str(r),
    }
}

fn write_element(out: &mut String, e: &Element) {
    out.push('<');
    out.push_str(&e.name);
    for (k, v) in &e.attrs {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        escape_into(out, v, true);
        out.push('"');
    }
    if e.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for child in &e.children {
        write_node(out, child);
    }
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}

/// Ghi một phần tử ra chuỗi XML (không có khai báo), tiện cho test.
pub fn element_to_string(e: &Element) -> String {
    let mut out = String::new();
    write_element(&mut out, e);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_namespaces_comments_and_entities() {
        let src = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="urn:w" xmlns:mc="urn:mc" mc:Ignorable="w14"><!-- c --><w:body><w:p><w:r><w:t xml:space="preserve"> a &amp; b &lt;c&gt; &#x1EA1;</w:t></w:r></w:p><w:sectPr/></w:body></w:document>"#;
        let doc = Document::parse(src.as_bytes(), "document.xml").unwrap();
        assert_eq!(doc.root.name, "w:document");
        assert_eq!(doc.root.attr("mc:Ignorable"), Some("w14"));
        let t = doc.root.descendants("t")[0];
        assert_eq!(t.text(), " a & b <c> ạ");
        let out = String::from_utf8(doc.to_bytes()).unwrap();
        assert!(out.contains(r#"<w:t xml:space="preserve"> a &amp; b &lt;c&gt; ạ</w:t>"#));
        assert!(out.contains("<!-- c -->"));
        assert!(out.contains("<w:sectPr/>"));
        let again = Document::parse(out.as_bytes(), "x").unwrap();
        assert_eq!(again, doc);
    }

    #[test]
    fn ordered_insert_respects_schema_order() {
        let mut ppr = Element::new("w:pPr").with_child(Element::new("w:jc"));
        let order = ["pStyle", "spacing", "ind", "jc"];
        ppr.child_or_insert_ordered("spacing", &order);
        ppr.child_or_insert_ordered("pStyle", &order);
        let names: Vec<_> = ppr.elements().map(|e| e.name.clone()).collect();
        assert_eq!(names, ["w:pStyle", "w:spacing", "w:jc"]);
    }

    #[test]
    fn rejects_mismatched_tags() {
        assert!(Document::parse(b"<a><b></a>", "x").is_err());
    }
}
