//! Phân rã và dựng lại chữ tiếng Việt: chữ gốc (kèm dấu mũ/móc/trăng), dấu thanh, hoa/thường.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::tables::VOWEL_ROWS;

/// Dấu phụ của nguyên âm (không phải dấu thanh).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    /// ă
    Breve,
    /// â ê ô
    Circumflex,
    /// ơ ư
    Horn,
}

/// Một nguyên âm tiếng Việt đã phân rã.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Vowel {
    /// Hàng trong `VOWEL_ROWS` (0 = a, 1 = ă, ... 11 = y).
    pub row: usize,
    /// Dấu thanh: 0 không, 1 huyền, 2 hỏi, 3 ngã, 4 sắc, 5 nặng.
    pub tone: usize,
    pub upper: bool,
}

struct Index {
    vowels: HashMap<char, Vowel>,
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut vowels = HashMap::new();
        for (row, line) in VOWEL_ROWS.iter().enumerate() {
            for (tone, c) in line.chars().enumerate() {
                vowels.insert(
                    c,
                    Vowel {
                        row,
                        tone,
                        upper: false,
                    },
                );
                let up = to_upper_char(c);
                vowels.insert(
                    up,
                    Vowel {
                        row,
                        tone,
                        upper: true,
                    },
                );
            }
        }
        Index { vowels }
    })
}

fn to_upper_char(c: char) -> char {
    c.to_uppercase().next().unwrap_or(c)
}

/// Phân rã một nguyên âm tiếng Việt (kể cả không dấu a e i o u y).
pub(super) fn vowel(c: char) -> Option<Vowel> {
    index().vowels.get(&c).copied()
}

/// Dựng chữ từ hàng, dấu thanh và hoa/thường.
pub(super) fn compose(row: usize, tone: usize, upper: bool) -> char {
    let c = VOWEL_ROWS[row].chars().nth(tone).expect("dấu thanh 0..=5");
    if upper {
        to_upper_char(c)
    } else {
        c
    }
}

/// Chữ cái gốc ASCII và dấu phụ của một hàng nguyên âm.
pub(super) fn row_base(row: usize) -> (char, Option<Mark>) {
    match row {
        0 => ('a', None),
        1 => ('a', Some(Mark::Breve)),
        2 => ('a', Some(Mark::Circumflex)),
        3 => ('e', None),
        4 => ('e', Some(Mark::Circumflex)),
        5 => ('i', None),
        6 => ('o', None),
        7 => ('o', Some(Mark::Circumflex)),
        8 => ('o', Some(Mark::Horn)),
        9 => ('u', None),
        10 => ('u', Some(Mark::Horn)),
        _ => ('y', None),
    }
}

/// Hàng nguyên âm từ chữ gốc ASCII (thường) và dấu phụ; `None` nếu không hợp lệ (ví dụ e + móc).
pub(super) fn row_of(base: char, mark: Option<Mark>) -> Option<usize> {
    (0..VOWEL_ROWS.len()).find(|row| row_base(*row) == (base, mark))
}

/// Chữ có dấu tiếng Việt (134 chữ: 67 thường + 67 hoa) — gồm nguyên âm có dấu, ă â ê ô ơ ư và đ.
pub fn accented_letters() -> Vec<char> {
    let mut out = Vec::with_capacity(134);
    for upper in [false, true] {
        for (row, line) in VOWEL_ROWS.iter().enumerate() {
            for (tone, c) in line.chars().enumerate() {
                let plain = tone == 0 && row_base(row).1.is_none();
                if !plain {
                    out.push(if upper { to_upper_char(c) } else { c });
                }
            }
        }
        out.push(if upper { 'Đ' } else { 'đ' });
    }
    out
}

/// Chữ cái tiếng Việt (có hoặc không dấu, gồm đ) — dùng để tách từ.
pub(super) fn is_vietnamese_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || vowel(c).is_some() || c == 'đ' || c == 'Đ'
}
