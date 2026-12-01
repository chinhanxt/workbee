//! Cấu hình Office trên Windows qua registry: bật macro/VBA, tắt Protected View, màn hình Start,
//! kiểm tra chính tả. Giá trị lấy đúng như bản gốc (TLW_ENABLEMACROANDVBA, TLW__DISABLE*,
//! TLW__EXCELSETTINGSEX, TLW__POWERPOINTSETTINGS).

use super::registry::Registry;
use super::{Host, SystemItem, SystemReport};
use crate::error::{OfficeError, Result};
use crate::package::Package;

const OFFICE_KEY: &str = r"Software\Microsoft\Office";
const POLICY_KEY: &str = r"Software\Policies\Microsoft\Office";

/// Các phiên bản bản gốc dò khi dọn add-in bị Office tắt.
pub const LEGACY_VERSIONS: &[&str] = &["16.0", "15.0", "14.0", "12.0", "11.0"];

/// Các phiên bản Office đã từng chạy trên máy (khoá `HKCU\Software\Microsoft\Office\NN.0`).
pub fn office_versions_present(registry: &dyn Registry) -> Vec<String> {
    let mut versions: Vec<String> = registry
        .subkeys(OFFICE_KEY)
        .into_iter()
        .filter(|k| {
            k.split_once('.').is_some_and(|(major, minor)| {
                !major.is_empty() && major.chars().all(|c| c.is_ascii_digit()) && minor == "0"
            })
        })
        .collect();
    versions.sort_by_key(|v| {
        std::cmp::Reverse(
            v.split('.')
                .next()
                .and_then(|m| m.parse::<u32>().ok())
                .unwrap_or(0),
        )
    });
    versions
}

/// Phiên bản cần ghi: mọi bản có trên máy, luôn kèm 16.0 (Office 2016–2024 và Microsoft 365 đều là 16.0)
/// để cấu hình có hiệu lực cả khi Office chưa từng chạy.
pub fn target_versions(registry: &dyn Registry) -> Vec<String> {
    let mut versions = office_versions_present(registry);
    if !versions.iter().any(|v| v == "16.0") {
        versions.insert(0, "16.0".to_string());
    }
    versions
}

pub fn enable_macros(host: &Host) -> Result<SystemReport> {
    let reg = host.registry;
    let mut items = Vec::new();
    for version in target_versions(reg) {
        for app in ["Word", "Excel", "PowerPoint"] {
            let key = format!(r"{OFFICE_KEY}\{version}\{app}\Security");
            reg.set_dword(&key, "VBAWarnings", 1)?;
            reg.set_dword(&key, "AccessVBOM", 1)?;
            items.push(SystemItem::new(
                format!("{app} {version}"),
                "Đã cho phép mã lệnh tự động",
                None,
            ));
        }
    }
    Ok(SystemReport {
        message: "Đã cho phép mã lệnh tự động trong Word, Excel, PowerPoint và cho mã lệnh tự động điều khiển Word, Excel. Khởi động lại Office để áp dụng.".into(),
        items,
    })
}

pub fn tweaks(
    host: &Host,
    protected_view: bool,
    start_screen: bool,
    spell_check: bool,
) -> Result<SystemReport> {
    if !(protected_view || start_screen || spell_check) {
        return Err(OfficeError::Invalid("Chưa chọn tuỳ chọn nào.".into()));
    }
    let reg = host.registry;
    let mut items = Vec::new();
    for version in target_versions(reg) {
        let base = format!(r"{OFFICE_KEY}\{version}");
        let policy = format!(r"{POLICY_KEY}\{version}");
        if protected_view {
            for app in ["Word", "Excel", "PowerPoint"] {
                let key = format!(r"{base}\{app}\Security\ProtectedView");
                for name in [
                    "DisableInternetFilesInPV",
                    "DisableUnsafeLocationsInPV",
                    "DisableAttachmentsInPV",
                ] {
                    reg.set_dword(&key, name, 1)?;
                }
            }
            items.push(SystemItem::new(
                format!("Office {version}"),
                "Đã tắt chế độ xem an toàn (Word, Excel, PowerPoint)",
                None,
            ));
        }
        if start_screen {
            for root in [&base, &policy] {
                reg.set_dword(
                    &format!(r"{root}\Common\General"),
                    "DisableBootToOfficeStart",
                    1,
                )?;
                reg.set_dword(&format!(r"{root}\Excel\Options"), "ShowStart", 0)?;
                reg.set_dword(&format!(r"{root}\PowerPoint\Options"), "ShowStart", 0)?;
            }
            items.push(SystemItem::new(
                format!("Office {version}"),
                "Đã bỏ màn hình chào, mở thẳng tài liệu trống",
                None,
            ));
        }
        if spell_check {
            for root in [&base, &policy] {
                reg.set_dword(
                    &format!(r"{root}\PowerPoint\Options"),
                    "DefaultProofingState",
                    0,
                )?;
            }
            reg.set_dword(&format!(r"{base}\PowerPoint\Options"), "AutoProofing", 0)?;
        }
    }
    if spell_check {
        items.push(hide_spelling_in_normal(host)?);
    }
    Ok(SystemReport {
        message: "Đã áp dụng cấu hình Office. Khởi động lại Word/Excel/PowerPoint để có hiệu lực."
            .into(),
        items,
    })
}

