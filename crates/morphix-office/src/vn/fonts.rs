//! Font tương ứng với từng bảng mã tiếng Việt.
//!
//! Quy tắc nhận font theo add-in Word (form đổi mã): "VNI-..." là VNI, ".Vn..." là TCVN3,
//! "VN..." (chữ hoa) là VietWare X, "Vn...2" là BK HCM 2.

use crate::task::VnEncoding;

/// Bảng mã mà font cũ này dùng; font Unicode (hoặc VietWare F/BK HCM 1 chưa hỗ trợ) trả `None`.
pub fn encoding_for_font(font: &str) -> Option<VnEncoding> {
    let font = font.trim();
    // WHY get(): tên font có thể chứa chữ có dấu (ví dụ "Mẫu"); cắt byte giữa ký tự sẽ panic.
    if font.get(..4).is_some_and(|head| head.eq_ignore_ascii_case("VNI-")) {
        return Some(VnEncoding::Vni);
    }
    if font.starts_with(".Vn") || font.starts_with(".VN") {
        return Some(VnEncoding::Tcvn3);
    }
    if font.starts_with("SVN") {
        // VietWare F (một byte) — không thuộc các bảng mã đang hỗ trợ.
        return None;
    }
    if font.starts_with("VN") {
        return Some(VnEncoding::VietwareX);
    }
    if font.starts_with("Vn") && font.ends_with('2') {
        return Some(VnEncoding::BkHcm2);
    }
    None
}

/// Font TCVN3 chữ hoa (.VnTimeH, .VnArialH...): chữ thường trong file hiện thành chữ hoa.
pub fn is_tcvn3_upper_font(font: &str) -> bool {
    let font = font.trim();
    encoding_for_font(font) == Some(VnEncoding::Tcvn3) && font.ends_with('H')
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Serif,
    Sans,
    Mono,
}

fn family_of(font: &str) -> Family {
    let lower = font.to_lowercase();
    if ["courier", "cour", "mono", "consol"]
        .iter()
        .any(|k| lower.contains(k))
    {
        Family::Mono
    } else if [
        "arial", "helve", "swiss", "tahoma", "verdana", "sans", "calibri", "segoe", "univers",
    ]
    .iter()
    .any(|k| lower.contains(k))
    {
        Family::Sans
    } else {
        Family::Serif
    }
}

/// Tên font phù hợp bảng mã đích `to` cho font hiện tại `current`; `None` = giữ font.
///
/// Về Unicode (kể cả tổ hợp, VIQR): font cũ đổi sang Arial/Courier New theo kiểu chữ, còn lại
/// `unicode_font`. Sang bảng mã cũ: Times → .VnTime / VNI-Times / VNtimes new roman / VnTimes2,
/// Arial → .VnArial / VNI-Helve / VNarial.
pub fn font_for(to: VnEncoding, current: &str, unicode_font: &str) -> Option<String> {
    let current_enc = encoding_for_font(current);
    let family = family_of(current);
    match to {
        VnEncoding::Unicode | VnEncoding::UnicodeComposite | VnEncoding::Viqr => {
            current_enc?;
            Some(match family {
                Family::Sans => "Arial".to_string(),
                Family::Mono => "Courier New".to_string(),
                Family::Serif => unicode_font.to_string(),
            })
        }
        legacy => {
            if current_enc == Some(legacy) {
                return None;
            }
            let name = match (legacy, family) {
                (VnEncoding::Tcvn3, Family::Sans) => ".VnArial",
                (VnEncoding::Tcvn3, Family::Mono) => ".VnCourier",
                (VnEncoding::Tcvn3, Family::Serif) => ".VnTime",
                (VnEncoding::Vni, Family::Sans) => "VNI-Helve",
                (VnEncoding::Vni, Family::Mono) => "VNI-Couri",
                (VnEncoding::Vni, Family::Serif) => "VNI-Times",
                (VnEncoding::VietwareX, Family::Sans) => "VNarial",
                (VnEncoding::VietwareX, _) => "VNtimes new roman",
                (VnEncoding::BkHcm2, _) => "VnTimes2",
                _ => return None,
            };
            Some(name.to_string())
        }
    }
}

#[cfg(test)]
mod font_name_tests {
    use super::*;

    #[test]
    fn font_names_with_multibyte_characters_do_not_panic() {
        assert_eq!(encoding_for_font("Mẫu"), None);
        assert_eq!(encoding_for_font("Ơn"), None);
        assert_eq!(encoding_for_font("vni-Times"), Some(VnEncoding::Vni));
    }
}
