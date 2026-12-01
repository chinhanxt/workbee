//! Chữ tiếng Việt: bảng mã (VNI, TCVN3, VIQR...), hoa/thường, đọc số thành chữ, họ tên, ngày tháng.
//!
//! Chữ của font cũ (TCVN3, VNI...) được biểu diễn như cách Word/Excel lưu nó: mỗi byte của font là
//! một ký tự Unicode theo bảng Windows-1252 (ví dụ TCVN3 "Céng hoµ" = "Cộng hoà").

mod case;
mod compose;
mod date;
mod detect;
mod fonts;
mod legacy;
mod letters;
mod names;
mod number;
mod tables;

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::task::{CaseMode, VnEncoding};

pub use date::{date_text, today_vietnam};
pub use detect::detect;
pub use fonts::{encoding_for_font, font_for, is_tcvn3_upper_font};
pub use letters::accented_letters;
pub use names::{clean_spaces, compare_vietnamese, sort_names, split_name};
pub use number::{number_to_words, NumberWords};

/// Đổi `text` từ bảng mã `from` sang `to`, qua Unicode dựng sẵn làm trung gian.
pub fn convert(text: &str, from: VnEncoding, to: VnEncoding) -> String {
    if from == to {
        return text.to_string();
    }
    // WHY: chữ bảng mã một byte (TCVN3, VNI...) chỉ gồm ký tự trong bảng Windows-1252. Đoạn có ký tự
    // ngoài bảng đó (ví dụ "ộ", "ư" Unicode) là chữ Unicode sẵn: đổi tiếp sẽ làm hỏng chữ, nên giữ nguyên.
    if is_single_byte(from) && encode_cp1252(text).is_none() {
        // Chữ dán từ nhiều nguồn: dòng nào đã là Unicode thì giữ, dòng chữ mã cũ vẫn được đổi.
        if text.contains('\n') {
            return text.split('\n').map(|line| convert(line, from, to)).collect::<Vec<_>>().join("\n");
        }
        return text.to_string();
    }
    let unicode = to_unicode(text, from);
    from_unicode(&unicode, to)
}

/// Chữ ở bảng mã `from` → Unicode dựng sẵn (NFC).
pub fn to_unicode(text: &str, from: VnEncoding) -> String {
    match from {
        VnEncoding::Unicode => text.to_string(),
        VnEncoding::UnicodeComposite => compose::from_composite(text),
        VnEncoding::Viqr => compose::from_viqr(text),
        legacy => legacy::codec(legacy).expect("bảng mã cũ").decode(text),
    }
}

/// Unicode dựng sẵn → bảng mã `to`. Chữ Unicode tổ hợp lẫn trong đầu vào được dựng lại trước.
pub fn from_unicode(text: &str, to: VnEncoding) -> String {
    match to {
        VnEncoding::Unicode => compose::from_composite(text),
        VnEncoding::UnicodeComposite => compose::to_composite(&compose::from_composite(text)),
        VnEncoding::Viqr => compose::to_viqr(&compose::from_composite(text)),
        legacy => legacy::codec(legacy)
            .expect("bảng mã cũ")
            .encode(&compose::from_composite(text)),
    }
}

/// Đổi chữ hoa/thường (chữ Unicode). Chữ ở bảng mã cũ phải đổi về Unicode trước.
pub fn change_case(text: &str, mode: CaseMode) -> String {
    case::change_case(text, mode)
}

/// Bỏ dấu tiếng Việt: "Nguyễn Văn Đức" → "Nguyen Van Duc".
pub fn remove_diacritics(text: &str) -> String {
    compose::from_composite(text)
        .chars()
        .map(|c| match c {
            'đ' => 'd',
            'Đ' => 'D',
            _ => match letters::vowel(c) {
                Some(v) => {
                    let base = letters::row_base(v.row).0;
                    if v.upper {
                        base.to_ascii_uppercase()
                    } else {
                        base
                    }
                }
                None => c,
            },
        })
        .collect()
}

/// Bảng mã một byte (TCVN3, VNI, VietWare X, BK HCM 2): file chữ ghi ra theo Windows-1252.
pub fn is_single_byte(enc: VnEncoding) -> bool {
    matches!(
        enc,
        VnEncoding::Tcvn3 | VnEncoding::Vni | VnEncoding::VietwareX | VnEncoding::BkHcm2
    )
}

/// Bảng Windows-1252 cho 0x80–0x9F; byte chưa định nghĩa giữ nguyên mã (C1).
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}', '\u{178}',
];

/// Giải mã bytes theo Windows-1252 (byte của file chữ font cũ → ký tự như Word lưu).
pub fn decode_cp1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => CP1252_HIGH[(b - 0x80) as usize],
            _ => b as char,
        })
        .collect()
}

