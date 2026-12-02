//! Đọc giấy tờ bằng mắt AI: ảnh chụp/PDF scan → Word (giữ đề mục, đoạn, bảng), Excel (bảng), Markdown/TXT;
//! và trích trường từ hoá đơn, danh thiếp, ảnh bảng → một bảng Excel.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use workbee_office::error::{OfficeError, Result};
use workbee_office::excel_tools::model::Value;
use workbee_office::excel_tools::writer::{build_workbook, NewSheet};
use workbee_office::output::atomic_write;
use workbee_office::pdf::doc::{sibling, unique_path};
use workbee_office::task::FileReport;
use workbee_office::tools::ToolContext;

use crate::engine::{self, Ask, Lease};
use crate::media;
use crate::text::TRANSCRIBE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadOutput {
    Docx,
    Xlsx,
    Md,
    Txt,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadArgs {
    pub files: Vec<PathBuf>,
    pub output: ReadOutput,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadReply {
    pub reports: Vec<FileReport>,
    pub pages: usize,
}

/// Chép mọi trang của một tệp thành Markdown (token đổ dần ra giao diện).
fn transcribe(file: &Path, lease: &Lease, ctx: &mut ToolContext<'_>, page_no: &mut usize, total: usize, token: &mut dyn FnMut(&str)) -> Result<String> {
    let pages = media::page_count(file)?;
    let mut markdown = String::new();
    for index in 0..pages {
        if (ctx.cancelled)() {
            return Err(OfficeError::Invalid("Đã dừng.".into()));
        }
        ctx.log_line(&format!(
            "Đang đọc {} (trang {}/{pages})…",
            file.file_name().unwrap_or_default().to_string_lossy(),
            index + 1
        ));
        let image = media::page_image(file, index)?;
        let ask = Ask { system: None, prompt: TRANSCRIBE, images: std::slice::from_ref(&image), max_tokens: 6000, json: false };
        if index > 0 {
            token("\n\n");
        }
        let page = engine::ask(lease, &ask, ctx.cancelled, token)?;
        if index > 0 {
            markdown.push_str("\n\n");
        }
        markdown.push_str(strip_fence(&page));
        *page_no += 1;
        (ctx.progress)(*page_no, total);
    }
    Ok(markdown)
}

/// Model đôi khi bọc kết quả trong ```markdown … ```; gỡ ra.
fn strip_fence(text: &str) -> &str {
    let t = text.trim();
    let t = t.strip_prefix("```markdown").or_else(|| t.strip_prefix("```md")).or_else(|| t.strip_prefix("```")).unwrap_or(t);
    t.strip_suffix("```").unwrap_or(t).trim()
}

pub fn read(args: ReadArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<ReadReply> {
    if args.files.is_empty() {
        return Err(OfficeError::Invalid("Chọn ảnh hoặc PDF scan trước.".into()));
    }
    let pack = engine::require_assistant()?;
    let total: usize = args.files.iter().map(|f| media::page_count(f).unwrap_or(1)).sum();
    ctx.log_line("Đang chuẩn bị trợ lý AI…");
    let lease = engine::acquire(pack, ctx.cancelled)?;
    let mut reports = Vec::new();
    let mut done = 0usize;
    for file in &args.files {
        let result = transcribe(file, &lease, ctx, &mut done, total, token).and_then(|md| write_read_output(file, &md, args.output));
        let report = match result {
            Ok(path) => FileReport { input: file.clone(), output: Some(path), ok: true, message: "Đã đọc bằng AI".into() },
            Err(OfficeError::Invalid(m)) if m == "Đã dừng." => return Err(OfficeError::Invalid(m)),
            Err(e) => FileReport { input: file.clone(), output: None, ok: false, message: e.to_string() },
        };
        ctx.emit(&report);
        reports.push(report);
    }
    Ok(ReadReply { reports, pages: done })
}

fn write_read_output(file: &Path, markdown: &str, output: ReadOutput) -> Result<PathBuf> {
    let (ext, bytes) = match output {
        ReadOutput::Md => ("md", markdown.as_bytes().to_vec()),
        ReadOutput::Txt => ("txt", workbee_core::ops::markdown::markdown_to_plain(markdown).into_bytes()),
        ReadOutput::Docx => ("docx", markdown_to_docx(markdown)?),
        ReadOutput::Xlsx => {
            let mut tables = markdown_tables(markdown);
            if tables.is_empty() {
                // Không có bảng: mỗi dòng chữ một ô, để vẫn có tệp dùng được.
                tables.push(
                    workbee_core::ops::markdown::markdown_to_plain(markdown)
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .map(|l| vec![l.trim().to_string()])
                        .collect(),
                );
            }
            let sheets: Vec<NewSheet> = tables
                .into_iter()
                .enumerate()
                .map(|(i, rows)| sheet(&format!("Bảng {}", i + 1), rows))
                .collect();
            ("xlsx", build_workbook(&sheets)?)
        }
    };
    let out = sibling(file, "-ai", ext);
    atomic_write(&out, &bytes)?;
    Ok(out)
}

pub fn markdown_to_docx(markdown: &str) -> Result<Vec<u8>> {
    let doc = workbee_core::ops::markdown::read(markdown, None);
    let mut out = Cursor::new(Vec::new());
    workbee_core::ops::docx::write(&doc, &mut out).map_err(|e| OfficeError::Invalid(e.to_string()))?;
    Ok(out.into_inner())
}

/// Các bảng Markdown trong văn bản (bỏ dòng kẻ `---`).
pub fn markdown_tables(markdown: &str) -> Vec<Vec<Vec<String>>> {
    let mut tables = Vec::new();
    let mut current: Vec<Vec<String>> = Vec::new();
    for line in markdown.lines() {
        let t = line.trim();
        if t.starts_with('|') {
            let cells: Vec<String> = t.trim_matches('|').split('|').map(|c| c.trim().replace("<br>", "\n")).collect();
            let separator = cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')));
            if !separator {
                current.push(cells);
            }
        } else if !current.is_empty() {
            tables.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tables.push(current);
    }
    tables
}

/// Ô Excel: số kiểu Việt Nam (1.234.567 / 12,5) thành số để cộng được, còn lại giữ chữ.
pub fn cell(text: &str) -> Value {
    let t = text.trim();
    if t.is_empty() {
        return Value::Empty;
    }
    // Mã số thuế, số điện thoại, số hoá đơn bắt đầu bằng 0: giữ chữ để không mất số 0.
    if t.starts_with('0') && t.len() > 1 && !t.starts_with("0,") {
        return Value::Text(t.to_string());
    }
    let vn = t.replace('.', "").replace(',', ".");
    let grouped = t.contains('.') && t.split('.').skip(1).all(|g| g.len() == 3 && g.chars().all(|c| c.is_ascii_digit()));
    if (grouped || !t.contains('.')) && !vn.is_empty() && vn.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-') {
        if let Ok(n) = vn.parse::<f64>() {
            return Value::Number(n);
        }
    }
    Value::Text(t.to_string())
}

fn sheet(name: &str, rows: Vec<Vec<String>>) -> NewSheet {
    NewSheet {
        name: name.to_string(),
        rows: rows.iter().map(|r| r.iter().map(|c| cell(c)).collect()).collect(),
        widths: Vec::new(),
        merges: Vec::new(),
        bold_rows: vec![1],
        freeze_header: true,
    }
}

// ------------------------------------------------------------------ trích trường

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractKind {
    Invoice,
    Contact,
    IdCard,
    Table,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractArgs {
    pub files: Vec<PathBuf>,
    pub kind: ExtractKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractReply {
    pub output: PathBuf,
    pub rows: usize,
    pub failed: Vec<String>,
}

/// (khoá JSON, tiêu đề cột) theo loại giấy tờ.
fn fields(kind: ExtractKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        ExtractKind::Invoice => &[
            ("ky_hieu", "Ký hiệu"),
            ("so", "Số hoá đơn"),
            ("ngay", "Ngày"),
            ("ben_ban", "Đơn vị bán"),
            ("mst_ban", "MST bên bán"),
            ("ben_mua", "Đơn vị mua"),
            ("mst_mua", "MST bên mua"),
            ("hang_hoa", "Hàng hoá, dịch vụ"),
            ("tien_hang", "Tiền hàng"),
            ("thue_suat", "Thuế suất"),
            ("tien_thue", "Tiền thuế"),
            ("tong", "Tổng thanh toán"),
        ],
        ExtractKind::Contact => &[
            ("ho_ten", "Họ và tên"),
            ("chuc_vu", "Chức vụ"),
            ("don_vi", "Đơn vị"),
            ("dien_thoai", "Điện thoại"),
            ("email", "Email"),
            ("dia_chi", "Địa chỉ"),
            ("website", "Website"),
        ],
        ExtractKind::IdCard => &[
            ("so", "Số định danh"),
            ("ho_ten", "Họ và tên"),
            ("ngay_sinh", "Ngày sinh"),
            ("gioi_tinh", "Giới tính"),
            ("quoc_tich", "Quốc tịch"),
            ("que_quan", "Quê quán / Nơi đăng ký khai sinh"),
            ("noi_thuong_tru", "Nơi thường trú / Nơi cư trú"),
            ("ngay_cap", "Ngày cấp"),
            ("co_gia_tri_den", "Có giá trị đến"),
        ],
        ExtractKind::Table => &[],
    }
}

fn extract_prompt(kind: ExtractKind) -> String {
    let keys: Vec<String> = fields(kind).iter().map(|(k, label)| format!("\"{k}\": {label}")).collect();
    let what = match kind {
        ExtractKind::Invoice => "hoá đơn/chứng từ",
        ExtractKind::Contact => "danh thiếp/thông tin liên hệ",
        ExtractKind::IdCard => "căn cước công dân / thẻ căn cước Việt Nam (mặt trước hoặc mặt sau)",
        ExtractKind::Table => "",
    };
    format!(
        "Đọc {what} trong ảnh và trả về đúng một đối tượng JSON với các khoá: {{{}}}. \
Ngày viết dd/mm/yyyy. Tiền chỉ ghi chữ số, không dấu chấm phân cách. Hàng hoá nhiều dòng thì nối bằng \"; \". \
Thông tin không có trong ảnh thì để chuỗi rỗng. Không bịa.{}",
        keys.join(", "),
        if kind == ExtractKind::IdCard {
            " Chép đúng từng chữ và dấu thanh như in trên thẻ (tên riêng, địa danh không sửa). Mặt trước thẻ thường không có \
ngày cấp: chỉ ghi ngày cấp khi nhìn thấy dòng ngày cấp trên ảnh, không suy ra từ ngày khác."
        } else {
            ""
        }
    )
}

pub fn extract(args: ExtractArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<ExtractReply> {
    if args.files.is_empty() {
        return Err(OfficeError::Invalid("Chọn ảnh hoặc PDF trước.".into()));
    }
    let pack = engine::require_assistant()?;
    ctx.log_line("Đang chuẩn bị trợ lý AI…");
    let lease = engine::acquire(pack, ctx.cancelled)?;
    let first = &args.files[0];
    let dir = first.parent().unwrap_or_else(|| Path::new("."));
    if args.kind == ExtractKind::Table {
        // Bảng: mỗi ảnh một sheet, giữ đúng hàng cột.
        let mut sheets = Vec::new();
        let mut failed = Vec::new();
        let total: usize = args.files.iter().map(|f| media::page_count(f).unwrap_or(1)).sum();
        let mut done = 0;
        for file in &args.files {
            let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            match transcribe(file, &lease, ctx, &mut done, total, token) {
                Ok(md) => {
                    for (i, rows) in markdown_tables(&md).into_iter().enumerate() {
                        let title = if i == 0 { name.clone() } else { format!("{name} ({})", i + 1) };
                        let taken: Vec<String> = sheets.iter().map(|s: &NewSheet| s.name.clone()).collect();
                        sheets.push(sheet(&workbee_office::excel_tools::writer::sheet_name(&title, &taken), rows));
                    }
                }
                Err(OfficeError::Invalid(m)) if m == "Đã dừng." => return Err(OfficeError::Invalid(m)),
                Err(e) => failed.push(format!("{name}: {e}")),
            }
        }
        if sheets.is_empty() {
            return Err(OfficeError::Invalid("Không thấy bảng nào trong ảnh đã chọn.".into()));
        }
        let rows = sheets.iter().map(|s| s.rows.len().saturating_sub(1)).sum();
        let out = unique_path(dir, "bang-tu-anh", "xlsx");
        atomic_write(&out, &build_workbook(&sheets)?)?;
        return Ok(ExtractReply { output: out, rows, failed });
    }
    let columns = fields(args.kind);
    let mut header: Vec<String> = vec!["Tệp".into()];
    header.extend(columns.iter().map(|(_, label)| label.to_string()));
    let mut rows = vec![header];
    let mut failed = Vec::new();
    let prompt = extract_prompt(args.kind);
    let total = args.files.len();
    for (i, file) in args.files.iter().enumerate() {
        if (ctx.cancelled)() {
            return Err(OfficeError::Invalid("Đã dừng.".into()));
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        ctx.log_line(&format!("Đang đọc {name} ({}/{total})…", i + 1));
        let result = media::page_image(file, 0).and_then(|image| {
            let ask = Ask { system: None, prompt: &prompt, images: std::slice::from_ref(&image), max_tokens: 1200, json: true };
            engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})
        });
        match result.and_then(|reply| serde_json::from_str::<Json>(&reply).map_err(|_| OfficeError::Invalid("AI trả kết quả sai định dạng".into()))) {
            Ok(data) => {
                let mut row = vec![name.clone()];
                row.extend(columns.iter().map(|(key, _)| match &data[*key] {
                    Json::String(s) => s.trim().to_string(),
                    Json::Null => String::new(),
                    other => other.to_string(),
                }));
                token(&format!("{}\n", row.join(" · ")));
                rows.push(row);
            }
            Err(e) => failed.push(format!("{name}: {e}")),
        }
        (ctx.progress)(i + 1, total);
    }
    let title = match args.kind {
        ExtractKind::Invoice => "bang-ke-hoa-don",
        ExtractKind::IdCard => "danh-sach-can-cuoc",
        _ => "danh-ba",
    };
    let count = rows.len() - 1;
    let sheet_name = match args.kind {
        ExtractKind::Invoice => "Hoá đơn",
        ExtractKind::IdCard => "Căn cước",
        _ => "Danh bạ",
    };
    let out = unique_path(dir, title, "xlsx");
    atomic_write(&out, &build_workbook(&[sheet(sheet_name, rows)])?)?;
    Ok(ExtractReply { output: out, rows: count, failed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_markdown_tables_without_separator_rows() {
        let md = "Tiêu đề\n\n| STT | Họ tên |\n|---|:---:|\n| 1 | An |\n| 2 | Bình |\n\nHết\n| a | b |\n";
        let tables = markdown_tables(md);
        assert_eq!(tables.len(), 2);
        assert_eq!(tables[0], vec![vec!["STT", "Họ tên"], vec!["1", "An"], vec!["2", "Bình"]]);
    }

    #[test]
    fn vietnamese_numbers_become_numbers_but_codes_stay_text() {
        assert_eq!(cell("18.500.000"), Value::Number(18_500_000.0));
        assert_eq!(cell("12,5"), Value::Number(12.5));
        assert_eq!(cell("0109876543"), Value::Text("0109876543".into()));
        assert_eq!(cell("12/03/1990"), Value::Text("12/03/1990".into()));
        assert_eq!(cell("1.5"), Value::Text("1.5".into()));
        assert_eq!(cell(""), Value::Empty);
    }

    #[test]
    fn strips_code_fence_around_markdown() {
        assert_eq!(strip_fence("```markdown\n# A\n```"), "# A");
        assert_eq!(strip_fence("# B"), "# B");
    }

    #[test]
    fn markdown_becomes_a_real_docx() {
        let bytes = markdown_to_docx("# Công văn\n\n| A | B |\n|---|---|\n| 1 | 2 |\n").unwrap();
        assert_eq!(&bytes[..2], b"PK");
    }
}
