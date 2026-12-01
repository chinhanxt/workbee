//! Gói OOXML (DOCX/DOCM/DOTX/DOTM, XLSX/XLSM/XLTX/XLAM): đọc toàn bộ vào bộ nhớ, sửa part, ghi lại.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{OfficeError, Result};
use crate::xml::{Document, Element};

/// Một gói OOXML trong bộ nhớ. Giữ nguyên thứ tự part để file ghi ra giống bản gốc nhất có thể.
#[derive(Debug, Clone)]
pub struct Package {
    order: Vec<String>,
    parts: BTreeMap<String, Vec<u8>>,
    source: PathBuf,
}

pub const CT_RELS: &str = "application/vnd.openxmlformats-package.relationships+xml";
pub const REL_OFFICE_DOC: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
pub const REL_CORE: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
pub const REL_EXTENDED: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
pub const REL_CUSTOM: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties";

impl Package {
    pub fn open(path: &Path) -> Result<Package> {
        let bytes = std::fs::read(path).map_err(|e| OfficeError::io(path, e))?;
        Package::from_bytes(&bytes, path)
    }

    pub fn from_bytes(bytes: &[u8], source: &Path) -> Result<Package> {
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|_| OfficeError::NotOoxml(source.to_path_buf()))?;
        let mut order = Vec::with_capacity(archive.len());
        let mut parts = BTreeMap::new();
        for index in 0..archive.len() {
            let mut file = archive
                .by_index(index)
                .map_err(|_| OfficeError::NotOoxml(source.to_path_buf()))?;
            if file.is_dir() {
                continue;
            }
            let name = file
                .name()
                .map_err(|_| OfficeError::NotOoxml(source.to_path_buf()))?
                .trim_start_matches('/')
                .to_string();
            let mut data = Vec::with_capacity(file.size() as usize);
            file.read_to_end(&mut data)
                .map_err(|e| OfficeError::io(source, e))?;
            order.push(name.clone());
            parts.insert(name, data);
        }
        if !parts.contains_key("[Content_Types].xml") {
            return Err(OfficeError::NotOoxml(source.to_path_buf()));
        }
        Ok(Package {
            order,
            parts,
            source: source.to_path_buf(),
        })
    }

    pub fn source(&self) -> &Path {
        &self.source
    }

    pub fn has(&self, name: &str) -> bool {
        self.parts.contains_key(name)
    }

    pub fn part_names(&self) -> impl Iterator<Item = &str> {
        self.order.iter().map(String::as_str)
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.parts.get(name).map(Vec::as_slice)
    }

    pub fn set(&mut self, name: &str, data: Vec<u8>) {
        if !self.parts.contains_key(name) {
            self.order.push(name.to_string());
        }
        self.parts.insert(name.to_string(), data);
    }

    pub fn remove(&mut self, name: &str) -> bool {
        self.order.retain(|n| n != name);
        self.parts.remove(name).is_some()
    }

    pub fn xml(&self, name: &str) -> Result<Document> {
        let bytes = self.get(name).ok_or_else(|| OfficeError::MissingPart {
            part: name.to_string(),
        })?;
        Document::parse(bytes, name)
    }

    pub fn xml_opt(&self, name: &str) -> Result<Option<Document>> {
        match self.get(name) {
            Some(bytes) => Document::parse(bytes, name).map(Some),
            None => Ok(None),
        }
    }

    pub fn set_xml(&mut self, name: &str, doc: &Document) {
        self.set(name, doc.to_bytes());
    }

    /// Đọc, sửa, ghi lại một part XML trong một bước.
    pub fn edit_xml<T>(&mut self, name: &str, f: impl FnOnce(&mut Document) -> Result<T>) -> Result<T> {
        let mut doc = self.xml(name)?;
        let out = f(&mut doc)?;
        self.set_xml(name, &doc);
        Ok(out)
    }

    /// Part chính theo quan hệ officeDocument của gói (`word/document.xml`, `xl/workbook.xml`...).
    pub fn main_part(&self) -> Result<String> {
        let rels = self.relationships("")?;
        rels.iter()
            .find(|r| r.rel_type == REL_OFFICE_DOC)
            .map(|r| r.target.clone())
            .ok_or_else(|| OfficeError::MissingPart {
                part: "officeDocument".into(),
            })
    }

    /// Đường dẫn file .rels của một part (`word/document.xml` → `word/_rels/document.xml.rels`).
    pub fn rels_path(part: &str) -> String {
        match part.rsplit_once('/') {
            Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
            None if part.is_empty() => "_rels/.rels".to_string(),
            None => format!("_rels/{part}.rels"),
        }
    }

    /// Quan hệ của part (`""` là gói). Target đã được chuẩn hoá thành đường dẫn tuyệt đối trong gói
    /// (trừ quan hệ External).
    pub fn relationships(&self, part: &str) -> Result<Vec<Relationship>> {
        let path = Self::rels_path(part);
        let Some(doc) = self.xml_opt(&path)? else {
            return Ok(Vec::new());
        };
        let base = part.rsplit_once('/').map_or("", |(d, _)| d);
        Ok(doc
            .root
            .children_named("Relationship")
            .map(|r| {
                let external = r.attr("TargetMode") == Some("External");
                let raw = r.attr("Target").unwrap_or_default();
                Relationship {
                    id: r.attr("Id").unwrap_or_default().to_string(),
                    rel_type: r.attr("Type").unwrap_or_default().to_string(),
                    target: if external {
                        raw.to_string()
                    } else {
                        resolve_target(base, raw)
                    },
                    external,
                }
            })
            .collect())
    }

    /// Thêm quan hệ mới cho `part`, trả Id. `target` là đường dẫn tương đối với thư mục của part.
    pub fn add_relationship(&mut self, part: &str, rel_type: &str, target: &str) -> Result<String> {
        let path = Self::rels_path(part);
        let mut doc = match self.xml_opt(&path)? {
            Some(doc) => doc,
            None => Document {
                root: Element::new("Relationships").with_attr(
                    "xmlns",
                    "http://schemas.openxmlformats.org/package/2006/relationships",
                ),
                prolog: Vec::new(),
            },
        };
        let used: Vec<String> = doc
            .root
            .children_named("Relationship")
            .filter_map(|r| r.attr("Id").map(str::to_string))
            .collect();
        let mut n = used.len() + 1;
        let id = loop {
            let candidate = format!("rId{n}");
            if !used.contains(&candidate) {
                break candidate;
            }
            n += 1;
        };
        doc.root.children.push(crate::xml::Node::Element(
            Element::new("Relationship")
                .with_attr("Id", id.clone())
                .with_attr("Type", rel_type)
                .with_attr("Target", target),
        ));
        self.set_xml(&path, &doc);
        Ok(id)
    }

    /// Xoá quan hệ theo Id của `part`.
    pub fn remove_relationship(&mut self, part: &str, id: &str) -> Result<()> {
        let path = Self::rels_path(part);
        if let Some(mut doc) = self.xml_opt(&path)? {
            doc.root.children.retain(|n| {
                !matches!(n, crate::xml::Node::Element(e) if e.local() == "Relationship" && e.attr("Id") == Some(id))
            });
            self.set_xml(&path, &doc);
        }
        Ok(())
    }

    /// Bảo đảm `[Content_Types].xml` có Override cho `part_name` (không dấu `/` đầu).
    pub fn ensure_override(&mut self, part_name: &str, content_type: &str) -> Result<()> {
        self.edit_xml("[Content_Types].xml", |doc| {
            let target = format!("/{part_name}");
            let exists = doc
                .root
                .children_named("Override")
                .any(|o| o.attr("PartName") == Some(target.as_str()));
            if !exists {
                doc.root.children.push(crate::xml::Node::Element(
                    Element::new("Override")
                        .with_attr("PartName", target)
                        .with_attr("ContentType", content_type),
                ));
            }
            Ok(())
        })
    }

    /// Bỏ Override của một part đã xoá.
    pub fn remove_override(&mut self, part_name: &str) -> Result<()> {
        self.edit_xml("[Content_Types].xml", |doc| {
            let target = format!("/{part_name}");
            doc.root.children.retain(|n| {
                !matches!(n, crate::xml::Node::Element(e) if e.local() == "Override" && e.attr("PartName") == Some(target.as_str()))
            });
            Ok(())
        })
    }

    /// ContentType của part chính trong `[Content_Types].xml`.
    pub fn content_type(&self, part_name: &str) -> Result<Option<String>> {
        let doc = self.xml("[Content_Types].xml")?;
        let target = format!("/{part_name}");
        if let Some(o) = doc
            .root
            .children_named("Override")
            .find(|o| o.attr("PartName").is_some_and(|p| p.eq_ignore_ascii_case(&target)))
        {
            return Ok(o.attr("ContentType").map(str::to_string));
        }
        let ext = part_name.rsplit_once('.').map_or("", |(_, e)| e);
        let found = doc
            .root
            .children_named("Default")
            .find(|d| d.attr("Extension").is_some_and(|e| e.eq_ignore_ascii_case(ext)))
            .and_then(|d| d.attr("ContentType").map(str::to_string));
        Ok(found)
    }

    /// Đặt ContentType của một part qua Override (thay nếu đã có).
    pub fn set_content_type(&mut self, part_name: &str, content_type: &str) -> Result<()> {
        self.edit_xml("[Content_Types].xml", |doc| {
            let target = format!("/{part_name}");
            let mut found = false;
            for o in doc.root.elements_mut() {
                if o.local() == "Override" && o.attr("PartName") == Some(target.as_str()) {
                    o.set_attr("ContentType", content_type);
                    found = true;
                }
            }
            if !found {
                doc.root.children.push(crate::xml::Node::Element(
                    Element::new("Override")
                        .with_attr("PartName", target)
                        .with_attr("ContentType", content_type),
                ));
            }
            Ok(())
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        // WHY [Content_Types].xml đầu tiên: một số trình đọc cũ đòi nó đứng đầu gói.
        let mut names: Vec<&String> = self.order.iter().collect();
        names.sort_by_key(|n| *n != "[Content_Types].xml");
        for name in names {
            let data = &self.parts[name];
            writer
                .start_file(name.as_str(), options)
                .map_err(|e| OfficeError::Invalid(format!("Không ghi được ZIP: {e}")))?;
            writer
                .write_all(data)
                .map_err(|e| OfficeError::io(&self.source, e))?;
        }
        let cursor = writer
            .finish()
            .map_err(|e| OfficeError::Invalid(format!("Không ghi được ZIP: {e}")))?;
        Ok(cursor.into_inner())
    }

    /// Ghi gói ra `path` an toàn: ghi file tạm cùng thư mục rồi đổi tên (ghi đè nếu có).
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let bytes = self.to_bytes()?;
        crate::output::atomic_write(path, &bytes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationship {
    pub id: String,
    pub rel_type: String,
    /// Đường dẫn part tuyệt đối trong gói (không có `/` đầu), hoặc URL nếu `external`.
    pub target: String,
    pub external: bool,
}

/// Ghép `target` tương đối vào thư mục `base`, xử lý `..` và `/` đầu.
pub fn resolve_target(base: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_string();
    }
    let mut stack: Vec<&str> = if base.is_empty() {
        Vec::new()
    } else {
        base.split('/').collect()
    };
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            s => stack.push(s),
        }
    }
    stack.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_targets() {
        assert_eq!(resolve_target("word", "styles.xml"), "word/styles.xml");
        assert_eq!(resolve_target("xl/worksheets", "../printerSettings/p1.bin"), "xl/printerSettings/p1.bin");
        assert_eq!(resolve_target("", "word/document.xml"), "word/document.xml");
        assert_eq!(resolve_target("word", "/word/x.xml"), "word/x.xml");
    }

    #[test]
    fn rels_path_for_parts() {
        assert_eq!(Package::rels_path(""), "_rels/.rels");
        assert_eq!(Package::rels_path("word/document.xml"), "word/_rels/document.xml.rels");
    }
}
