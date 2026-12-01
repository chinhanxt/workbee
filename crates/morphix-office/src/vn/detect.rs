//! Nhận dạng bảng mã tiếng Việt của một đoạn chữ.

use super::legacy::codec;
use super::letters::{is_vietnamese_letter, vowel};
use super::tables::COMBINING_TONES;
use crate::task::VnEncoding;

/// Chữ Unicode chỉ có trong tiếng Việt (ngoài bảng Latin-1): ă đ ĩ ũ ơ ư và khối U+1EA0–U+1EF9.
fn is_vietnamese_only(c: char) -> bool {
    matches!(
        c,
        'ă' | 'Ă' | 'đ' | 'Đ' | 'ĩ' | 'Ĩ' | 'ũ' | 'Ũ' | 'ơ' | 'Ơ' | 'ư' | 'Ư'
    ) || ('\u{1EA0}'..='\u{1EF9}').contains(&c)
}

/// Ký tự Latin-1 không phải chữ tiếng Việt (¸ µ ö Ñ...) — dấu hiệu của chữ font cũ.
fn is_foreign_latin1(c: char) -> bool {
    ('\u{A1}'..='\u{FF}').contains(&c) && vowel(c).is_none()
}

/// Điểm "khó tin" của chữ Unicode: ký tự Latin-1 lạ, từ có hơn một dấu thanh, hai nguyên âm cùng
/// gốc liền nhau mà có dấu thanh ("oọ"). Càng thấp càng giống tiếng Việt thật.
fn implausibility(text: &str) -> usize {
    let mut score = 0;
    for word in text.split(|c: char| !is_vietnamese_letter(c)) {
        let mut tones = 0;
        let mut prev: Option<(usize, usize)> = None;
        for c in word.chars() {
            match vowel(c) {
                Some(v) => {
                    if v.tone > 0 {
                        tones += 1;
                    }
                    let base = super::letters::row_base(v.row).0;
                    if let Some((prev_base, prev_tone)) = prev {
                        if prev_base == base as usize && (prev_tone > 0 || v.tone > 0) {
                            score += 2;
                        }
                    }
                    prev = Some((base as usize, v.tone));
                }
                None => prev = None,
            }
        }
        if tones > 1 {
            score += 2;
        }
    }
    score + 4 * text.chars().filter(|c| is_foreign_latin1(*c)).count()
}

/// Đếm dấu hiệu VIQR: nguyên âm theo sau bởi dấu mũ/móc/trăng hoặc dấu thanh, và "dd".
fn viqr_signals(text: &str) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut count = 0;
    for i in 0..chars.len().saturating_sub(1) {
        let c = chars[i].to_ascii_lowercase();
        let n = chars[i + 1];
        let next_is_letter = chars.get(i + 2).is_some_and(|x| x.is_alphabetic());
        if matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y') {
            if matches!(n, '(' | '^' | '+' | '`' | '~')
                || (matches!(n, '\'' | '.' | '?') && next_is_letter)
            {
                count += 1;
            }
        } else if c == 'd' && matches!(n, 'd' | 'D') {
            count += 1;
        }
    }
    count
}

/// Đoán bảng mã của `text`. Trả `None` khi không có dấu hiệu tiếng Việt (chữ ASCII thuần không dấu).
pub fn detect(text: &str) -> Option<VnEncoding> {
    let has_combining = text.chars().any(|c| COMBINING_TONES.contains(&c));
    if has_combining {
        return Some(VnEncoding::UnicodeComposite);
    }
    if text.chars().any(is_vietnamese_only) {
        return Some(VnEncoding::Unicode);
    }
    if text.is_ascii() {
        let words = text.split_whitespace().count().max(1);
        let signals = viqr_signals(text);
        return (signals >= 2 && signals * 5 >= words).then_some(VnEncoding::Viqr);
    }
    let baseline = implausibility(text);
    let mut best: Option<(usize, usize, VnEncoding)> = None;
    for enc in [
        VnEncoding::Tcvn3,
        VnEncoding::Vni,
        VnEncoding::VietwareX,
        VnEncoding::BkHcm2,
    ] {
        let codec = codec(enc).expect("bảng mã cũ");
        let (pairs, singles) = codec.count_matches(text);
        if pairs + singles == 0 {
            continue;
        }
        let score = implausibility(&codec.decode(text));
        // Hoà điểm thì chọn bảng mã nhận ra nhiều cụm hơn (VNI hai ký tự là dấu hiệu mạnh).
        let better = match best {
            None => true,
            Some((s, m, _)) => score < s || (score == s && pairs * 2 + singles > m),
        };
        if better {
            best = Some((score, pairs * 2 + singles, enc));
        }
    }
    match best {
        Some((score, _, enc)) if score < baseline => Some(enc),
        _ => Some(VnEncoding::Unicode),
    }
}
