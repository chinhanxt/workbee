//! Unicode tổ hợp (dấu thanh rời) và VIQR (gõ dấu bằng ký tự ASCII).

use super::letters::{compose, row_base, row_of, vowel, Mark};
use super::tables::{COMBINING_TONES, VIQR_TONES};

const COMBINING_BREVE: char = '\u{306}';
const COMBINING_CIRCUMFLEX: char = '\u{302}';
const COMBINING_HORN: char = '\u{31B}';

fn tone_of_combining(c: char) -> Option<usize> {
    COMBINING_TONES.iter().position(|t| *t == c).map(|i| i + 1)
}

fn mark_of_combining(c: char) -> Option<Mark> {
    match c {
        COMBINING_BREVE => Some(Mark::Breve),
        COMBINING_CIRCUMFLEX => Some(Mark::Circumflex),
        COMBINING_HORN => Some(Mark::Horn),
        _ => None,
    }
}

/// Unicode dựng sẵn → Unicode tổ hợp kiểu Unikey: giữ ă â ê ô ơ ư dựng sẵn, tách dấu thanh ra
/// ký tự tổ hợp đứng sau (U+0300 U+0309 U+0303 U+0301 U+0323).
pub(super) fn to_composite(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    for c in text.chars() {
        match vowel(c) {
            Some(v) if v.tone > 0 => {
                out.push(compose(v.row, 0, v.upper));
                out.push(COMBINING_TONES[v.tone - 1]);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Unicode tổ hợp → dựng sẵn. Nhận cả kiểu Unikey (ê + dấu thanh) lẫn NFD đầy đủ (e + U+0302 + dấu
/// thanh, dấu thanh trước dấu mũ). Cụm không hợp lệ giữ nguyên.
pub(super) fn from_composite(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let Some(v) = vowel(c) else {
            out.push(c);
            i += 1;
            continue;
        };
        let (base, mut mark) = row_base(v.row);
        let mut tone = v.tone;
        let mut j = i + 1;
        while j < chars.len() {
            let m = chars[j];
            if let Some(t) = tone_of_combining(m) {
                if tone != 0 {
                    break;
                }
                tone = t;
            } else if let Some(mk) = mark_of_combining(m) {
                if mark.is_some() {
                    break;
                }
                mark = Some(mk);
            } else {
                break;
            }
            j += 1;
        }
        match row_of(base, mark) {
            Some(row) => out.push(compose(row, tone, v.upper)),
            None => out.extend(&chars[i..j]),
        }
        i = j;
    }
    out
}

/// Ký tự đặc biệt của VIQR có thể bị hiểu nhầm là dấu khi đứng sau nguyên âm.
fn is_viqr_mark(c: char) -> bool {
    matches!(c, '(' | '^' | '+') || VIQR_TONES.contains(&c)
}

/// Ký tự đứng sau `\` thì `\` là ký tự thoát.
fn is_escapable(c: char) -> bool {
    is_viqr_mark(c) || matches!(c, '\\' | 'd' | 'D')
}

/// Dấu `.` và `?` sau nguyên âm là dấu thanh (nặng, hỏi) khi theo sau là chữ cái, hoặc là một
/// khoảng trắng rồi chữ thường (câu chưa hết). Còn lại là dấu câu.
/// WHY: VIQR gốc (RFC 1456) coi mọi `.`/`?` sau nguyên âm là dấu thanh, khiến dấu chấm hết câu
/// thành dấu nặng; quy tắc này giữ dấu câu ở cuối câu.
fn dot_or_hook_is_tone(chars: &[char], at: usize) -> bool {
    match chars.get(at + 1) {
        Some(n) if n.is_alphabetic() => true,
        Some(' ') => chars.get(at + 2).is_some_and(|n| n.is_lowercase()),
        _ => false,
    }
}

/// Unicode → VIQR: `Việt Nam` → `Vie^.t Nam`, `đ` → `dd`. Ký tự ASCII dễ hiểu nhầm được thoát bằng `\`.
pub(super) fn to_viqr(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() * 2);
    for (i, &c) in chars.iter().enumerate() {
        if c == 'đ' {
            out.push_str("dd");
            continue;
        }
        if c == 'Đ' {
            out.push_str("DD");
            continue;
        }
        if let Some(v) = vowel(c) {
            let (base, mark) = row_base(v.row);
            out.push(if v.upper {
                base.to_ascii_uppercase()
            } else {
                base
            });
            match mark {
                Some(Mark::Breve) => out.push('('),
                Some(Mark::Circumflex) => out.push('^'),
                Some(Mark::Horn) => out.push('+'),
                None => {}
            }
            if v.tone > 0 {
                out.push(VIQR_TONES[v.tone - 1]);
            }
            // Ký tự kế tiếp của văn bản gốc có thể bị đọc nhầm là dấu của nguyên âm này: thoát nó.
            // Đã ghi dấu thanh thì bộ đọc dừng ở đó nên không có gì để nhầm.
            if v.tone == 0 {
                if let Some(&next) = chars.get(i + 1) {
                    let risky = match next {
                        '(' | '^' | '+' => mark.is_none(),
                        '`' | '~' | '\'' => true,
                        '.' | '?' => dot_or_hook_is_tone(&chars, i + 1),
                        _ => false,
                    };
                    if risky {
                        out.push('\\');
                    }
                }
            }
            continue;
        }
        if (c == 'd' || c == 'D') && matches!(chars.get(i + 1), Some('d') | Some('D')) {
            out.push(c);
            out.push('\\');
            continue;
        }
        if c == '\\' && chars.get(i + 1).is_some_and(|n| is_escapable(*n)) {
            out.push_str("\\\\");
            continue;
        }
        out.push(c);
    }
    out
}

/// VIQR → Unicode.
pub(super) fn from_viqr(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // `\` chỉ là ký tự thoát khi đứng trước ký tự đặc biệt của VIQR; còn lại giữ nguyên.
        if c == '\\' {
            if let Some(&n) = chars.get(i + 1).filter(|n| is_escapable(**n)) {
                out.push(n);
                i += 2;
                continue;
            }
            out.push(c);
            i += 1;
            continue;
        }
        if (c == 'd' || c == 'D') && matches!(chars.get(i + 1), Some('d') | Some('D')) {
            out.push(if c == 'D' { 'Đ' } else { 'đ' });
            i += 2;
            continue;
        }
        let lower = c.to_ascii_lowercase();
        if !matches!(lower, 'a' | 'e' | 'i' | 'o' | 'u' | 'y') {
            out.push(c);
            i += 1;
            continue;
        }
        let upper = c.is_ascii_uppercase();
        let mut j = i + 1;
        let mut mark = None;
        if let Some(&m) = chars.get(j) {
            let candidate = match m {
                '(' => Some(Mark::Breve),
                '^' => Some(Mark::Circumflex),
                '+' => Some(Mark::Horn),
                _ => None,
            };
            if candidate.is_some() && row_of(lower, candidate).is_some() {
                mark = candidate;
                j += 1;
            }
        }
        let mut tone = 0;
        if let Some(&t) = chars.get(j) {
            if let Some(pos) = VIQR_TONES.iter().position(|x| *x == t) {
                let is_tone = match t {
                    '.' | '?' => dot_or_hook_is_tone(&chars, j),
                    _ => true,
                };
                if is_tone {
                    tone = pos + 1;
                    j += 1;
                }
            }
        }
        let row = row_of(lower, mark).expect("nguyên âm và dấu đã kiểm");
        out.push(compose(row, tone, upper));
        i = j;
    }
    out
}
