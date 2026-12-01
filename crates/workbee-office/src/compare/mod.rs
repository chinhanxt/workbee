//! So sánh hai văn bản (DOCX, XLSX, TXT/MD, PDF) theo đoạn rồi theo từ, xuất bản so sánh có
//! Theo dõi thay đổi của Word, và đếm từ/ký tự.
//!
//! Công cụ: `compare_run`, `compare_export`, `count_run` (xem `tools::run_tool`).

pub mod diff;
mod export;
pub mod extract;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::tools::ToolContext;
use diff::Op;

pub use export::{export, ExportArgs, ExportReply};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Granularity {
    /// So theo từ (mặc định).
    #[default]
    Word,
    /// So theo từng ký tự (thấy được sửa dấu, sửa một chữ cái).
    Char,
}

/// Tuỳ chọn so khớp dùng chung cho xem và xuất.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MatchOptions {
    pub granularity: Granularity,
    /// Không phân biệt hoa/thường.
    pub ignore_case: bool,
    /// Bỏ qua khác biệt khoảng trắng (nhiều dấu cách, tab, đầu/cuối đoạn).
    pub ignore_space: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareArgs {
    pub a: PathBuf,
    pub b: PathBuf,
    #[serde(flatten)]
    pub options: MatchOptions,
}

/// Một mẩu chữ trong đoạn bị sửa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    /// `same`, `added` hoặc `removed`.
    pub kind: String,
    pub text: String,
}

/// Một khối kết quả. `same` có `count` là khối thu gọn nhiều đoạn giống nhau (không kèm chữ).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    /// `same`, `added`, `removed` hoặc `changed`.
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parts: Option<Vec<Part>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    /// Số đoạn chỉ có ở bản B.
    pub added: usize,
    /// Số đoạn chỉ có ở bản A.
    pub removed: usize,
    pub changed_paragraphs: usize,
    pub same: usize,
    pub words_added: usize,
    pub words_removed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareReply {
    pub stats: Stats,
    pub blocks: Vec<Block>,
}

/// Kết quả so khớp theo đoạn: chỉ số trỏ vào danh sách đoạn của A/B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParaOp {
    Same { a: usize, b: usize },
    Added { b: usize },
    Removed { a: usize },
    Changed { a: usize, b: usize, parts: Vec<Part> },
}

/// Ngưỡng giống nhau để coi một cặp xoá+chèn là "một đoạn bị sửa" thay vì hai đoạn khác hẳn.
const CHANGED_SIMILARITY: f64 = 0.4;
/// Số đoạn giống nhau giữ lại quanh chỗ khác khi thu gọn.
const CONTEXT: usize = 1;

/// Cắt đoạn thành token: cụm chữ/số (kể cả dấu tổ hợp), cụm khoảng trắng, hoặc một ký tự khác.
pub fn tokens(text: &str, granularity: Granularity) -> Vec<String> {
    if granularity == Granularity::Char {
        return text.chars().map(String::from).collect();
    }
    #[derive(PartialEq, Clone, Copy)]
    enum Class {
        Word,
        Space,
        Other,
    }
    let class = |c: char| {
        if c.is_alphanumeric() || ('\u{0300}'..='\u{036F}').contains(&c) {
            Class::Word
        } else if c.is_whitespace() {
            Class::Space
        } else {
            Class::Other
        }
    };
    let mut out: Vec<String> = Vec::new();
    let mut last: Option<Class> = None;
    for c in text.chars() {
        let k = class(c);
        match (last, out.last_mut()) {
            (Some(prev), Some(tok)) if prev == k && k != Class::Other => tok.push(c),
            _ => out.push(c.to_string()),
        }
        last = Some(k);
    }
    out
}

fn is_word_token(t: &str) -> bool {
    t.chars().any(char::is_alphanumeric)
}

fn token_key(t: &str, o: MatchOptions) -> String {
    if o.ignore_space && t.chars().all(char::is_whitespace) {
        return " ".into();
    }
    if o.ignore_case {
        t.to_lowercase()
    } else {
        t.to_string()
    }
}

/// Khoá so sánh cả đoạn theo tuỳ chọn.
fn paragraph_key(text: &str, o: MatchOptions) -> String {
    let mut s = if o.ignore_space {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        text.to_string()
    };
    if o.ignore_case {
        s = s.to_lowercase();
    }
    s
}

