//! Add-in của Word và Excel: cài 2 add-in đi kèm, liệt kê, thêm, gỡ.
//!
//! Theo bản gốc (TIENICHVANPHONG, TLW_LOADADDINS, TLW_HARDINSTALLADDIN, TLW_REMOVEADDIN): add-in tự chạy
//! là file trong thư mục STARTUP (Word) / XLSTART (Excel). Trên Windows còn đọc registry để thấy
//! add-in Excel bật qua Add-in Manager (`OPEN`, `OPEN1`...) và add-in COM.

use std::path::{Path, PathBuf};

use super::office::{clear_disabled_items, office_versions_present};
use super::registry::RegValue;
use super::{unblock, write_file, Host, OfficeApp, Os, SystemItem, SystemReport};
use crate::error::{OfficeError, Result};

pub const WORD_ADDIN_NAME: &str = "Tienichword.dotm";
pub const EXCEL_ADDIN_NAME: &str = "VnTools-Excel_Cai.xlam";
const WORD_ADDIN: &[u8] = include_bytes!("../../assets/Tienichword.dotm");
const EXCEL_ADDIN: &[u8] = include_bytes!("../../assets/VnTools-Excel_Cai.xlam");

/// Add-in đi kèm Workbee: (ứng dụng, tên file, nội dung).
pub fn bundled() -> [(OfficeApp, &'static str, &'static [u8]); 2] {
    [
        (OfficeApp::Word, WORD_ADDIN_NAME, WORD_ADDIN),
        (OfficeApp::Excel, EXCEL_ADDIN_NAME, EXCEL_ADDIN),
    ]
}

/// File có phải add-in đi kèm (đúng tên và đúng nội dung) không; dùng để bộ dọn macro không đụng tới.
pub fn is_bundled(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    bundled().iter().any(|(_, n, data)| {
        n.eq_ignore_ascii_case(name) && std::fs::read(path).is_ok_and(|bytes| bytes == *data)
    })
}

fn valid_extension(app: OfficeApp, path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match app {
        OfficeApp::Word => matches!(ext.as_str(), "dotm" | "dot" | "dotx" | "wll"),
        OfficeApp::Excel => matches!(
            ext.as_str(),
            "xlam" | "xla" | "xll" | "xlsm" | "xlsb" | "xltm"
        ),
    }
}

fn startup(host: &Host, app: OfficeApp) -> Result<PathBuf> {
    host.startup_dir(app).ok_or(OfficeError::Unsupported(
        "Windows hoặc macOS có Microsoft Office",
    ))
}

/// Chép file vào thư mục tự chạy, gỡ dấu chặn và xoá danh sách add-in bị tắt.
fn place(host: &Host, app: OfficeApp, name: &str, data: &[u8]) -> Result<PathBuf> {
    let dest = startup(host, app)?.join(name);
    write_file(&dest, data)?;
    unblock(&dest);
    if host.os == Os::Windows {
        clear_disabled_items(host.registry, app.label())?;
    }
    Ok(dest)
}

pub fn install_bundled(host: &Host) -> Result<SystemReport> {
    let mut items = Vec::new();
    for (app, name, data) in bundled() {
        let dest = place(host, app, name, data)?;
        items.push(SystemItem::new(
            name,
            format!("Đã cài cho {}", app.label()),
            Some(dest),
        ));
    }
    Ok(SystemReport {
        message: "Word và Excel đã nhận tiện ích gắn thêm. Mở Word/Excel là thấy ngay trên thanh công cụ (nhớ cho phép mã lệnh tự động nếu Office hỏi).".into(),
        items,
    })
}

