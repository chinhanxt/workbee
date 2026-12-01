//! Từ điển chính tả tiếng Việt (bản gốc: TLW_INSTALLANDENABLEVIETDIC).
//!
//! Danh sách từ lấy từ `Vietnam.txt` đi kèm: tách thành từng tiếng, bỏ trùng, giữ cả dạng chữ thường.
//! Windows: từ điển tự tạo của Office (UTF-16LE có BOM) + đăng ký trong registry Proofing Tools.
//! macOS: đặt cạnh "Custom Dictionary" của Office; người dùng thêm vào Word một lần.
//! Linux: từ điển người dùng của LibreOffice (định dạng OOoUserDict1).

use std::collections::HashSet;

use super::{write_file, Host, Os, SystemItem, SystemReport};
use crate::error::Result;

const WORD_LIST: &str = include_str!("../../assets/Vietnam.txt");
const CUSTOM_DICTS_KEY: &str =
    r"Software\Microsoft\Shared Tools\Proofing Tools\1.0\Custom Dictionaries";

fn is_separator(c: char) -> bool {
    c.is_whitespace() || ",;:.()[]{}\"'".contains(c)
}

/// Các từ của từ điển theo thứ tự xuất hiện, không trùng.
pub fn dictionary_words() -> Vec<String> {
    let mut seen = HashSet::new();
    let mut words = Vec::new();
    for token in WORD_LIST.split(is_separator) {
        // WHY bỏ '?': dòng đầu của Vietnam.txt bị hỏng mã ("?nh hu?ng"), không phải từ thật.
        if token.is_empty() || token.contains('?') {
            continue;
        }
        for word in [token.to_string(), token.to_lowercase()] {
            if seen.insert(word.clone()) {
                words.push(word);
            }
        }
    }
    words
}

fn utf16le_with_bom(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

/// Nội dung file từ điển cho từng hệ điều hành.
pub fn dictionary_bytes(os: Os, words: &[String]) -> Vec<u8> {
    match os {
        Os::Windows | Os::MacOs => utf16le_with_bom(&(words.join("\r\n") + "\r\n")),
        Os::Linux => {
            let mut text = String::from("OOoUserDict1\nlang: vi-VN\ntype: positive\n---\n");
            for w in words {
                text.push_str(w);
                text.push('\n');
            }
            text.into_bytes()
        }
    }
}

pub fn install(host: &Host) -> Result<SystemReport> {
    let words = dictionary_words();
    let path = host.dictionary_path();
    write_file(&path, &dictionary_bytes(host.os, &words))?;
    let mut items = vec![SystemItem::new(
        path.file_name().unwrap_or_default().to_string_lossy(),
        format!("{} từ", words.len()),
        Some(path.clone()),
    )];
    let message = match host.os {
        Os::Windows => {
            let target = path.to_string_lossy().to_string();
            let values = host.registry.values(CUSTOM_DICTS_KEY);
            let registered = values.iter().any(|(_, v)| {
                v.as_text().is_some_and(|t| t.eq_ignore_ascii_case(&target))
            });
            if !registered {
                let next = values
                    .iter()
                    .filter_map(|(n, _)| n.parse::<u32>().ok())
                    .max()
                    .unwrap_or(0)
                    + 1;
                host.registry
                    .set_string(CUSTOM_DICTS_KEY, &next.to_string(), &target)?;
            }
            items.push(SystemItem::new(
                "Kiểm tra chính tả của Office",
                if registered { "Đã đăng ký từ trước" } else { "Đã đăng ký từ điển" },
                None,
            ));
            format!(
                "Đã cài từ điển tiếng Việt ({} từ) cho Word. Mở lại Word để kiểm tra chính tả.",
                words.len()
            )
        }
        Os::MacOs => format!(
            "Đã chép từ điển tiếng Việt ({} từ). Trong Word: Word → Tuỳ chọn → Chính tả & Ngữ pháp → Từ điển → Thêm, chọn Vietnam.dic.",
            words.len()
        ),
        Os::Linux => format!(
            "Đã cài từ điển tiếng Việt ({} từ) cho trình soạn văn bản trên máy. Mở lại trình soạn văn bản; nếu chưa thấy, bật trong Công cụ → Tuỳ chọn → Cài đặt ngôn ngữ → Trợ giúp viết.",
            words.len()
        ),
    };
    Ok(SystemReport { message, items })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_unique_and_skip_broken_header() {
        let words = dictionary_words();
        assert!(words.len() > 5000, "chỉ có {} từ", words.len());
        assert!(!words.iter().any(|w| w.contains('?')));
        let set: HashSet<_> = words.iter().collect();
        assert_eq!(set.len(), words.len());
        assert!(words.iter().any(|w| w == "đảng"));
    }

    #[test]
    fn office_dictionary_is_utf16_with_bom() {
        let bytes = dictionary_bytes(Os::Windows, &["ạ".into()]);
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
        assert_eq!(&bytes[2..4], &0x1EA1u16.to_le_bytes());
    }
}
