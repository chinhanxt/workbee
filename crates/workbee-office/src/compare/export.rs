//! Xuất "bản so sánh": DOCX theo bản B với Theo dõi thay đổi thật của Word (`w:ins`/`w:del`), để mở
//! bằng Word/LibreOffice là thấy chữ chèn gạch dưới, chữ xoá gạch ngang, và Chấp nhận/Từ chối được.

use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::extract::{self, SourceKind};
use super::{paragraph_ops, summarize, MatchOptions, ParaOp, Part, Stats};
use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::tools::ToolContext;
use crate::xml::{Document, Element, Node};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportArgs {
    pub a: PathBuf,
    pub b: PathBuf,
    /// File ra; bỏ trống thì `tên B-so-sanh.docx` cạnh bản B.
    #[serde(default)]
    pub out: Option<PathBuf>,
    /// Tên người sửa hiện trong Word.
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(flatten)]
    pub options: MatchOptions,
}

fn default_author() -> String {
    "Workbee".into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReply {
    pub output: PathBuf,
    pub stats: Stats,
}

/// Đoạn nào của tài liệu có chữ (cho Word, kèm vị trí trong danh sách mọi đoạn).
fn non_empty(all: &[String]) -> (Vec<String>, Vec<usize>) {
    let mut texts = Vec::new();
    let mut positions = Vec::new();
    for (pos, text) in all.iter().enumerate() {
        if !text.trim().is_empty() {
            texts.push(text.clone());
            positions.push(pos);
        }
    }
    (texts, positions)
}

/// Việc làm với một đoạn của B.
enum Action {
    Added,
    Changed { a_text: String, parts: Vec<Part> },
}

/// Kế hoạch sửa theo vị trí đoạn của B (tính cả đoạn rỗng).
#[derive(Default)]
struct Plan {
    actions: HashMap<usize, Action>,
    removed_before: HashMap<usize, Vec<String>>,
    removed_end: Vec<String>,
}

fn build_plan(ops: &[ParaOp], a: &[String], b_positions: &[usize]) -> Plan {
    let mut plan = Plan::default();
    let mut pending: Vec<String> = Vec::new();
    for op in ops {
        let b_index = match op {
            ParaOp::Removed { a: x } => {
                pending.push(a[*x].clone());
                continue;
            }
            ParaOp::Same { b, .. } | ParaOp::Added { b } | ParaOp::Changed { b, .. } => *b,
        };
        let pos = b_positions[b_index];
        if !pending.is_empty() {
            plan.removed_before.entry(pos).or_default().append(&mut pending);
        }
        match op {
            ParaOp::Added { .. } => {
                plan.actions.insert(pos, Action::Added);
            }
            ParaOp::Changed { a: x, parts, .. } => {
                plan.actions.insert(pos, Action::Changed { a_text: a[*x].clone(), parts: parts.clone() });
            }
            _ => {}
        }
    }
    plan.removed_end = pending;
    plan
}

/// Thuộc tính một lần sửa: id tăng dần, tác giả, thời điểm.
struct Revision {
    next_id: u64,
    author: String,
    date: String,
    prefix: String,
}

impl Revision {
    fn name(&self, local: &str) -> String {
        if self.prefix.is_empty() {
            local.to_string()
        } else {
            format!("{}:{local}", self.prefix)
        }
    }

    /// Phần tử `w:ins`/`w:del` có đủ id, tác giả, ngày.
    fn mark(&mut self, local: &str) -> Element {
        let id = self.next_id;
        self.next_id += 1;
        Element::new(self.name(local))
            .with_attr(self.name("id"), id.to_string())
            .with_attr(self.name("author"), self.author.clone())
            .with_attr(self.name("date"), self.date.clone())
    }

    /// Một run chữ; `deleted` dùng `w:delText`. Tab và xuống dòng thành `w:tab`/`w:br`.
    fn run(&self, text: &str, rpr: Option<&Element>, deleted: bool) -> Element {
        let mut r = Element::new(self.name("r"));
        if let Some(rpr) = rpr {
            r.children.push(Node::Element(rpr.clone()));
        }
        let text_name = if deleted { "delText" } else { "t" };
        let mut buf = String::new();
        let flush = |buf: &mut String, r: &mut Element| {
            if !buf.is_empty() {
                let t = Element::new(self.name(text_name))
                    .with_attr("xml:space", "preserve")
                    .with_text(std::mem::take(buf));
                r.children.push(Node::Element(t));
            }
        };
        for c in text.chars() {
            match c {
                '\t' => {
                    flush(&mut buf, &mut r);
                    r.children.push(Node::Element(Element::new(self.name("tab"))));
                }
                '\n' => {
                    flush(&mut buf, &mut r);
                    r.children.push(Node::Element(Element::new(self.name("br"))));
                }
                _ => buf.push(c),
            }
        }
        flush(&mut buf, &mut r);
        r
    }

    /// Đánh dấu dấu xuống đoạn (¶) là chèn/xoá: `w:pPr/w:rPr/w:ins|w:del`.
    fn mark_paragraph(&mut self, p: &mut Element, local: &str) {
        let mark = self.mark(local);
        let ppr_name = self.name("pPr");
        let rpr_name = self.name("rPr");
        if p.child("pPr").is_none() {
            p.children.insert(0, Node::Element(Element::new(ppr_name)));
        }
        let ppr = p.child_mut("pPr").expect("vừa chèn");
        // rPr của dấu đoạn phải đứng cuối pPr (trước sectPr/pPrChange theo schema thì đủ đúng cho Word).
        if ppr.child("rPr").is_none() {
            let index = ppr
                .children
                .iter()
                .position(|n| matches!(n, Node::Element(e) if matches!(e.local(), "sectPr" | "pPrChange")))
                .unwrap_or(ppr.children.len());
            ppr.children.insert(index, Node::Element(Element::new(rpr_name)));
        }
        let rpr = ppr.child_mut("rPr").expect("vừa chèn");
        rpr.remove_children(&["ins", "del"]);
        rpr.children.insert(0, Node::Element(mark));
    }

    /// Đoạn chỉ có ở bản A: toàn bộ chữ và dấu đoạn là "đã xoá".
    fn deleted_paragraph(&mut self, text: &str) -> Element {
        let mut p = Element::new(self.name("p"));
        self.mark_paragraph(&mut p, "del");
        let mut del = self.mark("del");
        del.children.push(Node::Element(self.run(text, None, true)));
        p.children.push(Node::Element(del));
        p
    }

    /// Bọc mọi run của đoạn trong `w:ins` (đi vào hyperlink, smartTag, sdt).
    fn wrap_runs_inserted(&mut self, container: &mut Element) {
        let old = std::mem::take(&mut container.children);
        for node in old {
            match node {
                Node::Element(e) if e.local() == "r" => {
                    let mut ins = self.mark("ins");
                    ins.children.push(Node::Element(e));
                    container.children.push(Node::Element(ins));
                }
                Node::Element(mut e)
                    if matches!(e.local(), "hyperlink" | "smartTag" | "customXml" | "sdt" | "sdtContent" | "fldSimple") =>
                {
                    self.wrap_runs_inserted(&mut e);
                    container.children.push(Node::Element(e));
                }
                other => container.children.push(other),
            }
        }
    }

    fn mark_added(&mut self, p: &mut Element) {
        self.wrap_runs_inserted(p);
        self.mark_paragraph(p, "ins");
    }

    /// Đoạn bị sửa: dựng lại các run từ các mẩu same/added/removed, giữ pPr và rPr của run đầu.
    fn rebuild_changed(&mut self, p: &mut Element, parts: &[Part]) {
        let rpr = p
            .descendants("r")
            .first()
            .and_then(|r| r.child("rPr").cloned())
            .map(|mut rpr| {
                rpr.remove_children(&["ins", "del", "rPrChange"]);
                rpr
            });
        let old = std::mem::take(&mut p.children);
        for node in old {
            if let Node::Element(e) = &node {
                if matches!(e.local(), "pPr" | "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd") {
                    p.children.push(node);
                }
            }
        }
        for part in parts {
            match part.kind.as_str() {
                "added" => {
                    let mut ins = self.mark("ins");
                    ins.children.push(Node::Element(self.run(&part.text, rpr.as_ref(), false)));
                    p.children.push(Node::Element(ins));
                }
                "removed" => {
                    let mut del = self.mark("del");
                    del.children.push(Node::Element(self.run(&part.text, rpr.as_ref(), true)));
                    p.children.push(Node::Element(del));
                }
                _ => p.children.push(Node::Element(self.run(&part.text, rpr.as_ref(), false))),
            }
        }
    }
}

/// Đoạn có nội dung không dựng lại được từ chữ (hình, trường, liên kết, sửa đổi cũ...).
fn is_complex(p: &Element) -> bool {
    let mut complex = false;
    p.walk(&mut |e| {
        if matches!(
            e.local(),
            "drawing" | "pict" | "object" | "fldChar" | "fldSimple" | "instrText" | "ins" | "del" | "moveFrom"
                | "moveTo" | "hyperlink" | "footnoteReference" | "endnoteReference" | "txbxContent" | "oMath" | "sym"
        ) {
            complex = true;
        }
    });
    complex
}

fn rewrite(container: &mut Element, pos: &mut usize, plan: &Plan, rev: &mut Revision) {
    let old = std::mem::take(&mut container.children);
    for node in old {
        match node {
            Node::Element(mut e) if e.local() == "p" => {
                if let Some(texts) = plan.removed_before.get(pos) {
                    for text in texts {
                        container.children.push(Node::Element(rev.deleted_paragraph(text)));
                    }
                }
                match plan.actions.get(pos) {
                    Some(Action::Added) => rev.mark_added(&mut e),
                    Some(Action::Changed { a_text, parts }) => {
                        if is_complex(&e) {
                            // WHY: dựng lại run sẽ làm mất hình/trường; ghi "xoá bản cũ, chèn bản mới" cả đoạn.
                            container.children.push(Node::Element(rev.deleted_paragraph(a_text)));
                            rev.mark_added(&mut e);
                        } else {
                            rev.rebuild_changed(&mut e, parts);
                        }
                    }
                    None => {}
                }
                container.children.push(Node::Element(e));
                *pos += 1;
            }
            Node::Element(e) if e.local() == "sectPr" => container.children.push(Node::Element(e)),
            Node::Element(mut e) => {
                rewrite(&mut e, pos, plan, rev);
                container.children.push(Node::Element(e));
            }
            other => container.children.push(other),
        }
    }
}

/// Thời điểm hiện tại dạng `2026-12-01T08:30:00Z` (UTC), không cần thư viện ngày giờ.
fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Thuật toán civil_from_days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// `tên-so-sanh.đuôi` cạnh `b`, trùng thì thêm ` (1)`, ` (2)`...
fn default_output(b: &Path, ext: &str) -> PathBuf {
    let dir = b.parent().unwrap_or_else(|| Path::new(""));
    let stem = b.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "ban".into());
    let first = dir.join(format!("{stem}-so-sanh.{ext}"));
    if !first.exists() {
        return first;
    }
    (1..10_000)
        .map(|n| dir.join(format!("{stem}-so-sanh ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Đoạn chữ của A: Word lấy thân tài liệu (bản so sánh chỉ đánh dấu phần thân), loại khác lấy toàn bộ.
fn a_paragraphs(a: &Path) -> Result<Vec<String>> {
    if extract::source_kind(a)? == SourceKind::Word {
        let all = extract::word_body_all(&Package::open(a)?)?;
        return Ok(non_empty(&all).0);
    }
    extract::paragraphs(a)
}

/// `compare_export`.
pub fn export(args: ExportArgs, ctx: &mut ToolContext<'_>) -> Result<ExportReply> {
    (ctx.progress)(0, 3);
    let a = a_paragraphs(&args.a)?;
    (ctx.progress)(1, 3);
    let mut rev = Revision {
        next_id: 900_000,
        author: if args.author.trim().is_empty() { default_author() } else { args.author.trim().to_string() },
        date: now_iso(),
        prefix: "w".into(),
    };
    let b_is_word = extract::source_kind(&args.b)? == SourceKind::Word;
    let (bytes, stats, ext) = if b_is_word {
        let mut pkg = Package::open(&args.b)?;
        let main = extract::word_main(&pkg)?;
        let (b_texts, positions) = non_empty(&extract::word_body_all(&pkg)?);
        let ops = paragraph_ops(&a, &b_texts, args.options);
        let stats = summarize(&ops, &a, &b_texts).stats;
        let plan = build_plan(&ops, &a, &positions);
        pkg.edit_xml(&main, |doc| {
            rev.prefix = doc.root.prefix().to_string();
            let body = doc
                .root
                .child_mut("body")
                .ok_or_else(|| OfficeError::Invalid("Tài liệu Word không có phần thân.".into()))?;
            let mut pos = 0usize;
            rewrite(body, &mut pos, &plan, &mut rev);
            let at = body
                .children
                .iter()
                .rposition(|n| matches!(n, Node::Element(e) if e.local() == "sectPr"))
                .unwrap_or(body.children.len());
            for (k, text) in plan.removed_end.iter().enumerate() {
                body.children.insert(at + k, Node::Element(rev.deleted_paragraph(text)));
            }
            Ok(())
        })?;
        let ext = args
            .b
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("docx")
            .to_ascii_lowercase();
        (pkg.to_bytes()?, stats, ext)
    } else {
        let b_texts = extract::paragraphs(&args.b)?;
        let ops = paragraph_ops(&a, &b_texts, args.options);
        let stats = summarize(&ops, &a, &b_texts).stats;
        (new_document(&ops, &a, &b_texts, &mut rev)?, stats, "docx".to_string())
    };
    (ctx.progress)(2, 3);
    let output = args.out.clone().unwrap_or_else(|| default_output(&args.b, &ext));
    crate::output::atomic_write(&output, &bytes)?;
    (ctx.progress)(3, 3);
    Ok(ExportReply { output, stats })
}

/// DOCX mới tinh từ danh sách đoạn (khi bản B không phải Word).
fn new_document(ops: &[ParaOp], a: &[String], b: &[String], rev: &mut Revision) -> Result<Vec<u8>> {
    let mut body = Element::new("w:body");
    for op in ops {
        let p = match op {
            ParaOp::Same { b: y, .. } => {
                let mut p = Element::new("w:p");
                p.children.push(Node::Element(rev.run(&b[*y], None, false)));
                p
            }
            ParaOp::Added { b: y } => {
                let mut p = Element::new("w:p");
                p.children.push(Node::Element(rev.run(&b[*y], None, false)));
                rev.mark_added(&mut p);
                p
            }
            ParaOp::Removed { a: x } => rev.deleted_paragraph(&a[*x]),
            ParaOp::Changed { parts, .. } => {
                let mut p = Element::new("w:p");
                rev.rebuild_changed(&mut p, parts);
                p
            }
        };
        body.children.push(Node::Element(p));
    }
    body.children.push(Node::Element(
        Element::new("w:sectPr").with_child(
            Element::new("w:pgSz").with_attr("w:w", "11906").with_attr("w:h", "16838"),
        ),
    ));
    let document = Document {
        root: Element::new("w:document")
            .with_attr("xmlns:w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main")
            .with_child(body),
        prolog: Vec::new(),
    };
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let zip_err = |e: zip::result::ZipError| OfficeError::Invalid(format!("Không ghi được DOCX: {e}"));
    let io_err = |e: std::io::Error| OfficeError::Invalid(format!("Không ghi được DOCX: {e}"));
    for (name, data) in [
        ("[Content_Types].xml", content_types.as_bytes().to_vec()),
        ("_rels/.rels", rels.as_bytes().to_vec()),
        ("word/document.xml", document.to_bytes()),
    ] {
        zip.start_file(name, options).map_err(zip_err)?;
        zip.write_all(&data).map_err(io_err)?;
    }
    Ok(zip.finish().map_err(zip_err)?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_date_has_expected_shape() {
        let d = now_iso();
        assert_eq!(d.len(), 20);
        assert!(d.ends_with('Z') && d.as_bytes()[10] == b'T');
        assert!(d.starts_with("20"));
    }

    #[test]
    fn plan_places_removed_paragraphs_before_next_b_paragraph() {
        let a: Vec<String> = ["giữ", "bỏ 1", "bỏ 2", "cuối"].iter().map(|s| s.to_string()).collect();
        let b: Vec<String> = ["giữ", "cuối", "thêm"].iter().map(|s| s.to_string()).collect();
        let ops = paragraph_ops(&a, &b, MatchOptions::default());
        // B có đoạn rỗng ở vị trí 1 nên vị trí thật là 0, 2, 3.
        let plan = build_plan(&ops, &a, &[0, 2, 3]);
        assert_eq!(plan.removed_before.get(&2), Some(&vec!["bỏ 1".to_string(), "bỏ 2".to_string()]));
        assert!(matches!(plan.actions.get(&3), Some(Action::Added)));
        assert!(plan.removed_end.is_empty());
    }
}
