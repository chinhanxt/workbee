//! Sửa lỗi / viết lại / dịch nguyên tệp Word mà giữ định dạng: AI chỉ thay chữ từng đoạn, kiểu đoạn, font
//! của lần chạy đầu, bảng, hình, đầu/chân trang giữ nguyên. Sửa lỗi xuất thêm bản có theo dõi thay đổi
//! (Track Changes) bằng bộ So sánh văn bản sẵn có để người dùng chấp nhận/bỏ từng chỗ trong Word.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use workbee_office::compare::extract::{paragraph_text, word_main};
use workbee_office::error::{OfficeError, Result};
use workbee_office::package::Package;
use workbee_office::pdf::doc::sibling;
use workbee_office::task::FileReport;
use workbee_office::tools::ToolContext;
use workbee_office::xml::{Element, Node};

use crate::engine::{self, Ask, Lease};
use crate::text::SYSTEM;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WordTask {
    Proofread,
    Formal,
    Translate,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordArgs {
    pub files: Vec<PathBuf>,
    pub task: WordTask,
    /// Dịch: en | vi | zh | ja | ko | fr.
    #[serde(default)]
    pub language: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordReply {
    pub reports: Vec<FileReport>,
    /// Số đoạn đã đổi / số đoạn có chữ.
    pub changed: usize,
    pub paragraphs: usize,
}

/// Đoạn có mã trường (mục lục, số trang), hình vẽ, công thức: không động vào để khỏi hỏng tài liệu.
fn untouchable(p: &Element) -> bool {
    let mut found = false;
    p.walk(&mut |e| {
        if matches!(e.local(), "fldChar" | "instrText" | "fldSimple" | "drawing" | "pict" | "object" | "oMath" | "oMathPara" | "sdt" | "ins" | "del") {
            found = true;
        }
    });
    found
}

/// Gọi `f` cho từng đoạn `w:p` (có thể sửa) theo thứ tự đọc, không đi vào đoạn lồng trong đoạn.
fn each_paragraph_mut(container: &mut Element, f: &mut dyn FnMut(&mut Element)) {
    for child in container.elements_mut() {
        match child.local() {
            "p" => f(child),
            "sectPr" => {}
            _ => each_paragraph_mut(child, f),
        }
    }
}

/// Thay chữ của đoạn: chữ mới vào `w:t` đầu tiên (giữ định dạng lần chạy đó), xoá chữ ở các lần chạy khác.
pub fn replace_paragraph_text(p: &mut Element, text: &str) {
    let mut placed = false;
    fn visit(e: &mut Element, text: &str, placed: &mut bool) {
        for child in e.elements_mut() {
            if child.local() == "r" {
                let mut keep: Vec<Node> = Vec::new();
                for node in std::mem::take(&mut child.children) {
                    match node {
                        Node::Element(el) if el.local() == "t" => {
                            if !*placed {
                                let mut t = el;
                                t.children = vec![Node::Text(text.to_string())];
                                t.set_attr("xml:space", "preserve");
                                keep.push(Node::Element(t));
                                *placed = true;
                            }
                        }
                        Node::Element(el) if matches!(el.local(), "tab" | "br" | "cr" | "ptab") => {}
                        other => keep.push(other),
                    }
                }
                child.children = keep;
            } else if child.local() != "pPr" {
                visit(child, text, placed);
            }
        }
    }
    visit(p, text, &mut placed);
}

fn language_name(code: &str) -> &'static str {
    match code {
        "vi" => "tiếng Việt",
        "zh" => "tiếng Trung (giản thể)",
        "ja" => "tiếng Nhật",
        "ko" => "tiếng Hàn",
        "fr" => "tiếng Pháp",
        _ => "tiếng Anh",
    }
}

fn instruction(task: WordTask, language: &str) -> String {
    match task {
        WordTask::Proofread => "Sửa lỗi chính tả, dấu thanh, dấu câu, ngữ pháp, dùng từ cho từng phần tử. Giữ nguyên ý, số liệu, tên riêng, số hiệu; \
không viết lại câu đúng, không thêm bớt ý."
            .into(),
        WordTask::Formal => "Viết lại từng phần tử cho trang trọng, đúng văn phong hành chính Nghị định 30/2020/NĐ-CP. Giữ nguyên ý, số liệu, tên riêng, số hiệu.".into(),
        WordTask::Translate => format!(
            "Dịch từng phần tử sang {}. Giữ nguyên số liệu, tên riêng, số hiệu văn bản; tiêu đề vẫn là tiêu đề.",
            language_name(language)
        ),
    }
}

/// Số từ khác nhau giữa hai đoạn trên số từ gốc (để chặn AI "sửa lỗi" thành viết lại cả đoạn).
fn word_change_ratio(a: &str, b: &str) -> f64 {
    let x: Vec<&str> = a.split_whitespace().collect();
    let y: Vec<&str> = b.split_whitespace().collect();
    if x.is_empty() {
        return if y.is_empty() { 0.0 } else { 1.0 };
    }
    let mut prev: Vec<usize> = (0..=y.len()).collect();
    for (i, p) in x.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, q) in y.iter().enumerate() {
            cur.push((prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + usize::from(p != q)));
        }
        prev = cur;
    }
    prev[y.len()] as f64 / x.len() as f64
}