/// So khớp trong đoạn: các mẩu same/added/removed (gộp mẩu liền nhau cùng loại) và độ giống (0..1).
pub fn inline_parts(a: &str, b: &str, o: MatchOptions) -> (Vec<Part>, f64) {
    let ta = tokens(a, o.granularity);
    let tb = tokens(b, o.granularity);
    let ka: Vec<String> = ta.iter().map(|t| token_key(t, o)).collect();
    let kb: Vec<String> = tb.iter().map(|t| token_key(t, o)).collect();
    let mut parts: Vec<Part> = Vec::new();
    let mut push = |kind: &str, text: &str| match parts.last_mut() {
        Some(last) if last.kind == kind => last.text.push_str(text),
        _ => parts.push(Part {
            kind: kind.to_string(),
            text: text.to_string(),
        }),
    };
    let mut equal_words = 0usize;
    for op in diff::diff(&ka, &kb) {
        match op {
            Op::Equal(_, j) => {
                if is_word_token(&tb[j]) {
                    equal_words += 1;
                }
                push("same", &tb[j]);
            }
            Op::Delete(i) => push("removed", &ta[i]),
            Op::Insert(j) => push("added", &tb[j]),
        }
    }
    let parts = tidy_parts(parts);
    let words_a = ta.iter().filter(|t| is_word_token(t)).count();
    let words_b = tb.iter().filter(|t| is_word_token(t)).count();
    let similarity = if words_a + words_b == 0 {
        if paragraph_key(a, o) == paragraph_key(b, o) { 1.0 } else { 0.0 }
    } else {
        (2 * equal_words) as f64 / (words_a + words_b) as f64
    };
    (parts, similarity)
}

/// Mẩu giống nhau ngắn hơn hoặc bằng chừng này ký tự, kẹp giữa hai chỗ sửa, được gộp vào chỗ sửa.
const TINY_SAME: usize = 2;

/// Dọn kết quả cho dễ đọc: mẩu giống nhau rất ngắn (dấu chấm, dấu cách) kẹp giữa hai chỗ sửa được gộp
/// vào chỗ sửa; mỗi vùng sửa liền nhau ghi "bớt" trước rồi "thêm" sau. Ví dụ "1.800" → "2.340" thành
/// bớt "1.800", thêm "2.340" thay vì "1" "2" "." "800" "340" xen kẽ.
fn tidy_parts(parts: Vec<Part>) -> Vec<Part> {
    let is_change = |p: Option<&Part>| p.is_some_and(|p| p.kind != "same");
    let mut out: Vec<Part> = Vec::new();
    let mut removed = String::new();
    let mut added = String::new();
    let flush = |out: &mut Vec<Part>, removed: &mut String, added: &mut String| {
        if !removed.is_empty() {
            out.push(Part { kind: "removed".into(), text: std::mem::take(removed) });
        }
        if !added.is_empty() {
            out.push(Part { kind: "added".into(), text: std::mem::take(added) });
        }
    };
    for (i, part) in parts.iter().enumerate() {
        match part.kind.as_str() {
            "removed" => removed.push_str(&part.text),
            "added" => added.push_str(&part.text),
            _ => {
                let tiny = part.text.chars().count() <= TINY_SAME;
                let inside = (!removed.is_empty() || !added.is_empty()) && is_change(parts.get(i + 1));
                if tiny && inside {
                    removed.push_str(&part.text);
                    added.push_str(&part.text);
                } else {
                    flush(&mut out, &mut removed, &mut added);
                    out.push(part.clone());
                }
            }
        }
    }
    flush(&mut out, &mut removed, &mut added);
    out
}

/// So khớp hai danh sách đoạn: giống nhau, thêm, bớt, và cặp xoá+chèn đủ giống thành "sửa".
pub fn paragraph_ops(a: &[String], b: &[String], o: MatchOptions) -> Vec<ParaOp> {
    let ka: Vec<String> = a.iter().map(|p| paragraph_key(p, o)).collect();
    let kb: Vec<String> = b.iter().map(|p| paragraph_key(p, o)).collect();
    let ops = diff::diff(&ka, &kb);
    let mut out = Vec::new();
    let mut i = 0;
    while i < ops.len() {
        match ops[i] {
            Op::Equal(x, y) => {
                out.push(ParaOp::Same { a: x, b: y });
                i += 1;
            }
            _ => {
                // Một cụm xoá/chèn liền nhau: ghép cặp theo thứ tự nếu đủ giống.
                let mut dels = Vec::new();
                let mut ins = Vec::new();
                while i < ops.len() && !matches!(ops[i], Op::Equal(..)) {
                    match ops[i] {
                        Op::Delete(x) => dels.push(x),
                        Op::Insert(y) => ins.push(y),
                        Op::Equal(..) => unreachable!(),
                    }
                    i += 1;
                }
                pair_up(&dels, &ins, a, b, o, &mut out);
            }
        }
    }
    out
}