pub fn add(host: &Host, app: OfficeApp, path: &Path) -> Result<SystemReport> {
    if !path.is_file() {
        return Err(OfficeError::Invalid(format!(
            "Không thấy file {}.",
            path.display()
        )));
    }
    if !valid_extension(app, path) {
        return Err(OfficeError::Invalid(format!(
            "{} không phải tiện ích gắn thêm của {}.",
            path.file_name().unwrap_or_default().to_string_lossy(),
            app.label()
        )));
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dest = startup(host, app)?.join(&name);
    let same_file =
        std::fs::canonicalize(path).ok() == std::fs::canonicalize(&dest).ok() && dest.exists();
    let dest = if same_file {
        unblock(&dest);
        if host.os == Os::Windows {
            clear_disabled_items(host.registry, app.label())?;
        }
        dest
    } else {
        let data = std::fs::read(path).map_err(|e| OfficeError::io(path, e))?;
        place(host, app, &name, &data)?
    };
    Ok(SystemReport {
        message: format!(
            "Đã thêm {name} vào {}. Mở lại {} để dùng.",
            app.label(),
            app.label()
        ),
        items: vec![SystemItem::new(name, "Tự chạy", Some(dest))],
    })
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file())
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Đường dẫn trong giá trị `OPEN` của Excel: `/R "C:\a\b.xlam"` hoặc `"C:\a.xlam"` hoặc không nháy.
pub fn parse_open_value(value: &str) -> String {
    let mut rest = value.trim();
    while let Some(stripped) = rest.strip_prefix('/') {
        // bỏ cờ kiểu /R /A
        rest = stripped
            .split_once(char::is_whitespace)
            .map_or("", |(_, r)| r)
            .trim_start();
    }
    rest.trim_matches('"').to_string()
}

fn base_name(path_text: &str) -> &str {
    path_text.rsplit(['\\', '/']).next().unwrap_or(path_text)
}

const OFFICE_KEY: &str = r"Software\Microsoft\Office";

pub fn list(host: &Host, app: OfficeApp) -> Result<SystemReport> {
    let mut items: Vec<SystemItem> = Vec::new();
    let dir = startup(host, app)?;
    for path in files_in(&dir) {
        items.push(SystemItem::new(
            file_name(&path),
            format!("Tự chạy khi mở {}", app.label()),
            Some(path),
        ));
    }
    if let Some(legacy) = host.legacy_addins_dir() {
        for path in files_in(&legacy)
            .into_iter()
            .filter(|p| valid_extension(app, p))
        {
            items.push(SystemItem::new(
                file_name(&path),
                "Trong thư mục tiện ích",
                Some(path),
            ));
        }
    }
    if host.os == Os::Windows {
        let reg = host.registry;
        if app == OfficeApp::Excel {
            for version in office_versions_present(reg) {
                let options = format!(r"{OFFICE_KEY}\{version}\Excel\Options");
                for (name, value) in reg.values(&options) {
                    if !is_open_value_name(&name) {
                        continue;
                    }
                    if let RegValue::Text(text) = value {
                        let path = parse_open_value(&text);
                        items.push(SystemItem::new(
                            base_name(&path),
                            "Đang bật",
                            Some(PathBuf::from(&path)),
                        ));
                    }
                }
                let manager = format!(r"{OFFICE_KEY}\{version}\Excel\Add-in Manager");
                for (name, _) in reg.values(&manager) {
                    items.push(SystemItem::new(
                        base_name(&name),
                        "Đã tắt",
                        Some(PathBuf::from(&name)),
                    ));
                }
            }
        }
        let com = format!(r"{OFFICE_KEY}\{}\Addins", app.label());
        for prog_id in reg.subkeys(&com) {
            let load = reg
                .values(&format!(r"{com}\{prog_id}"))
                .into_iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("LoadBehavior"))
                .map(|(_, v)| v);
            let status = match load {
                Some(RegValue::Dword(3)) => "Đang bật (do phần mềm khác cài)",
                _ => "Đã tắt (do phần mềm khác cài)",
            };
            items.push(SystemItem::new(prog_id, status, None));
        }
    }
    // Một add-in có thể vừa nằm ở XLSTART vừa có trong registry: giữ dòng đầu tiên.
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert((i.name.to_lowercase(), i.status.clone())));
    let message = if items.is_empty() {
        format!("{} chưa có tiện ích gắn thêm nào.", app.label())
    } else {
        format!("{} có {} tiện ích gắn thêm.", app.label(), items.len())
    };
    Ok(SystemReport { message, items })
}