/// Lô đoạn liền nhau, mỗi lô tối đa `limit` ký tự.
fn batches(texts: &[String], limit: usize) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let (mut start, mut size) = (0, 0);
    for (i, t) in texts.iter().enumerate() {
        let len = t.chars().count();
        if i > start && size + len > limit {
            out.push(start..i);
            start = i;
            size = 0;
        }
        size += len;
    }
    if start < texts.len() {
        out.push(start..texts.len());
    }
    out
}

/// Chữ mới cho các đoạn (cùng thứ tự); đoạn AI trả không hợp lệ thì giữ nguyên.
fn rewrite(texts: &[String], task: WordTask, language: &str, lease: &Lease, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<Vec<String>> {
    let mut out: Vec<String> = texts.to_vec();
    let ranges = batches(texts, 1500);
    let total = ranges.len();
    let rule = instruction(task, language);
    for (b, range) in ranges.into_iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(OfficeError::Invalid("Đã dừng.".into()));
        }
        ctx.log_line(&format!("Đang xử lý đoạn {}–{} / {}…", range.start + 1, range.end, texts.len()));
        let input = &texts[range.clone()];
        let prompt = format!(
            "{rule}\n\nMỗi phần tử của mảng JSON sau là một đoạn văn. Trả về JSON {{\"lines\": [..]}} có đúng {} phần tử, cùng thứ tự, \
mỗi phần tử là đoạn tương ứng đã xử lý, không gộp, không tách đoạn.\n\n{}",
            input.len(),
            serde_json::to_string(input).unwrap_or_default()
        );
        let chars: usize = input.iter().map(|t| t.chars().count()).sum();
        let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: (chars as u32).saturating_mul(3).clamp(512, 6000), json: true };
        let lines: Vec<String> = engine::ask(lease, &ask, ctx.cancelled, &mut |_| {})
            .ok()
            .and_then(|r| serde_json::from_str::<Json>(&r).ok())
            .and_then(|v| v["lines"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()))
            .unwrap_or_default();
        if lines.len() != input.len() {
            tracing::warn!(want = input.len(), got = lines.len(), "AI trả sai số đoạn, giữ nguyên lô này");
            continue;
        }
        for (k, line) in lines.into_iter().enumerate() {
            let line = line.trim().to_string();
            let original = &texts[range.start + k];
            let ok = !line.is_empty() && (task != WordTask::Proofread || word_change_ratio(original, &line) <= 0.35);
            if ok && &line != original {
                token(&format!("• {line}\n"));
                out[range.start + k] = line;
            }
        }
        (ctx.progress)(b + 1, total);
    }
    Ok(out)
}

