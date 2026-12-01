//! Cài bộ font Tiểu học (font tập viết HP001 và HLHOCTRO) cho người dùng hiện tại.
//!
//! Bản gốc chép vào `C:\Windows\Fonts` và ghi HKLM nên cần quyền quản trị. Ở đây cài theo người dùng
//! (Windows 10 1809+ hỗ trợ font riêng từng người dùng), không cần quyền quản trị trên cả ba hệ điều hành.

use std::io::{Cursor, Read};

use super::{write_file, Host, Os, SystemItem, SystemReport};
use crate::error::{OfficeError, Result};

const FONT_ZIP: &[u8] = include_bytes!("../../assets/font-tieu-hoc.zip");

/// Khoá registry font của người dùng hiện tại.
const FONT_KEY: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Fonts";

/// Các font trong gói: (tên file, nội dung).
pub fn bundled_fonts() -> Result<Vec<(String, Vec<u8>)>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(FONT_ZIP))
        .map_err(|e| OfficeError::Invalid(format!("Gói font hỏng: {e}")))?;
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| OfficeError::Invalid(format!("Gói font hỏng: {e}")))?;
        let raw = file
            .name()
            .map_err(|e| OfficeError::Invalid(format!("Gói font hỏng: {e}")))?
            .to_string();
        // WHY chỉ lấy tên file: chặn đường dẫn kiểu `../` trong ZIP ghi ra ngoài thư mục font.
        let Some(name) = raw.rsplit(['/', '\\']).next().map(str::to_string) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".ttf") || lower.ends_with(".otf")) {
            continue;
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data)
            .map_err(|e| OfficeError::Invalid(format!("Gói font hỏng: {e}")))?;
        out.push((name, data));
    }
    Ok(out)
}

pub fn install_fonts(host: &Host) -> Result<SystemReport> {
    let dir = host.font_dir();
    let mut items = Vec::new();
    let mut installed = 0;
    for (name, data) in bundled_fonts()? {
        let path = dir.join(&name);
        let same = std::fs::metadata(&path).is_ok_and(|m| m.len() == data.len() as u64);
        if same {
            items.push(SystemItem::new(&name, "Đã có sẵn", Some(path.clone())));
        } else {
            write_file(&path, &data)?;
            installed += 1;
            items.push(SystemItem::new(&name, "Đã cài", Some(path.clone())));
        }
        if host.os == Os::Windows {
            let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
            let kind = if name.to_ascii_lowercase().ends_with(".otf") {
                "OpenType"
            } else {
                "TrueType"
            };
            host.registry.set_string(
                FONT_KEY,
                &format!("{stem} ({kind})"),
                &path.to_string_lossy(),
            )?;
        }
    }
    let mut note = String::new();
    if host.os == Os::Linux && host.run_commands {
        // WHY không báo lỗi: thiếu fc-cache thì font vẫn được nhận sau khi đăng nhập lại.
        let refreshed = std::process::Command::new("fc-cache")
            .arg("-f")
            .arg(&dir)
            .status()
            .is_ok_and(|s| s.success());
        if !refreshed {
            note =
                " Chưa làm mới được bộ nhớ đệm font (thiếu fc-cache): đăng xuất rồi đăng nhập lại."
                    .into();
        }
    }
    let message = if installed > 0 {
        format!("Đã cài {installed} font chữ Tiểu học. Mở lại Word/Excel để thấy font mới.{note}")
    } else {
        format!("Tất cả font chữ Tiểu học đã có sẵn trên máy.{note}")
    };
    Ok(SystemReport { message, items })
}