/// Tắt gạch chân chính tả/ngữ pháp cho mọi văn bản mới của Word bằng cờ trong Normal.dotm.
/// WHY không dùng registry: tuỳ chọn "kiểm tra khi gõ" của Word nằm trong khối nhị phân, còn cờ
/// `hideSpellingErrors` của template là cách chính thức, đúng cho cả Windows và macOS.
fn hide_spelling_in_normal(host: &Host) -> Result<SystemItem> {
    let Some(path) = host.normal_template() else {
        return Ok(SystemItem::new("Word", "Không có mẫu mặc định của Word", None));
    };
    if !path.exists() {
        return Ok(SystemItem::new(
            "Mẫu mặc định của Word",
            "Chưa có (Word chưa chạy lần nào) — bỏ qua tắt chính tả Word",
            Some(path),
        ));
    }
    if host.word_running() {
        return Err(OfficeError::Invalid(
            "Word đang mở. Hãy đóng Word rồi chạy lại để tắt kiểm tra chính tả.".into(),
        ));
    }
    let mut pkg = Package::open(&path)?;
    if !pkg.has("word/settings.xml") {
        return Ok(SystemItem::new(
            "Mẫu mặc định của Word",
            "Thiếu phần cài đặt — bỏ qua",
            Some(path),
        ));
    }
    pkg.edit_xml("word/settings.xml", |doc| {
        // Thứ tự schema CT_Settings: hideSpellingErrors, hideGrammaticalErrors đứng ngay sau nhóm đầu.
        const ORDER: &[&str] = &[
            "writeProtection",
            "view",
            "zoom",
            "removePersonalInformation",
            "removeDateAndTime",
            "doNotDisplayPageBoundaries",
            "displayBackgroundShape",
            "printPostScriptOverText",
            "printFractionalCharacterWidth",
            "printFormsData",
            "embedTrueTypeFonts",
            "embedSystemFonts",
            "saveSubsetFonts",
            "saveFormsData",
            "mirrorMargins",
            "alignBordersAndEdges",
            "bordersDoNotSurroundHeader",
            "bordersDoNotSurroundFooter",
            "gutterAtTop",
            "hideSpellingErrors",
            "hideGrammaticalErrors",
            "activeWritingStyle",
            "proofState",
        ];
        for name in ["hideSpellingErrors", "hideGrammaticalErrors"] {
            doc.root.child_or_insert_ordered(name, ORDER);
        }
        Ok(())
    })?;
    std::fs::copy(&path, path.with_extension("dotm.bak")).map_err(|e| OfficeError::io(&path, e))?;
    pkg.save_to(&path)?;
    Ok(SystemItem::new(
        "Mẫu mặc định của Word",
        "Đã tắt gạch chân chính tả/ngữ pháp cho văn bản mới",
        Some(path),
    ))
}

/// Xoá danh sách add-in bị Office tự tắt (Resiliency\DisabledItems) để add-in vừa cài được nạp lại.
pub fn clear_disabled_items(registry: &dyn Registry, app: &str) -> Result<()> {
    let mut versions: Vec<String> = LEGACY_VERSIONS.iter().map(|v| v.to_string()).collect();
    for v in office_versions_present(registry) {
        if !versions.contains(&v) {
            versions.push(v);
        }
    }
    for version in versions {
        registry.delete_key(&format!(
            r"{OFFICE_KEY}\{version}\{app}\Resiliency\DisabledItems"
        ))?;
    }
    Ok(())
}
