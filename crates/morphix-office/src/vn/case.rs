//! Đổi chữ hoa/thường cho chữ Unicode (kể cả mọi chữ có dấu tiếng Việt).

use crate::task::CaseMode;

fn upper(c: char, out: &mut String) {
    out.extend(c.to_uppercase());
}

fn lower(c: char, out: &mut String) {
    out.extend(c.to_lowercase());
}

/// Đổi hoa/thường theo `mode`.
/// - `Sentence`: chữ cái đầu văn bản, đầu dòng, và sau `.` `!` `?` (kèm khoảng trắng) viết hoa; còn lại thường.
/// - `Title`: chữ cái đầu mỗi từ viết hoa; còn lại thường.
pub(super) fn change_case(text: &str, mode: CaseMode) -> String {
    let mut out = String::with_capacity(text.len());
    match mode {
        CaseMode::Upper => text.chars().for_each(|c| upper(c, &mut out)),
        CaseMode::Lower => text.chars().for_each(|c| lower(c, &mut out)),
        CaseMode::Toggle => {
            for c in text.chars() {
                if c.is_uppercase() {
                    lower(c, &mut out);
                } else if c.is_lowercase() {
                    upper(c, &mut out);
                } else {
                    out.push(c);
                }
            }
        }
        CaseMode::Title => {
            let mut word_start = true;
            for c in text.chars() {
                if c.is_alphanumeric() {
                    if word_start {
                        upper(c, &mut out);
                    } else {
                        lower(c, &mut out);
                    }
                    word_start = false;
                } else {
                    // WHY dấu nháy giữa từ: "it's" không thành "It'S".
                    word_start = !matches!(c, '\'' | '’');
                    out.push(c);
                }
            }
        }
        CaseMode::Sentence => {
            let mut capitalize = true;
            for c in text.chars() {
                if c.is_alphabetic() {
                    if capitalize {
                        upper(c, &mut out);
                    } else {
                        lower(c, &mut out);
                    }
                    capitalize = false;
                } else {
                    if matches!(c, '.' | '!' | '?' | '\n' | '\r') {
                        capitalize = true;
                    } else if c.is_numeric() {
                        capitalize = false;
                    }
                    out.push(c);
                }
            }
        }
    }
    out
}
