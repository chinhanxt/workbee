//! Thuộc tính tài liệu (docProps/core.xml, app.xml, custom.xml) dùng chung cho Word và Excel.

use crate::error::Result;
use crate::package::{Package, REL_CORE, REL_CUSTOM};
use crate::xml::{Document, Element, Node};

const CORE_PART: &str = "docProps/core.xml";
const CT_CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";

fn core_part(pkg: &Package) -> Result<Option<String>> {
    Ok(pkg
        .relationships("")?
        .into_iter()
        .find(|r| r.rel_type == REL_CORE)
        .map(|r| r.target))
}

fn ensure_core(pkg: &mut Package) -> Result<String> {
    if let Some(part) = core_part(pkg)? {
        if pkg.has(&part) {
            return Ok(part);
        }
    }
    let doc = Document {
        root: Element::new("cp:coreProperties")
            .with_attr(
                "xmlns:cp",
                "http://schemas.openxmlformats.org/package/2006/metadata/core-properties",
            )
            .with_attr("xmlns:dc", "http://purl.org/dc/elements/1.1/")
            .with_attr("xmlns:dcterms", "http://purl.org/dc/terms/")
            .with_attr("xmlns:dcmitype", "http://purl.org/dc/dcmitype/")
            .with_attr("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance"),
        prolog: Vec::new(),
    };
    pkg.set_xml(CORE_PART, &doc);
    pkg.ensure_override(CORE_PART, CT_CORE)?;
    pkg.add_relationship("", REL_CORE, CORE_PART)?;
    Ok(CORE_PART.to_string())
}

/// Đặt giá trị một trường của core.xml (`dc:creator`, `dc:title`...); chuỗi rỗng xoá chữ.
fn set_core_field(root: &mut Element, qualified: &str, value: &str) {
    let local = crate::xml::local(qualified).to_string();
    if let Some(e) = root.child_mut(&local) {
        e.set_text(value);
        return;
    }
    root.children
        .push(Node::Element(Element::new(qualified).with_text(value)));
}

/// Gốc core.xml phải khai báo mọi tiền tố mà ta có thể thêm (`dc:title`, `cp:lastModifiedBy`).
/// WHY: openpyxl và vài phần mềm khác khai báo `xmlns:dc` ngay trên từng phần tử con, nên phần tử mới
/// thêm ở gốc sẽ dùng tiền tố chưa khai báo và cả file không mở được.
fn declare_core_namespaces(root: &mut Element) {
    for (prefix, uri) in [
        ("cp", "http://schemas.openxmlformats.org/package/2006/metadata/core-properties"),
        ("dc", "http://purl.org/dc/elements/1.1/"),
        ("dcterms", "http://purl.org/dc/terms/"),
        ("xsi", "http://www.w3.org/2001/XMLSchema-instance"),
    ] {
        let key = format!("xmlns:{prefix}");
        if root.attr(&key).is_none() {
            root.set_attr(key, uri);
        }
    }
}

/// Đặt tác giả và tiêu đề; chuỗi rỗng = giữ nguyên. Trả `true` nếu có sửa.
pub fn set_author_title(pkg: &mut Package, author: &str, title: &str) -> Result<bool> {
    let author = author.trim();
    let title = title.trim();
    if author.is_empty() && title.is_empty() {
        return Ok(false);
    }
    let part = ensure_core(pkg)?;
    pkg.edit_xml(&part, |doc| {
        declare_core_namespaces(&mut doc.root);
        if !author.is_empty() {
            set_core_field(&mut doc.root, "dc:creator", author);
            set_core_field(&mut doc.root, "cp:lastModifiedBy", author);
        }
        if !title.is_empty() {
            set_core_field(&mut doc.root, "dc:title", title);
        }
        Ok(())
    })?;
    Ok(true)
}

/// Xoá thông tin cá nhân như lệnh "Remove Personal Information" của Office: người tạo/sửa,
/// công ty, người quản lý, thuộc tính tuỳ chỉnh, lần in cuối. Giữ tiêu đề và ngày tạo.
/// `keep_author`: tác giả vừa đặt thì không xoá.
pub fn clean_personal_info(pkg: &mut Package, keep_author: bool) -> Result<()> {
    if let Some(part) = core_part(pkg)? {
        if pkg.has(&part) {
            pkg.edit_xml(&part, |doc| {
                let mut drop = vec!["lastPrinted", "keywords", "category", "contentStatus"];
                if !keep_author {
                    drop.extend(["creator", "lastModifiedBy"]);
                }
                doc.root.remove_children(&drop);
                Ok(())
            })?;
        }
    }
    if pkg.has("docProps/app.xml") {
        pkg.edit_xml("docProps/app.xml", |doc| {
            doc.root.remove_children(&["Company", "Manager", "HyperlinkBase"]);
            Ok(())
        })?;
    }
    // Thuộc tính tuỳ chỉnh thường mang tên người/đơn vị: bỏ hẳn part và quan hệ.
    let custom: Vec<_> = pkg
        .relationships("")?
        .into_iter()
        .filter(|r| r.rel_type == REL_CUSTOM)
        .collect();
    for rel in custom {
        pkg.remove(&rel.target);
        pkg.remove_override(&rel.target)?;
        pkg.remove_relationship("", &rel.id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal() -> Package {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opt = zip::write::SimpleFileOptions::default();
        use std::io::Write;
        zip.start_file("[Content_Types].xml", opt).unwrap();
        zip.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"></Types>"#).unwrap();
        zip.start_file("docProps/app.xml", opt).unwrap();
        zip.write_all(br#"<Properties><Company>ACME</Company><Pages>1</Pages></Properties>"#).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        Package::from_bytes(&bytes, std::path::Path::new("t.docx")).unwrap()
    }

    #[test]
    fn creates_core_and_cleans_company() {
        let mut pkg = minimal();
        assert!(set_author_title(&mut pkg, "Phòng HC", "Báo cáo").unwrap());
        clean_personal_info(&mut pkg, true).unwrap();
        let core = pkg.xml(CORE_PART).unwrap();
        assert_eq!(core.root.child("creator").unwrap().text(), "Phòng HC");
        assert_eq!(core.root.child("title").unwrap().text(), "Báo cáo");
        let app = pkg.xml("docProps/app.xml").unwrap();
        assert!(app.root.child("Company").is_none());
        assert!(app.root.child("Pages").is_some());
        assert_eq!(pkg.relationships("").unwrap().len(), 1);
    }
}