pub fn run(args: WordArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<WordReply> {
    if args.files.is_empty() {
        return Err(OfficeError::Invalid("Chọn tệp Word trước.".into()));
    }
    let pack = engine::require_assistant()?;
    ctx.log_line("Đang chuẩn bị trợ lý AI…");
    let lease = engine::acquire(pack, ctx.cancelled)?;
    let mut reports = Vec::new();
    let (mut changed_all, mut paragraphs_all) = (0, 0);
    for file in &args.files {
        let result = (|| -> Result<Vec<PathBuf>> {
            let mut pkg = Package::open(file)?;
            let main = word_main(&pkg)?;
            let mut doc = pkg.xml(&main)?;
            // Gom chữ các đoạn sửa được.
            let mut texts: Vec<String> = Vec::new();
            each_paragraph_mut(&mut doc.root, &mut |p| {
                let text = paragraph_text(p);
                if !text.trim().is_empty() && !untouchable(p) {
                    texts.push(text);
                }
            });
            if texts.is_empty() {
                return Err(OfficeError::Invalid("Tệp không có đoạn chữ nào để xử lý.".into()));
            }
            let new_texts = rewrite(&texts, args.task, &args.language, &lease, ctx, token)?;
            let changed = texts.iter().zip(&new_texts).filter(|(a, b)| a != b).count();
            paragraphs_all += texts.len();
            changed_all += changed;
            let mut index = 0;
            each_paragraph_mut(&mut doc.root, &mut |p| {
                let text = paragraph_text(p);
                if !text.trim().is_empty() && !untouchable(p) {
                    if new_texts[index] != texts[index] {
                        replace_paragraph_text(p, &new_texts[index]);
                    }
                    index += 1;
                }
            });
            pkg.set_xml(&main, &doc);
            let suffix = match args.task {
                WordTask::Proofread => "-da-sua".to_string(),
                WordTask::Formal => "-trang-trong".to_string(),
                WordTask::Translate => format!("-{}", if args.language.is_empty() { "en" } else { &args.language }),
            };
            let out = sibling(file, &suffix, "docx");
            pkg.save_to(&out)?;
            let mut written = vec![out.clone()];
            if args.task == WordTask::Proofread && changed > 0 {
                // Bản có theo dõi thay đổi: mở trong Word để chấp nhận/bỏ từng chỗ sửa.
                let tracked = sibling(file, "-theo-doi-sua", "docx");
                workbee_office::compare::export(
                    serde_json::from_value(serde_json::json!({
                        "a": file, "b": out, "out": tracked, "author": "Trợ lý Workbee",
                        "granularity": "word", "ignoreCase": false, "ignoreSpace": false
                    }))
                    .map_err(|e| OfficeError::Invalid(format!("Không dựng được bản theo dõi thay đổi: {e}")))?,
                    ctx,
                )?;
                written.push(tracked);
            }
            Ok(written)
        })();
        match result {
            Ok(outputs) => {
                for (i, out) in outputs.into_iter().enumerate() {
                    let message = match (args.task, i) {
                        (WordTask::Proofread, 0) => "Bản đã sửa xong, dùng được ngay",
                        (WordTask::Proofread, _) => "Bản có theo dõi thay đổi: mở bằng Word để chấp nhận hoặc bỏ từng chỗ sửa",
                        (WordTask::Formal, _) => "Bản viết lại trang trọng",
                        (WordTask::Translate, _) => "Bản dịch, giữ nguyên định dạng",
                    };
                    let report = FileReport { input: file.clone(), output: Some(out), ok: true, message: message.into() };
                    ctx.emit(&report);
                    reports.push(report);
                }
            }
            Err(OfficeError::Invalid(m)) if m == "Đã dừng." => return Err(OfficeError::Invalid(m)),
            Err(e) => {
                let report = FileReport { input: file.clone(), output: None, ok: false, message: e.to_string() };
                ctx.emit(&report);
                reports.push(report);
            }
        }
    }
    Ok(WordReply { reports, changed: changed_all, paragraphs: paragraphs_all })
}

#[cfg(test)]
mod tests {
    use super::*;
    use workbee_office::xml::Document;

    fn para(xml: &str) -> Element {
        let doc = Document::parse(xml.as_bytes(), "test.xml").unwrap();
        doc.root
    }

    #[test]
    fn replacement_keeps_first_run_format_and_drops_other_text() {
        let mut p = para(r#"<w:p xmlns:w="w"><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Kính gữi</w:t></w:r><w:r><w:tab/><w:t> các phòng</w:t></w:r></w:p>"#);
        replace_paragraph_text(&mut p, "Kính gửi các phòng");
        assert_eq!(paragraph_text(&p), "Kính gửi các phòng");
        let mut bold = false;
        p.walk(&mut |e| bold |= e.local() == "b");
        assert!(bold, "định dạng lần chạy đầu phải giữ");
        let mut jc = false;
        p.walk(&mut |e| jc |= e.local() == "jc");
        assert!(jc, "định dạng đoạn phải giữ");
    }

    #[test]
    fn fields_and_pictures_are_left_alone() {
        assert!(untouchable(&para(r#"<w:p xmlns:w="w"><w:r><w:fldChar w:fldCharType="begin"/></w:r></w:p>"#)));
        assert!(!untouchable(&para(r#"<w:p xmlns:w="w"><w:r><w:t>Chữ</w:t></w:r></w:p>"#)));
    }

    #[test]
    fn proofread_guard_measures_word_changes() {
        assert!(word_change_ratio("Kính gữi các phòng ban", "Kính gửi các phòng ban") <= 0.35);
        assert!(word_change_ratio("Đề nghị báo cáo trước 20/12", "Hoàn toàn khác hẳn nội dung câu này rồi") > 0.35);
    }

    #[test]
    fn batches_split_by_length() {
        let t: Vec<String> = [800, 800, 100].iter().map(|n| "a".repeat(*n)).collect();
        assert_eq!(batches(&t, 1500), vec![0..1, 1..3]);
    }
}