fn pair_up(dels: &[usize], ins: &[usize], a: &[String], b: &[String], o: MatchOptions, out: &mut Vec<ParaOp>) {
    let mut j = 0;
    for &x in dels {
        // WHY nhìn trước 3 đoạn: một đoạn bị sửa thường đi kèm vài đoạn mới chèn ngay trước nó.
        let found = (j..ins.len().min(j + 3)).find_map(|jj| {
            let (parts, sim) = inline_parts(&a[x], &b[ins[jj]], o);
            (sim >= CHANGED_SIMILARITY).then_some((jj, parts))
        });
        match found {
            Some((jj, parts)) => {
                for &y in &ins[j..jj] {
                    out.push(ParaOp::Added { b: y });
                }
                out.push(ParaOp::Changed { a: x, b: ins[jj], parts });
                j = jj + 1;
            }
            None => out.push(ParaOp::Removed { a: x }),
        }
    }
    for &y in &ins[j..] {
        out.push(ParaOp::Added { b: y });
    }
}

fn count_words(text: &str) -> usize {
    tokens(text, Granularity::Word).iter().filter(|t| is_word_token(t)).count()
}

/// Thống kê và danh sách khối (thu gọn đoạn giống nhau dài).
pub fn summarize(ops: &[ParaOp], a: &[String], b: &[String]) -> CompareReply {
    let mut stats = Stats::default();
    let mut blocks: Vec<Block> = Vec::new();
    for op in ops {
        let block = match op {
            ParaOp::Same { b: y, .. } => {
                stats.same += 1;
                Block { kind: "same".into(), a: None, b: Some(b[*y].clone()), parts: None, count: None }
            }
            ParaOp::Added { b: y } => {
                stats.added += 1;
                stats.words_added += count_words(&b[*y]);
                Block { kind: "added".into(), a: None, b: Some(b[*y].clone()), parts: None, count: None }
            }
            ParaOp::Removed { a: x } => {
                stats.removed += 1;
                stats.words_removed += count_words(&a[*x]);
                Block { kind: "removed".into(), a: Some(a[*x].clone()), b: None, parts: None, count: None }
            }
            ParaOp::Changed { a: x, b: y, parts } => {
                stats.changed_paragraphs += 1;
                for p in parts {
                    match p.kind.as_str() {
                        "added" => stats.words_added += count_words(&p.text),
                        "removed" => stats.words_removed += count_words(&p.text),
                        _ => {}
                    }
                }
                Block {
                    kind: "changed".into(),
                    a: Some(a[*x].clone()),
                    b: Some(b[*y].clone()),
                    parts: Some(parts.clone()),
                    count: None,
                }
            }
        };
        blocks.push(block);
    }
    CompareReply { stats, blocks: collapse(blocks) }
}

/// Thay mỗi dãy dài đoạn giống nhau bằng một khối `same` có `count`, giữ `CONTEXT` đoạn hai đầu.
/// Số ký tự tối đa của chữ kèm theo một khối "giống nhau" đã thu gọn.
const HIDDEN_TEXT_LIMIT: usize = 20_000;

fn collapse(blocks: Vec<Block>) -> Vec<Block> {
    let mut out = Vec::with_capacity(blocks.len());
    let mut run: Vec<Block> = Vec::new();
    let flush = |run: &mut Vec<Block>, out: &mut Vec<Block>, at_start: bool, at_end: bool| {
        let head = if at_start { 0 } else { CONTEXT };
        let tail = if at_end { 0 } else { CONTEXT };
        if run.len() > head + tail + 1 {
            let hidden = run.len() - head - tail;
            let mut rest = run.split_off(head);
            out.append(run);
            let tail_blocks = rest.split_off(rest.len() - tail);
            // WHY kèm chữ: giao diện cho bấm mở khối thu gọn; giới hạn độ dài để kết quả không phình với tài liệu dài.
            let mut text = String::new();
            for block in &rest {
                if let Some(line) = block.b.as_deref().or(block.a.as_deref()) {
                    if text.len() + line.len() > HIDDEN_TEXT_LIMIT {
                        text.push_str("\n…");
                        break;
                    }
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(line);
                }
            }
            out.push(Block { kind: "same".into(), a: None, b: Some(text), parts: None, count: Some(hidden) });
            out.extend(tail_blocks);
        } else {
            out.append(run);
        }
    };
    let mut seen_change = false;
    for block in blocks {
        if block.kind == "same" {
            run.push(block);
        } else {
            flush(&mut run, &mut out, !seen_change, false);
            seen_change = true;
            out.push(block);
        }
    }
    flush(&mut run, &mut out, !seen_change, true);
    out
}

