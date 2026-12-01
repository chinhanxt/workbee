//! Word/Excel/PowerPoint → PDF. Trên Windows có Microsoft Office thì dùng chính Office (qua COM, đúng
//! nhất với file của Office); không có thì dùng LibreOffice chạy ẩn.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine as _;
use serde::Deserialize;

use super::doc::unique_path;
use super::engine::{self, Engines, LibreOffice};
use super::ops::for_each;
use crate::error::{OfficeError, Result};
use crate::task::{ExcelFitMode, ExcelPrintOptions, FileReport, Margins, Paper};
use crate::tools::ToolContext;

/// WHY khoá: hai lần chạy LibreOffice cùng hồ sơ người dùng thì lần sau thoát ngay không làm gì.
static LIBREOFFICE_LOCK: Mutex<()> = Mutex::new(());

const CONVERT_TIMEOUT: Duration = Duration::from_secs(300);

pub const WORD_EXT: &[&str] = &["doc", "docx", "docm", "dotx", "dot", "rtf", "odt", "txt"];
pub const EXCEL_EXT: &[&str] = &["xls", "xlsx", "xlsm", "xltx", "ods", "csv"];
pub const SLIDE_EXT: &[&str] = &["ppt", "pptx", "pptm", "odp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EngineChoice {
    /// Office nếu có (Windows), không thì LibreOffice.
    #[default]
    Auto,
    Libreoffice,
    Msoffice,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertArgs {
    pub paths: Vec<PathBuf>,
    /// Excel: thu mọi cột của mỗi sheet vừa một trang ngang trước khi chuyển (không sửa file gốc).
    #[serde(default)]
    pub excel_fit_width: bool,
    #[serde(default)]
    pub engine: EngineChoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    Excel,
    Slides,
}

fn kind_of(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if WORD_EXT.contains(&ext.as_str()) {
        Some(Kind::Word)
    } else if EXCEL_EXT.contains(&ext.as_str()) {
        Some(Kind::Excel)
    } else if SLIDE_EXT.contains(&ext.as_str()) {
        Some(Kind::Slides)
    } else {
        None
    }
}

pub fn convert(args: ConvertArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<FileReport>> {
    if args.paths.is_empty() {
        return Err(OfficeError::Invalid(
            "Chưa chọn file nào để chuyển sang PDF.".into(),
        ));
    }
    let engines = engine::detect();
    if engines.libreoffice.is_none() && !engines.ms_office.any() {
        return Err(OfficeError::Invalid(format!(
            "Máy chưa có bộ máy chuyển PDF. {}",
            engine::libreoffice_hint()
        )));
    }
    Ok(for_each(&args.paths, ctx, |path| {
        convert_one(path, &args, &engines)
    }))
}

fn convert_one(path: &Path, args: &ConvertArgs, engines: &Engines) -> Result<FileReport> {
    let kind = kind_of(path).ok_or_else(|| {
        OfficeError::Invalid(
            "Chỉ chuyển được Word, Excel, PowerPoint, ODT/ODS/ODP, RTF, TXT, CSV.".into(),
        )
    })?;
    let work = tempfile::tempdir().map_err(|e| OfficeError::io(std::env::temp_dir(), e))?;
    let mut source = path.to_path_buf();
    let mut note = String::new();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if kind == Kind::Excel && args.excel_fit_width && matches!(ext.as_str(), "xlsx" | "xlsm") {
        source = fit_excel_copy(path, work.path())?;
        note = " (mỗi sheet vừa chiều ngang trang)".into();
    }
    let use_office = match args.engine {
        EngineChoice::Msoffice => true,
        EngineChoice::Libreoffice => false,
        EngineChoice::Auto => match kind {
            Kind::Word => engines.ms_office.word,
            Kind::Excel => engines.ms_office.excel,
            Kind::Slides => engines.ms_office.powerpoint,
        },
    };
    let produced = work.path().join("pdf-out");
    std::fs::create_dir_all(&produced).map_err(|e| OfficeError::io(&produced, e))?;
    let pdf = if use_office {
        if !cfg!(target_os = "windows") {
            return Err(OfficeError::Unsupported("Windows có Microsoft Office"));
        }
        let target = produced.join("out.pdf");
        run_ms_office(kind, &source, &target)?;
        target
    } else {
        let office = engines.libreoffice.as_ref().ok_or_else(|| {
            OfficeError::Invalid(format!(
                "Máy chưa có bộ chuyển sang PDF. {}",
                engine::libreoffice_hint()
            ))
        })?;
        run_libreoffice(office, &source, &produced)?
    };
    let bytes = std::fs::read(&pdf).map_err(|e| OfficeError::io(&pdf, e))?;
    let dir = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let out = unique_path(dir, &stem, "pdf");
    crate::output::atomic_write(&out, &bytes)?;
    let engine_name = if use_office {
        "Microsoft Office"
    } else {
        "bộ chuyển PDF"
    };
    Ok(FileReport {
        input: path.to_path_buf(),
        output: Some(out),
        ok: true,
        message: format!("Đã chuyển sang PDF bằng {engine_name}{note}."),
    })
}

/// Bản sao tạm của file Excel đã đặt "vừa chiều ngang một trang" cho mọi sheet.
fn fit_excel_copy(path: &Path, dir: &Path) -> Result<PathBuf> {
    let mut pkg = crate::package::Package::open(path)?;
    let options = ExcelPrintOptions {
        orientation: None,
        paper: Paper::Keep,
        fit: ExcelFitMode::FitColumns,
        margins: Margins {
            top: 1.0,
            bottom: 1.0,
            left: 0.8,
            right: 0.8,
        },
        header_footer_zero: false,
        center_horizontally: true,
        center_vertically: false,
        title_rows: String::new(),
        use_title_rows: false,
        all_sheets: true,
    };
    crate::excel::print_setup(&mut pkg, &options)?;
    let copy = dir.join(path.file_name().unwrap_or_default());
    pkg.save_to(&copy)?;
    Ok(copy)
}

/// Hồ sơ LibreOffice riêng của Workbee: không đụng LibreOffice người dùng đang mở, và lần sau chạy nhanh hơn.
fn profile_dir() -> PathBuf {
    directories::ProjectDirs::from("vn", "workbee", "Workbee")
        .map(|d| d.cache_dir().join("libreoffice-profile"))
        .unwrap_or_else(|| std::env::temp_dir().join("workbee-libreoffice-profile"))
}

/// Chuyển bằng LibreOffice; trả đường dẫn PDF sinh ra trong `out_dir`.
pub fn run_libreoffice(office: &LibreOffice, source: &Path, out_dir: &Path) -> Result<PathBuf> {
    let _guard = LIBREOFFICE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut command = office.command();
    command
        .args([
            "--headless",
            "--norestore",
            "--nologo",
            "--nodefault",
            "--nolockcheck",
        ])
        .arg(format!(
            "-env:UserInstallation={}",
            engine::file_url(&profile_dir())
        ))
        .args(["--convert-to", "pdf", "--outdir"])
        .arg(out_dir)
        .arg(source);
    let output = engine::run_with_timeout(command, CONVERT_TIMEOUT, "bộ chuyển PDF")?;
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let pdf = out_dir.join(format!("{stem}.pdf"));
    if pdf.is_file() {
        return Ok(pdf);
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    let detail = detail.trim();
    Err(OfficeError::Invalid(format!(
        "Bộ chuyển PDF không tạo được PDF{}{}",
        if detail.is_empty() { "" } else { ": " },
        detail.chars().take(300).collect::<String>()
    )))
}

/// Chuỗi PowerShell trong nháy đơn (nháy đơn bên trong được nhân đôi).
fn ps_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

/// Script PowerShell xuất PDF bằng chính Word/Excel/PowerPoint qua COM, luôn đóng ứng dụng.
fn office_script(kind: Kind, source: &Path, target: &Path) -> String {
    let (src, dst) = (ps_quote(source), ps_quote(target));
    let body = match kind {
        Kind::Word => format!(
            "$app = New-Object -ComObject Word.Application\n$app.Visible = $false\n$app.DisplayAlerts = 0\ntry {{\n  $d = $app.Documents.Open({src}, $false, $true, $false)\n  $d.ExportAsFixedFormat({dst}, 17)\n  $d.Close(0)\n}} finally {{ $app.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($app) }}"
        ),
        Kind::Excel => format!(
            "$app = New-Object -ComObject Excel.Application\n$app.Visible = $false\n$app.DisplayAlerts = $false\ntry {{\n  $w = $app.Workbooks.Open({src}, 0, $true)\n  $w.ExportAsFixedFormat(0, {dst})\n  $w.Close($false)\n}} finally {{ $app.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($app) }}"
        ),
        Kind::Slides => format!(
            "$app = New-Object -ComObject PowerPoint.Application\ntry {{\n  $p = $app.Presentations.Open({src}, $true, $false, $false)\n  $p.SaveAs({dst}, 32)\n  $p.Close()\n}} finally {{ $app.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($app) }}"
        ),
    };
    format!("$ErrorActionPreference = 'Stop'\n{body}\n")
}

/// `-EncodedCommand` nhận script UTF-16LE base64: khỏi lo thoát ký tự trong đường dẫn tiếng Việt.
fn encoded_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn run_ms_office(kind: Kind, source: &Path, target: &Path) -> Result<()> {
    let mut command = engine::hidden_command(Path::new("powershell"));
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
        ])
        .arg(encoded_command(&office_script(kind, source, target)));
    let output = engine::run_with_timeout(command, CONVERT_TIMEOUT, "Microsoft Office")?;
    if output.status.success() && target.is_file() {
        return Ok(());
    }
    Err(OfficeError::Invalid(format!(
        "Microsoft Office không xuất được PDF: {}",
        String::from_utf8_lossy(&output.stderr)
            .trim()
            .chars()
            .take(300)
            .collect::<String>()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_kinds() {
        assert_eq!(kind_of(Path::new("a.DOCX")), Some(Kind::Word));
        assert_eq!(kind_of(Path::new("a.xls")), Some(Kind::Excel));
        assert_eq!(kind_of(Path::new("a.pptx")), Some(Kind::Slides));
        assert_eq!(kind_of(Path::new("a.pdf")), None);
    }

    #[test]
    fn office_script_quotes_paths_and_closes_app() {
        let script = office_script(
            Kind::Word,
            Path::new(r"C:\Hồ sơ\O'Neil.docx"),
            Path::new(r"C:\t\out.pdf"),
        );
        assert!(script.contains(r"'C:\Hồ sơ\O''Neil.docx'"));
        assert!(script.contains("ExportAsFixedFormat('C:\\t\\out.pdf', 17)"));
        assert!(script.contains("$app.Quit()"));
        let encoded = encoded_command("ab");
        assert_eq!(encoded, "YQBiAA==");
    }
}
