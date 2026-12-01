//! Họ tên tiếng Việt: tách họ/đệm/tên, sắp xếp theo thứ tự chữ cái tiếng Việt.

use std::cmp::Ordering;

use super::letters::{row_base, vowel, Mark};

/// Gộp khoảng trắng liên tiếp thành một và bỏ khoảng trắng đầu/cuối (như XoaTrang của add-in).
pub fn clean_spaces(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Tách họ tên thành (Họ, Đệm, Tên) như TachHo/TachHo_Dem/TachTen của add-in Excel:
/// họ là từ đầu, tên là từ cuối, đệm là phần giữa. Một từ thì chỉ có tên.
pub fn split_name(full: &str) -> (String, String, String) {
    let words: Vec<&str> = full.split_whitespace().collect();
    match words.len() {
        0 => (String::new(), String::new(), String::new()),
        1 => (String::new(), String::new(), words[0].to_string()),
        n => (
            words[0].to_string(),
            words[1..n - 1].join(" "),
            words[n - 1].to_string(),
        ),
    }
}

/// Hạng của một chữ cái trong bảng chữ cái tiếng Việt:
/// a ă â b c d đ e ê f g h i j k l m n o ô ơ p q r s t u ư v w x y z. Dấu thanh tách riêng.
fn letter_rank(c: char) -> (u32, u8) {
    let lower: char = c.to_lowercase().next().unwrap_or(c);
    if lower == 'đ' {
        return (u32::from(b'd') * 4 + 3, 0);
    }
    if let Some(v) = vowel(lower) {
        let (base, mark) = row_base(v.row);
        let sub = match mark {
            None => 0,
            Some(Mark::Breve) => 1,
            Some(Mark::Circumflex) => 2,
            Some(Mark::Horn) => 3,
        };
        return (u32::from(base) * 4 + sub, v.tone as u8);
    }
    if lower.is_ascii() {
        return (u32::from(lower) * 4, 0);
    }
    // Ký tự ngoài bảng chữ cái tiếng Việt xếp sau, theo mã Unicode.
    (0x1_0000 + lower as u32, 0)
}

/// So sánh hai chuỗi theo thứ tự tiếng Việt: trước hết so chữ cái (không phân biệt hoa thường,
/// không xét dấu thanh), bằng nhau mới so dấu thanh (không, huyền, hỏi, ngã, sắc, nặng).
pub fn compare_vietnamese(a: &str, b: &str) -> Ordering {
    let ka: Vec<(u32, u8)> = a.chars().map(letter_rank).collect();
    let kb: Vec<(u32, u8)> = b.chars().map(letter_rank).collect();
    let primary = ka.iter().map(|k| k.0).cmp(kb.iter().map(|k| k.0));
    primary
        .then_with(|| ka.iter().map(|k| k.1).cmp(kb.iter().map(|k| k.1)))
        .then_with(|| a.cmp(b))
}

/// Sắp danh sách họ tên theo Tên, rồi Đệm, rồi Họ (thứ tự tiếng Việt). Dòng trống bị bỏ.
pub fn sort_names(lines: &[&str], descending: bool) -> Vec<String> {
    let mut names: Vec<(String, (String, String, String))> = lines
        .iter()
        .map(|l| clean_spaces(l))
        .filter(|l| !l.is_empty())
        .map(|l| {
            let parts = split_name(&l);
            (l, parts)
        })
        .collect();
    names.sort_by(|(la, (ha, da, ta)), (lb, (hb, db, tb))| {
        let order = compare_vietnamese(ta, tb)
            .then_with(|| compare_vietnamese(da, db))
            .then_with(|| compare_vietnamese(ha, hb))
            .then_with(|| la.cmp(lb));
        if descending {
            order.reverse()
        } else {
            order
        }
    });
    names.into_iter().map(|(l, _)| l).collect()
}
