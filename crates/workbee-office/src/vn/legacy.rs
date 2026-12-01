//! Bảng mã cũ dạng bảng tra (TCVN3, VNI, VietWare X, BK HCM 2): chữ Unicode ↔ chuỗi ký tự cũ.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::tables::{BK_HCM2, TCVN3, VIETWARE_X, VNI};
use crate::task::VnEncoding;

pub(super) struct Codec {
    to_legacy: HashMap<char, &'static str>,
    from_legacy: HashMap<&'static str, char>,
}

impl Codec {
    fn new(table: &'static [(char, &'static str)], aliases: &[(&'static str, char)]) -> Codec {
        let mut to_legacy = HashMap::with_capacity(table.len() * 2);
        let mut from_legacy = HashMap::with_capacity(table.len() + aliases.len());
        for (uni, legacy) in table {
            to_legacy.insert(*uni, *legacy);
            from_legacy.insert(*legacy, *uni);
        }
        // WHY: bảng chỉ có chữ thường cho các chữ hoa không có mã riêng (TCVN3); khi ghi chữ hoa
        // thì mượn mã chữ thường, giống add-in gốc và font .VnTimeH.
        for (uni, legacy) in table {
            for up in uni.to_uppercase() {
                to_legacy.entry(up).or_insert(*legacy);
            }
        }
        for (legacy, uni) in aliases {
            from_legacy.entry(*legacy).or_insert(*uni);
        }
        Codec {
            to_legacy,
            from_legacy,
        }
    }

    /// Đổi chữ cũ sang Unicode: ưu tiên khớp cụm hai ký tự (VNI: "aù" → "á") rồi tới một ký tự.
    pub(super) fn decode(&self, text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut buf = String::with_capacity(8);
        let mut i = 0;
        while i < chars.len() {
            if i + 1 < chars.len() {
                buf.clear();
                buf.push(chars[i]);
                buf.push(chars[i + 1]);
                if let Some(c) = self.from_legacy.get(buf.as_str()) {
                    out.push(*c);
                    i += 2;
                    continue;
                }
            }
            buf.clear();
            buf.push(chars[i]);
            match self.from_legacy.get(buf.as_str()) {
                Some(c) => out.push(*c),
                None => out.push(chars[i]),
            }
            i += 1;
        }
        out
    }

    /// Số cụm ký tự cũ được nhận ra khi đổi (dùng cho nhận dạng bảng mã).
    pub(super) fn count_matches(&self, text: &str) -> (usize, usize) {
        let chars: Vec<char> = text.chars().collect();
        let (mut pairs, mut singles) = (0, 0);
        let mut buf = String::with_capacity(8);
        let mut i = 0;
        while i < chars.len() {
            if i + 1 < chars.len() {
                buf.clear();
                buf.push(chars[i]);
                buf.push(chars[i + 1]);
                if self.from_legacy.contains_key(buf.as_str()) {
                    pairs += 1;
                    i += 2;
                    continue;
                }
            }
            buf.clear();
            buf.push(chars[i]);
            if !chars[i].is_ascii() && self.from_legacy.contains_key(buf.as_str()) {
                singles += 1;
            }
            i += 1;
        }
        (pairs, singles)
    }

    pub(super) fn encode(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() * 2);
        for c in text.chars() {
            match self.to_legacy.get(&c) {
                Some(s) => out.push_str(s),
                None => out.push(c),
            }
        }
        out
    }
}

/// Bộ đổi cho bảng mã cũ; `None` với bảng mã dạng Unicode (Unicode, tổ hợp, VIQR).
pub(super) fn codec(enc: VnEncoding) -> Option<&'static Codec> {
    static TCVN3_C: OnceLock<Codec> = OnceLock::new();
    static VNI_C: OnceLock<Codec> = OnceLock::new();
    static VW_C: OnceLock<Codec> = OnceLock::new();
    static BK_C: OnceLock<Codec> = OnceLock::new();
    Some(match enc {
        VnEncoding::Tcvn3 => TCVN3_C.get_or_init(|| Codec::new(TCVN3, &[])),
        VnEncoding::Vni => VNI_C.get_or_init(|| Codec::new(VNI, &[])),
        VnEncoding::VietwareX => VW_C.get_or_init(|| Codec::new(VIETWARE_X, &[])),
        // WHY bí danh: add-in gốc ghi "Ïå" cho Ệ (dấu nặng chữ thường); file cũ tạo bởi add-in đó vẫn đọc đúng.
        VnEncoding::BkHcm2 => BK_C.get_or_init(|| Codec::new(BK_HCM2, &[("Ïå", 'Ệ')])),
        VnEncoding::Unicode | VnEncoding::UnicodeComposite | VnEncoding::Viqr => return None,
    })
}