fn is_open_value_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper
        .strip_prefix("OPEN")
        .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()))
}

pub fn remove(host: &Host, app: OfficeApp, name: &str) -> Result<SystemReport> {
    let name = name.trim();
    if name.is_empty() {
        return Err(OfficeError::Invalid("Chưa chọn tiện ích gắn thêm cần gỡ.".into()));
    }
    let mut items = Vec::new();
    let mut dirs = vec![startup(host, app)?];
    dirs.extend(host.legacy_addins_dir());
    for dir in dirs {
        let path = dir.join(name);
        // WHY so khớp tên: `name` do người dùng chọn từ danh sách, không được trỏ ra ngoài thư mục.
        if file_name(&path) == name && path.is_file() {
            std::fs::remove_file(&path).map_err(|e| OfficeError::io(&path, e))?;
            items.push(SystemItem::new(name, "Đã xoá file", Some(path)));
        }
    }
    if host.os == Os::Windows {
        let reg = host.registry;
        let lower = name.to_lowercase();
        if app == OfficeApp::Excel {
            for version in office_versions_present(reg) {
                let options = format!(r"{OFFICE_KEY}\{version}\Excel\Options");
                let opens: Vec<(String, String)> = reg
                    .values(&options)
                    .into_iter()
                    .filter(|(n, _)| is_open_value_name(n))
                    .filter_map(|(n, v)| v.as_text().map(|t| (n, t.to_string())))
                    .collect();
                if opens
                    .iter()
                    .any(|(_, v)| base_name(&parse_open_value(v)).to_lowercase() == lower)
                {
                    // WHY đánh số lại: Excel dừng đọc ở số OPEN đầu tiên bị khuyết.
                    let kept: Vec<String> = opens
                        .iter()
                        .filter(|(_, v)| base_name(&parse_open_value(v)).to_lowercase() != lower)
                        .map(|(_, v)| v.clone())
                        .collect();
                    for (n, _) in &opens {
                        reg.delete_value(&options, n)?;
                    }
                    for (i, value) in kept.iter().enumerate() {
                        let n = if i == 0 {
                            "OPEN".to_string()
                        } else {
                            format!("OPEN{i}")
                        };
                        reg.set_string(&options, &n, value)?;
                    }
                    items.push(SystemItem::new(
                        name,
                        format!("Đã tắt trong Excel {version}"),
                        None,
                    ));
                }
                let manager = format!(r"{OFFICE_KEY}\{version}\Excel\Add-in Manager");
                for (value_name, _) in reg.values(&manager) {
                    if base_name(&value_name).to_lowercase() == lower {
                        reg.delete_value(&manager, &value_name)?;
                        items.push(SystemItem::new(name, "Đã xoá khỏi danh sách tiện ích của Excel", None));
                    }
                }
            }
        }
        let com = format!(r"{OFFICE_KEY}\{}\Addins", app.label());
        for prog_id in reg.subkeys(&com) {
            if prog_id.eq_ignore_ascii_case(name) {
                reg.set_dword(&format!(r"{com}\{prog_id}"), "LoadBehavior", 0)?;
                items.push(SystemItem::new(&prog_id, "Đã tắt tiện ích gắn thêm", None));
            }
        }
    }
    if items.is_empty() {
        return Err(OfficeError::Invalid(format!(
            "Không tìm thấy tiện ích gắn thêm {name} của {}.",
            app.label()
        )));
    }
    Ok(SystemReport {
        message: format!("Đã gỡ {name}. Mở lại {} để có hiệu lực.", app.label()),
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_excel_open_values() {
        assert_eq!(parse_open_value(r#"/R "C:\x\a b.xlam""#), r"C:\x\a b.xlam");
        assert_eq!(parse_open_value(r#""C:\a.xla""#), r"C:\a.xla");
        assert_eq!(parse_open_value(r"C:\a.xll"), r"C:\a.xll");
        assert!(is_open_value_name("OPEN") && is_open_value_name("open12"));
        assert!(!is_open_value_name("OPENX"));
    }
}