/// Mã hoá chữ theo Windows-1252; `None` nếu có ký tự ngoài bảng.
pub fn encode_cp1252(text: &str) -> Option<Vec<u8>> {
    text.chars()
        .map(|c| match c as u32 {
            0..=0x7F | 0xA0..=0xFF => Some(c as u8),
            _ => CP1252_HIGH
                .iter()
                .position(|h| *h == c)
                .map(|i| 0x80 + i as u8),
        })
        .collect()
}

/// Công cụ chữ của tab "Chữ tiếng Việt": chạy trên đoạn chữ dán vào.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TextTool {
    /// Đổi bảng mã.
    Convert { from: VnEncoding, to: VnEncoding },
    /// Tự nhận bảng mã rồi đổi sang Unicode dựng sẵn.
    AutoToUnicode,
    /// Đổi hoa/thường (đầu vào ở bảng mã nào cũng được, tự nhận rồi đổi về Unicode).
    Case { mode: CaseMode },
    /// Bỏ dấu tiếng Việt.
    RemoveDiacritics,
    /// Gộp khoảng trắng thừa, bỏ khoảng trắng đầu/cuối mỗi dòng.
    CleanSpaces,
    /// Mỗi dòng một số → chữ.
    NumberToWords {
        currency: bool,
        #[serde(default)]
        chan: bool,
    },
    /// Mỗi dòng một họ tên → "Họ\tĐệm\tTên".
    SplitNames,
    /// Sắp họ tên theo Tên, Đệm, Họ.
    SortNames {
        #[serde(default)]
        descending: bool,
    },
    /// Mỗi dòng dd/mm/yyyy (rỗng = hôm nay) → "ngày ... tháng ... năm ...".
    DateText,
}

/// Áp `f` cho từng dòng, giữ kiểu xuống dòng của đầu vào.
fn per_line(input: &str, mut f: impl FnMut(&str) -> Result<String>) -> Result<String> {
    let newline = if input.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = input.split(newline).collect();
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        out.push(f(line)?);
    }
    Ok(out.join(newline))
}

/// Chạy một công cụ chữ.
pub fn run_text_tool(tool: &TextTool, input: &str) -> Result<String> {
    match tool {
        TextTool::Convert { from, to } => Ok(convert(input, *from, *to)),
        // Nhận bảng mã theo từng dòng: chữ dán từ nhiều nguồn thường lẫn Unicode với TCVN3/VNI.
        TextTool::AutoToUnicode => Ok(input
            .split('\n')
            .map(|line| match detect(line) {
                Some(enc) => to_unicode(line, enc),
                None => line.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n")),
        TextTool::Case { mode } => {
            let unicode = match detect(input) {
                Some(enc) => to_unicode(input, enc),
                None => input.to_string(),
            };
            Ok(change_case(&unicode, *mode))
        }
        TextTool::RemoveDiacritics => Ok(remove_diacritics(input)),
        TextTool::CleanSpaces => per_line(input, |l| Ok(clean_spaces(l))),
        TextTool::NumberToWords { currency, chan } => per_line(input, |line| {
            if line.trim().is_empty() {
                return Ok(String::new());
            }
            number_to_words(
                line,
                NumberWords {
                    currency: *currency,
                    chan: *chan,
                },
            )
        }),
        TextTool::SplitNames => per_line(input, |line| {
            if line.trim().is_empty() {
                return Ok(String::new());
            }
            let (ho, dem, ten) = split_name(line);
            Ok(format!("{ho}\t{dem}\t{ten}"))
        }),
        TextTool::SortNames { descending } => {
            let newline = if input.contains("\r\n") { "\r\n" } else { "\n" };
            let lines: Vec<&str> = input.split(newline).collect();
            Ok(sort_names(&lines, *descending).join(newline))
        }
        TextTool::DateText => {
            if input.trim().is_empty() {
                return date_text("");
            }
            per_line(input, |line| {
                if line.trim().is_empty() {
                    Ok(String::new())
                } else {
                    date_text(line)
                }
            })
        }
    }
}

#[cfg(test)]
mod mixed_tests {
    use super::*;

    #[test]
    fn mixed_unicode_and_tcvn3_lines_convert_line_by_line() {
        let input = "nguyễn văn an\nC\u{e9}ng ho\u{b5} x\u{b7} h\u{e9}i ch\u{f1} ngh\u{dc}a Vi\u{d6}t Nam";
        let out = convert(input, VnEncoding::Tcvn3, VnEncoding::Unicode);
        assert_eq!(out, "nguyễn văn an\nCộng hoà xã hội chủ nghĩa Việt Nam");
        let auto = run_text_tool(&TextTool::AutoToUnicode, input).unwrap();
        assert_eq!(auto, "nguyễn văn an\nCộng hoà xã hội chủ nghĩa Việt Nam");
    }
}