/// `compare_run`: đọc hai file và so sánh.
pub fn run(args: CompareArgs, ctx: &mut ToolContext<'_>) -> Result<CompareReply> {
    (ctx.progress)(0, 2);
    let a = extract::paragraphs(&args.a)?;
    (ctx.progress)(1, 2);
    let b = extract::paragraphs(&args.b)?;
    let ops = paragraph_ops(&a, &b, args.options);
    (ctx.progress)(2, 2);
    Ok(summarize(&ops, &a, &b))
}

// ---------------------------------------------------------------- đếm

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountArgs {
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub words: usize,
    pub chars: usize,
    pub chars_no_spaces: usize,
    pub paragraphs: usize,
    pub lines: usize,
    /// Số trang Word ghi lúc lưu lần cuối (`docProps/app.xml`); `None` với loại file khác.
    pub pages: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountItem {
    pub path: PathBuf,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(flatten)]
    pub counts: Counts,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountReply {
    pub items: Vec<CountItem>,
    pub total: Counts,
}

/// Đếm trên danh sách đoạn: dòng = đoạn + số lần xuống dòng thủ công.
pub fn count_paragraphs(paragraphs: &[String]) -> Counts {
    let mut c = Counts::default();
    for p in paragraphs {
        if p.trim().is_empty() {
            continue;
        }
        c.paragraphs += 1;
        c.lines += 1 + p.matches('\n').count();
        c.words += count_words(p);
        c.chars += p.chars().filter(|ch| *ch != '\n').count();
        c.chars_no_spaces += p.chars().filter(|ch| !ch.is_whitespace()).count();
    }
    c
}

fn count_file(path: &Path) -> Result<(Counts, Option<String>)> {
    use extract::SourceKind;
    match extract::source_kind(path)? {
        SourceKind::Word => {
            let pkg = crate::package::Package::open(path)?;
            let mut counts = count_paragraphs(&extract::word_body_all(&pkg)?);
            counts.pages = pkg
                .xml_opt("docProps/app.xml")?
                .and_then(|app| app.root.child("Pages").and_then(|p| p.text().trim().parse().ok()));
            let note = counts
                .pages
                .map(|_| "Số trang là số Word ghi lúc lưu file lần cuối.".to_string());
            Ok((counts, note))
        }
        SourceKind::Excel => {
            let pkg = crate::package::Package::open(path)?;
            let cells: Vec<String> = extract::excel_cells(&pkg)?
                .into_iter()
                .map(|line| line.split_once(": ").map_or(line.clone(), |(_, v)| v.to_string()))
                .collect();
            Ok((count_paragraphs(&cells), Some("Đếm theo ô có giá trị; mỗi ô là một đoạn.".into())))
        }
        SourceKind::Text => {
            let text = extract::read_text_file(path)?;
            let lines: Vec<String> = text.lines().map(str::to_string).collect();
            let mut counts = count_paragraphs(&lines);
            counts.lines = lines.len();
            Ok((counts, None))
        }
        SourceKind::Pdf => {
            let paragraphs = extract::paragraphs(path)?;
            Ok((count_paragraphs(&paragraphs), Some("Chữ PDF lấy bằng pdftotext.".into())))
        }
    }
}

/// `count_run`: đếm cho từng file và tổng.
pub fn count(args: CountArgs, ctx: &mut ToolContext<'_>) -> Result<CountReply> {
    let mut items = Vec::new();
    let mut total = Counts::default();
    let n = args.paths.len();
    for (index, path) in args.paths.into_iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        (ctx.progress)(index, n);
        match count_file(&path) {
            Ok((counts, note)) => {
                total.words += counts.words;
                total.chars += counts.chars;
                total.chars_no_spaces += counts.chars_no_spaces;
                total.paragraphs += counts.paragraphs;
                total.lines += counts.lines;
                if let Some(p) = counts.pages {
                    total.pages = Some(total.pages.unwrap_or(0) + p);
                }
                items.push(CountItem { path, ok: true, error: None, counts, note });
            }
            Err(error) => items.push(CountItem {
                path,
                ok: false,
                error: Some(error.to_string()),
                counts: Counts::default(),
                note: None,
            }),
        }
    }
    (ctx.progress)(n, n);
    Ok(CountReply { items, total })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn tokens_keep_vietnamese_words_whole() {
        assert_eq!(tokens("Cộng hoà, xã", Granularity::Word), ["Cộng", " ", "hoà", ",", " ", "xã"]);
        // Dấu tổ hợp (NFD) dính vào chữ.
        assert_eq!(tokens("a\u{0301}b c", Granularity::Word), ["a\u{0301}b", " ", "c"]);
    }

    #[test]
    fn paragraph_level_ops_pair_similar_edits() {
        let a = s(&["Điều 1. Phạm vi", "Văn bản này quy định về lương", "Đoạn bỏ đi"]);
        let b = s(&["Điều 1. Phạm vi", "Đoạn mới thêm hẳn", "Văn bản này quy định về tiền lương"]);
        let ops = paragraph_ops(&a, &b, MatchOptions::default());
        assert!(matches!(ops[0], ParaOp::Same { a: 0, b: 0 }));
        assert!(ops.iter().any(|o| matches!(o, ParaOp::Added { b: 1 })));
        assert!(ops.iter().any(|o| matches!(o, ParaOp::Changed { a: 1, b: 2, .. })));
        assert!(ops.iter().any(|o| matches!(o, ParaOp::Removed { a: 2 })));
        let reply = summarize(&ops, &a, &b);
        assert_eq!(reply.stats.added, 1);
        assert_eq!(reply.stats.removed, 1);
        assert_eq!(reply.stats.changed_paragraphs, 1);
        assert_eq!(reply.stats.words_added, 4 + 1);
    }

    #[test]
    fn inline_parts_mark_word_changes() {
        let (parts, sim) = inline_parts("lương cơ sở 1.800.000 đồng", "lương cơ sở 2.340.000 đồng", MatchOptions::default());
        let added: String = parts.iter().filter(|p| p.kind == "added").map(|p| p.text.as_str()).collect();
        let removed: String = parts.iter().filter(|p| p.kind == "removed").map(|p| p.text.as_str()).collect();
        assert_eq!(added, "2.340");
        assert_eq!(removed, "1.800");
        let kinds: Vec<&str> = parts.iter().map(|p| p.kind.as_str()).collect();
        assert_eq!(kinds, ["same", "removed", "added", "same"]);
        assert!(sim > 0.5);
    }

    #[test]
    fn ignore_options_hide_cosmetic_differences() {
        let o = MatchOptions { ignore_case: true, ignore_space: true, ..Default::default() };
        let ops = paragraph_ops(&s(&["Cộng  hoà xã hội "]), &s(&["cộng hoà XÃ hội"]), o);
        assert_eq!(ops, vec![ParaOp::Same { a: 0, b: 0 }]);
    }

    #[test]
    fn char_granularity_sees_accent_edits() {
        let o = MatchOptions { granularity: Granularity::Char, ..Default::default() };
        let (parts, _) = inline_parts("hoà", "hòa", o);
        assert!(parts.iter().any(|p| p.kind == "removed"));
        assert!(parts.iter().filter(|p| p.kind == "same").count() >= 1);
    }

    #[test]
    fn long_same_runs_collapse_with_context() {
        let a: Vec<String> = (0..20).map(|i| format!("đoạn {i}")).collect();
        let mut b = a.clone();
        b[10] = "đoạn mười đã sửa hẳn hoi".into();
        let ops = paragraph_ops(&a, &b, MatchOptions::default());
        let reply = summarize(&ops, &a, &b);
        let kinds: Vec<(&str, Option<usize>)> = reply.blocks.iter().map(|b| (b.kind.as_str(), b.count)).collect();
        // 10 đoạn giống ở đầu: thu 9, giữ 1 sát chỗ khác; đoạn sửa quá nhiều thành bớt + thêm;
        // 9 đoạn giống ở cuối: giữ 1 sát chỗ khác, thu 8.
        assert_eq!(
            kinds,
            [("same", Some(9)), ("same", None), ("removed", None), ("added", None), ("same", None), ("same", Some(8))]
        );
    }

    #[test]
    fn counts_words_and_chars() {
        let c = count_paragraphs(&s(&["Cộng hoà xã hội", "", "chủ nghĩa\nViệt Nam"]));
        assert_eq!(c.words, 8);
        assert_eq!(c.paragraphs, 2);
        assert_eq!(c.lines, 3);
        assert_eq!(c.chars_no_spaces, "Cộnghoàxãhộichủnghĩa".chars().count() + "ViệtNam".chars().count());
    }
}
