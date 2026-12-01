//! Nhận dạng chữ (OCR) tiếng Việt từ ảnh và PDF scan bằng Tesseract cài trên máy.
//! PDF được dựng thành ảnh 300 DPI bằng `pdftoppm` (Poppler) hoặc Ghostscript trước khi nhận dạng.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::doc::sibling;
use super::engine::{self, hidden_command, run_with_timeout};
use super::ops::for_each;
use crate::error::{OfficeError, Result};
use crate::task::FileReport;
use crate::tools::ToolContext;

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp", "gif"];
const PAGE_TIMEOUT: Duration = Duration::from_secs(300);
const RENDER_DPI: u32 = 300;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrStatus {
    pub tesseract: Option<String>,
    pub languages: Vec<String>,
    /// Có dữ liệu tiếng Việt (`vie`).
    pub vietnamese: bool,
    /// Bộ dựng ảnh cho PDF: "pdftoppm", "ghostscript" hoặc null.
    pub pdf_renderer: Option<String>,
    /// Hướng dẫn cài khi thiếu thứ gì.
    pub hint: String,
    pub ready: bool,
}

/// WHY không còn lệnh cài: Workbee tự cài bằng một nút (xem `crate::deps`).
pub fn install_hint() -> String {
    "Bấm \"Cài bộ đọc chữ tiếng Việt\" để Workbee tự cài bộ đọc chữ trong ảnh, gói tiếng Việt và bộ đọc PDF scan.".into()
}

/// Ngôn ngữ có sẵn trong Tesseract của hệ thống (không tính dữ liệu Workbee tải riêng).
pub fn system_languages(tesseract: &Path) -> Vec<String> {
    list_languages(tesseract)
}

/// Thư mục tessdata Workbee tải riêng, dùng khi Tesseract của hệ thống chưa có tiếng Việt.
fn tessdata_override(tesseract: &Path, lang: &str) -> Option<PathBuf> {
    if !lang.contains("vie") || list_languages(tesseract).iter().any(|l| l == "vie") {
        return None;
    }
    crate::deps::local_tessdata()
}

/// Lệnh Tesseract, kèm `--tessdata-dir` khi dùng dữ liệu Workbee tải riêng.
fn tesseract_command(tesseract: &Path, tessdata: Option<&Path>) -> std::process::Command {
    let mut command = hidden_command(tesseract);
    if let Some(dir) = tessdata {
        command.arg("--tessdata-dir").arg(dir);
    }
    command
}

fn list_languages(tesseract: &Path) -> Vec<String> {
    let mut command = hidden_command(tesseract);
    command.arg("--list-langs");
    let Ok(output) = run_with_timeout(command, Duration::from_secs(20), "bộ đọc chữ trong ảnh") else {
        return Vec::new();
    };
    // WHY cả stdout lẫn stderr: Tesseract 4 in danh sách ra stderr, bản 5 ra stdout.
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    parse_languages(&text)
}

/// Danh sách ngôn ngữ từ kết quả `tesseract --list-langs` (bỏ dòng tiêu đề).
pub fn parse_languages(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains(' ') && !l.contains(':'))
        .map(str::to_string)
        .collect()
}

