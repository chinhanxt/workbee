//! Đọc số thành chữ tiếng Việt, theo cách đọc của hàm DocSo trong add-in Excel:
//! "mốt" (21), "lăm" (15), "linh" (105), "nghìn", nhóm cách nhau bằng dấu phẩy.

use crate::error::{OfficeError, Result};

const DIGITS: [&str; 10] = [
    "không", "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín",
];

/// Tuỳ chọn đọc số.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NumberWords {
    /// Thêm " đồng" vào cuối.
    pub currency: bool,
    /// Thêm " chẵn" khi số không có phần lẻ (chỉ khi `currency`).
    pub chan: bool,
}

/// Đọc nhóm ba chữ số `h t u`. `full`: nhóm không đứng đầu, phải đọc cả "không trăm"/"linh".
fn read_group(h: usize, t: usize, u: usize, full: bool) -> String {
    let mut words: Vec<&str> = Vec::new();
    if full || h > 0 {
        words.push(DIGITS[h]);
        words.push("trăm");
    }
    match t {
        0 => {
            if u > 0 && (full || h > 0) {
                words.push("linh");
            }
        }
        1 => words.push("mười"),
        _ => {
            words.push(DIGITS[t]);
            words.push("mươi");
        }
    }
    match u {
        0 => {}
        1 if t > 1 => words.push("mốt"),
        5 if t > 0 => words.push("lăm"),
        _ => words.push(DIGITS[u]),
    }
    words.join(" ")
}

/// Tên đơn vị của nhóm thứ `index` (0 = hàng đơn vị): nghìn, triệu, tỷ, nghìn tỷ, triệu tỷ, tỷ tỷ...
fn group_unit(index: usize) -> String {
    let base = match index % 3 {
        1 => "nghìn",
        2 => "triệu",
        _ => "",
    };
    let billions = index / 3;
    let mut parts: Vec<&str> = Vec::new();
    if !base.is_empty() {
        parts.push(base);
    }
    parts.extend(std::iter::repeat_n("tỷ", billions));
    parts.join(" ")
}

/// Đọc phần nguyên (chuỗi chữ số, không dấu) thành chữ thường, chưa viết hoa.
fn read_integer(digits: &str) -> String {
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return DIGITS[0].to_string();
    }
    let values: Vec<usize> = digits.bytes().map(|b| (b - b'0') as usize).collect();
    // Tách thành nhóm 3 chữ số tính từ phải.
    let mut groups: Vec<[usize; 3]> = Vec::new();
    let mut end = values.len();
    while end > 0 {
        let start = end.saturating_sub(3);
        let mut g = [0usize; 3];
        for (k, v) in values[start..end].iter().rev().enumerate() {
            g[2 - k] = *v;
        }
        groups.push(g);
        end = start;
    }
    let count = groups.len();
    let mut parts: Vec<String> = Vec::new();
    for index in (0..count).rev() {
        let [h, t, u] = groups[index];
        // WHY bỏ nhóm toàn 0: mỗi nhóm mang đủ đơn vị của nó ("triệu tỷ", "tỷ tỷ"), nên nhóm
        // rỗng không cần đọc ("một tỷ" chứ không phải "một tỷ, không trăm triệu...").
        if h == 0 && t == 0 && u == 0 {
            continue;
        }
        let full = index != count - 1;
        let mut text = read_group(h, t, u, full);
        let unit = group_unit(index);
        if !unit.is_empty() {
            text.push(' ');
            text.push_str(&unit);
        }
        parts.push(text);
    }
    parts.join(", ")
}

/// Đọc phần thập phân: một hoặc hai chữ số không có số 0 đầu đọc như một số ("25" → "hai mươi lăm"),
/// còn lại đọc từng chữ số.
fn read_fraction(digits: &str) -> String {
    if digits.len() <= 2 && !digits.starts_with('0') {
        return read_integer(digits);
    }
    digits
        .bytes()
        .map(|b| DIGITS[(b - b'0') as usize])
        .collect::<Vec<_>>()
        .join(" ")
}

/// Tách chuỗi số người dùng nhập thành (âm, phần nguyên, phần thập phân).
/// Kiểu Việt Nam: `.` phân cách nghìn, `,` là dấu thập phân ("1.234.567,5"). Nếu có cả hai thì dấu
/// đứng sau cùng là dấu thập phân; nhiều dấu `,` (kiểu "1,234,567") là phân cách nghìn.
fn parse(input: &str) -> Result<(bool, String, String)> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '_')
        .collect();
    let (negative, body) = match cleaned.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, cleaned.trim_start_matches('+').to_string()),
    };
    if body.is_empty()
        || !body
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    {
        return Err(OfficeError::Invalid(format!(
            "\"{}\" không phải là số.",
            input.trim()
        )));
    }
    let dots = body.matches('.').count();
    let commas = body.matches(',').count();
    let decimal_sep = match (dots, commas) {
        (0, 0) => None,
        (_, 0) if dots == 1 && body.split('.').nth(1).is_some_and(|f| f.len() != 3) => Some('.'),
        (_, 0) => None,
        (0, 1) => Some(','),
        (0, _) => None,
        _ => {
            let last_dot = body.rfind('.').unwrap_or(0);
            let last_comma = body.rfind(',').unwrap_or(0);
            Some(if last_comma > last_dot { ',' } else { '.' })
        }
    };
    let (int_part, frac_part) = match decimal_sep {
        Some(sep) => {
            let index = body.rfind(sep).expect("có dấu thập phân");
            (&body[..index], &body[index + 1..])
        }
        None => (body.as_str(), ""),
    };
    let int_digits: String = int_part.chars().filter(char::is_ascii_digit).collect();
    if frac_part.contains(['.', ',']) {
        return Err(OfficeError::Invalid(format!(
            "\"{}\" không phải là số.",
            input.trim()
        )));
    }
    let int_digits = if int_digits.is_empty() {
        "0".to_string()
    } else {
        int_digits
    };
    let frac = frac_part.trim_end_matches('0').to_string();
    Ok((negative, int_digits, frac))
}

/// Đọc một số thành chữ, viết hoa chữ đầu: "1234567" → "Một triệu, hai trăm ba mươi bốn nghìn,
/// năm trăm sáu mươi bảy". Nhận số âm, phân cách nghìn và phần thập phân ("phẩy").
pub fn number_to_words(input: &str, options: NumberWords) -> Result<String> {
    let (negative, int_digits, frac) = parse(input)?;
    let mut text = read_integer(&int_digits);
    if !frac.is_empty() {
        text.push_str(" phẩy ");
        text.push_str(&read_fraction(&frac));
    }
    let is_zero = int_digits.trim_start_matches('0').is_empty() && frac.is_empty();
    if negative && !is_zero {
        text = format!("âm {text}");
    }
    if options.currency {
        text.push_str(" đồng");
        if options.chan && frac.is_empty() {
            text.push_str(" chẵn");
        }
    }
    let mut chars = text.chars();
    Ok(match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => text,
    })
}