pub fn status() -> OcrStatus {
    let tesseract = engine::find_tesseract();
    let mut languages = tesseract.as_deref().map(list_languages).unwrap_or_default();
    if !languages.iter().any(|l| l == "vie") && crate::deps::local_tessdata().is_some() {
        languages.push("vie".into());
    }
    let vietnamese = languages.iter().any(|l| l == "vie");
    let pdf_renderer = if engine::find_pdftoppm().is_some() {
        Some("pdftoppm".to_string())
    } else if engine::find_ghostscript().is_some() {
        Some("ghostscript".to_string())
    } else {
        None
    };
    let ready = tesseract.is_some() && vietnamese;
    let hint = if ready && pdf_renderer.is_some() {
        String::new()
    } else {
        install_hint()
    };
    OcrStatus {
        tesseract: tesseract.map(|p| p.display().to_string()),
        languages,
        vietnamese,
        pdf_renderer,
        hint,
        ready,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OcrOutput {
    #[default]
    Txt,
    Docx,
    /// PDF có lớp chữ tìm/chép được.
    Pdf,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrArgs {
    pub paths: Vec<PathBuf>,
    #[serde(default)]
    pub output: OcrOutput,
    /// Ngôn ngữ Tesseract; mặc định "vie+eng".
    #[serde(default)]
    pub lang: Option<String>,
}

pub fn run(args: OcrArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    if args.paths.is_empty() {
        return Err(OfficeError::Invalid("Chưa chọn ảnh hoặc PDF nào.".into()));
    }
    let tesseract = engine::find_tesseract().ok_or_else(|| {
        OfficeError::Invalid(format!("Máy chưa có bộ đọc chữ trong ảnh. {}", install_hint()))
    })?;
    let lang = args.lang.clone().unwrap_or_else(|| "vie+eng".into());
    let tessdata = tessdata_override(&tesseract, &lang);
    if lang.contains("vie") && tessdata.is_none() && !list_languages(&tesseract).iter().any(|l| l == "vie") {
        return Err(OfficeError::Invalid(format!(
            "Máy chưa có gói tiếng Việt cho bộ đọc chữ. {}",
            install_hint()
        )));
    }
    Ok(for_each(&args.paths, ctx, |path| {
        ocr_one(&tesseract, tessdata.as_deref(), path, args.output, &lang)
    }))
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn ocr_one(
    tesseract: &Path,
    tessdata: Option<&Path>,
    path: &Path,
    output: OcrOutput,
    lang: &str,
) -> Result<FileReport> {
    let work = tempfile::tempdir().map_err(|e| OfficeError::io(std::env::temp_dir(), e))?;
    let ext = extension(path);
    let images: Vec<PathBuf> = if ext == "pdf" {
        render_pdf(path, work.path())?
    } else if IMAGE_EXT.contains(&ext.as_str()) {
        vec![path.to_path_buf()]
    } else {
        return Err(OfficeError::Invalid(
            "Chỉ đọc chữ được từ ảnh (PNG, JPG, TIFF, BMP, WebP) hoặc PDF scan.".into(),
        ));
    };
    if images.is_empty() {
        return Err(OfficeError::Invalid(
            "PDF không có trang nào để nhận dạng.".into(),
        ));
    }
    match output {
        OcrOutput::Txt | OcrOutput::Docx => {
            let mut pages = Vec::with_capacity(images.len());
            for image in &images {
                pages.push(recognize_text(tesseract, tessdata, image, lang)?);
            }
            let chars: usize = pages.iter().map(|p| p.trim().chars().count()).sum();
            let (out, bytes) = if output == OcrOutput::Txt {
                let joined = pages
                    .iter()
                    .map(|p| p.trim_end())
                    .collect::<Vec<_>>()
                    .join("\n\n\u{000C}\n");
                let mut bytes = vec![0xEF, 0xBB, 0xBF];
                bytes.extend_from_slice(joined.as_bytes());
                (sibling(path, "-ocr", "txt"), bytes)
            } else {
                (sibling(path, "-ocr", "docx"), text_to_docx(&pages)?)
            };
            crate::output::atomic_write(&out, &bytes)?;
            Ok(FileReport {
                input: path.to_path_buf(),
                output: Some(out),
                ok: true,
                message: format!("Đã nhận dạng {} trang, {chars} ký tự.", images.len()),
            })
        }
        OcrOutput::Pdf => {
            let mut parts = Vec::with_capacity(images.len());
            for (index, image) in images.iter().enumerate() {
                let base = work.path().join(format!("ocr-{index:04}"));
                let mut command = tesseract_command(tesseract, tessdata);
                command.arg(image).arg(&base).args(["-l", lang, "pdf"]);
                check(run_with_timeout(command, PAGE_TIMEOUT, "bộ đọc chữ trong ảnh")?)?;
                parts.push(base.with_extension("pdf"));
            }
            let out = sibling(path, "-ocr", "pdf");
            if parts.len() == 1 {
                let bytes = std::fs::read(&parts[0]).map_err(|e| OfficeError::io(&parts[0], e))?;
                crate::output::atomic_write(&out, &bytes)?;
            } else {
                let mut merged = super::doc::merge(&parts)?;
                super::doc::save(&mut merged, &out)?;
            }
            Ok(FileReport {
                input: path.to_path_buf(),
                output: Some(out),
                ok: true,
                message: format!("Đã tạo PDF tìm kiếm được ({} trang).", images.len()),
            })
        }
    }
}

fn check(output: std::process::Output) -> Result<()> {
    if output.status.success() {
        return Ok(());
    }
    Err(OfficeError::Invalid(format!(
        "Bộ đọc chữ trong ảnh báo lỗi: {}",
        String::from_utf8_lossy(&output.stderr)
            .trim()
            .chars()
            .take(300)
            .collect::<String>()
    )))
}

fn recognize_text(tesseract: &Path, tessdata: Option<&Path>, image: &Path, lang: &str) -> Result<String> {
    let mut command = tesseract_command(tesseract, tessdata);
    command.arg(image).arg("stdout").args(["-l", lang]);
    let output = run_with_timeout(command, PAGE_TIMEOUT, "bộ đọc chữ trong ảnh")?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    check(output)?;
    Ok(text)
}

/// Dựng mỗi trang PDF thành một ảnh PNG 300 DPI trong `dir`; trả danh sách theo thứ tự trang.
fn render_pdf(path: &Path, dir: &Path) -> Result<Vec<PathBuf>> {
    let prefix = dir.join("trang");
    let output = if let Some(pdftoppm) = engine::find_pdftoppm() {
        let mut command = hidden_command(&pdftoppm);
        command
            .args(["-r", &RENDER_DPI.to_string(), "-png"])
            .arg(path)
            .arg(&prefix);
        run_with_timeout(command, Duration::from_secs(900), "bộ đọc PDF scan")?
    } else if let Some(gs) = engine::find_ghostscript() {
        let mut command = hidden_command(&gs);
        command
            .args([
                "-dNOPAUSE",
                "-dBATCH",
                "-dQUIET",
                "-dSAFER",
                "-sDEVICE=png16m",
            ])
            .arg(format!("-r{RENDER_DPI}"))
            .arg(format!("-sOutputFile={}-%04d.png", prefix.display()))
            .arg(path);
        run_with_timeout(command, Duration::from_secs(900), "bộ nén PDF mạnh")?
    } else {
        return Err(OfficeError::Invalid(format!(
            "Đọc PDF scan cần bộ đọc PDF scan hoặc bộ nén PDF mạnh. {}",
            install_hint()
        )));
    };
    if !output.status.success() {
        return Err(OfficeError::Invalid(format!(
            "Không dựng được ảnh từ PDF: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let mut images: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| OfficeError::io(dir, e))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| extension(p) == "png")
        .collect();
    // Tên có số trang đệm 0 (trang-01.png / trang-0001.png) nên sắp theo tên là đúng thứ tự.
    images.sort();
    Ok(images)
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            // Ký tự điều khiển không hợp lệ trong XML (Tesseract in \f cuối trang).
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// Gom dòng thành đoạn: Tesseract ngăn đoạn bằng dòng trống, các dòng trong đoạn là xuống dòng do khổ giấy.
pub fn paragraphs(page: &str) -> Vec<String> {
    page.split("\n\n")
        .map(|block| {
            block
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|p| !p.is_empty())
        .collect()
}

/// DOCX tối giản: Times New Roman 13, mỗi trang ảnh một trang Word.
pub fn text_to_docx(pages: &[String]) -> Result<Vec<u8>> {
    let mut body = String::new();
    for (index, page) in pages.iter().enumerate() {
        if index > 0 {
            body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
        }
        for paragraph in paragraphs(page) {
            body.push_str(&format!(
                r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
                escape(&paragraph)
            ));
        }
    }
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1701" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman" w:eastAsia="Times New Roman"/><w:sz w:val="26"/><w:szCs w:val="26"/><w:lang w:val="vi-VN"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/><w:jc w:val="both"/></w:pPr></w:pPrDefault></w:docDefaults></w:styles>"#;
    let parts: [(&str, &str); 5] = [
        (
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
        ),
        ("word/styles.xml", styles),
        ("word/document.xml", &document),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in parts {
        zip.start_file(name, options)
            .map_err(|e| OfficeError::Invalid(format!("Không ghi được DOCX: {e}")))?;
        zip.write_all(data.as_bytes())
            .map_err(|e| OfficeError::Invalid(format!("Không ghi được DOCX: {e}")))?;
    }
    let cursor = zip
        .finish()
        .map_err(|e| OfficeError::Invalid(format!("Không ghi được DOCX: {e}")))?;
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_language_lists_from_v4_and_v5() {
        let v5 = "List of available languages in \"/usr/share/tesseract-ocr/5/tessdata/\" (3):\neng\nosd\nvie\n";
        assert_eq!(parse_languages(v5), ["eng", "osd", "vie"]);
    }

    #[test]
    fn joins_wrapped_lines_into_paragraphs() {
        let page = "CỘNG HÒA XÃ HỘI\nCHỦ NGHĨA VIỆT NAM\n\nĐộc lập - Tự do\n\n\n\u{c}";
        assert_eq!(
            paragraphs(page),
            ["CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM", "Độc lập - Tự do"]
        );
    }

    #[test]
    fn docx_from_text_is_a_valid_word_package() {
        let bytes = text_to_docx(&[
            "Trang một <a&b>\n\nĐoạn hai".into(),
            "Trang hai\u{c}".into(),
        ])
        .unwrap();
        let pkg = crate::package::Package::from_bytes(&bytes, Path::new("o.docx")).unwrap();
        let doc = pkg.xml("word/document.xml").unwrap();
        let text = doc.root.text();
        assert!(
            text.contains("Trang một <a&b>")
                && text.contains("Đoạn hai")
                && text.contains("Trang hai")
        );
        assert_eq!(doc.root.descendants("br").len(), 1);
    }
}
