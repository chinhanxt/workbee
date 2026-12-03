//! Đổi số đọc thành chữ trong bản chép lời về chữ số: "một nghìn chín trăm bảy tám" → 1978,
//! "hai mươi mốt" → 21, "một triệu hai" → 1.200.000, "năm mươi phần trăm" → 50%, "ngày hai mươi tháng mười hai" →
//! "ngày 20 tháng 12". Bằng luật (không AI) nên không thêm bớt chữ nào khác.
//!
//! Thận trọng với từ hai nghĩa: số nhỏ đứng một mình ("một số nước", "ba người", "hai năm") giữ nguyên chữ;
//! chỉ đổi khi cụm có từ hàng (mươi, trăm, nghìn…), hoặc đứng sau "ngày/tháng", hoặc trước "phần trăm".

/// Một từ trong câu: phần chữ để so (chữ thường) + phần dấu câu dính sau.
struct Tok<'a> {
    raw: &'a str,
    word: String,
    /// Có dấu câu dính sau (",", ".", ";"…): cụm số dừng ở đây.
    stop: bool,
}

fn digit(w: &str) -> Option<u64> {
    Some(match w {
        "không" => 0,
        "một" => 1,
        "hai" => 2,
        "ba" => 3,
        "bốn" => 4,
        "năm" => 5,
        "sáu" => 6,
        "bảy" | "bẩy" => 7,
        "tám" => 8,
        "chín" => 9,
        _ => return None,
    })
}

/// Chữ số đứng sau "mươi/mười": có thêm cách đọc mốt, tư, lăm, nhăm.
fn unit_after_tens(w: &str) -> Option<u64> {
    match w {
        "mốt" => Some(1),
        "tư" => Some(4),
        "lăm" | "nhăm" => Some(5),
        "một" => Some(1),
        "không" => None,
        _ => digit(w).filter(|d| *d > 0),
    }
}

fn scale(w: &str) -> Option<u64> {
    match w {
        "nghìn" | "ngàn" => Some(1_000),
        "triệu" => Some(1_000_000),
        "tỷ" | "tỉ" => Some(1_000_000_000),
        _ => None,
    }
}

/// Đọc một nhóm 0–999 bắt đầu ở `i`. Trả (giá trị, số từ đã đọc, có từ hàng không).
fn group(t: &[Tok], i: usize) -> Option<(u64, usize, bool)> {
    let w = |k: usize| t.get(i + k).map(|x| x.word.as_str());
    let stop = |k: usize| t.get(i + k).is_some_and(|x| x.stop);
    let mut n = 0usize;
    let mut value = 0u64;
    let mut marked = false;
    // hàng trăm: D trăm
    if let (Some(d), Some("trăm")) = (w(0).and_then(digit), w(1)) {
        if !stop(0) {
            value = d * 100;
            n = 2;
            marked = true;
            if stop(1) {
                return Some((value, n, marked));
            }
        }
    }
    // hàng chục
    match (w(n), w(n + 1)) {
        (Some("linh" | "lẻ"), Some(u)) if n > 0 && !stop(n) => {
            if let Some(d) = digit(u).filter(|d| *d > 0) {
                return Some((value + d, n + 2, true));
            }
        }
        (Some("mười"), next) => {
            value += 10;
            n += 1;
            marked = true;
            if !stop(n - 1) {
                if let Some(u) = next.and_then(unit_after_tens).filter(|u| *u != 1 || next == Some("một")) {
                    // "mười một" = 11; "mười mốt" không ai nói nhưng vẫn hiểu
                    value += u;
                    n += 1;
                } else if next == Some("mốt") {
                    value += 1;
                    n += 1;
                }
            }
            return Some((value, n, marked));
        }
        (Some(a), Some("mươi")) if !stop(n) => {
            if let Some(d) = digit(a).filter(|d| *d >= 2) {
                value += d * 10;
                n += 2;
                // "chín mươi chín mươi mốt" là 90, 91: chữ số mà ngay sau là "mươi" thuộc số kế tiếp.
                if !stop(n - 1) && w(n + 1) != Some("mươi") {
                    if let Some(u) = w(n).and_then(unit_after_tens) {
                        value += u;
                        n += 1;
                    }
                }
                return Some((value, n, true));
            }
        }
        // kiểu nói "chín trăm bảy tám" = 978 (chỉ ngay sau "trăm", đúng hai chữ số liền nhau)
        (Some(a), Some(b)) if n > 0 && !stop(n) => {
            if let (Some(x), Some(y)) = (digit(a).filter(|x| *x >= 1), unit_after_tens(b).or(digit(b))) {
                let third_is_digit = w(n + 2).is_some_and(|c| digit(c).is_some() || c == "mươi") && !stop(n + 1);
                if !third_is_digit {
                    return Some((value + x * 10 + y, n + 2, true));
                }
            }
        }
        _ => {}
    }
    if n > 0 {
        return Some((value, n, marked));
    }
    // một chữ số đơn lẻ (chỉ dùng được trước từ hàng nghìn/triệu/tỷ, "phẩy", "phần trăm")
    w(0).and_then(digit).map(|d| (d, 1, false))
}

/// Đọc cả số bắt đầu ở `i`: các nhóm nối bằng nghìn/triệu/tỷ. Trả (giá trị, số từ, có từ hàng).
fn number(t: &[Tok], i: usize) -> Option<(u64, usize, bool)> {
    let mut total = 0u64;
    let mut at = i;
    let mut marked = false;
    let mut last_scale = u64::MAX;
    while let Some((g, n, m)) = group(t, at) {
        let after = at + n;
        let sc = t.get(after).filter(|_| !t[after - 1].stop).and_then(|x| scale(&x.word));
        match sc {
            Some(s) if s < last_scale => {
                total += g.max(1) * s;
                marked = true;
                last_scale = s;
                at = after + 1;
                if t[after].stop {
                    break;
                }
                // "một triệu hai" = 1.200.000; "ba nghìn rưỡi" = 3.500
                if let Some(x) = t.get(at) {
                    let tail_end = t.get(at + 1).is_none_or(|y| scale(&y.word).is_none() && digit(&y.word).is_none() && y.word != "trăm" && y.word != "mươi");
                    if x.word == "rưỡi" || x.word == "rưởi" {
                        total += s / 2;
                        at += 1;
                        break;
                    }
                    if let Some(d) = digit(&x.word).filter(|d| *d > 0) {
                        if tail_end && s >= 1_000 {
                            total += d * s / 10;
                            at += 1;
                            break;
                        }
                    }
                }
                // "hai nghìn không trăm hai mươi sáu"
                if t.get(at).is_some_and(|x| x.word == "không") && t.get(at + 1).is_some_and(|x| x.word == "trăm") {
                    at += 2;
                    if let Some((g2, n2, _)) = group(t, at) {
                        total += g2;
                        at += n2;
                    }
                    break;
                }
            }
            _ => {
                if at == i {
                    total = g;
                    marked = m;
                    at = after;
                } else if m || g > 0 {
                    // nhóm cuối sau nghìn/triệu: "hai nghìn hai mươi sáu"
                    total += g;
                    at = after;
                }
                break;
            }
        }
    }
    (at > i).then_some((total, at - i, marked))
}

fn group_digits(n: u64) -> String {
    let s = n.to_string();
    if n < 10_000 {
        return s; // năm, số nhỏ: không chấm
    }
    let mut out = String::new();
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn tokens(text: &str) -> Vec<Tok<'_>> {
    text.split(' ')
        .filter(|w| !w.is_empty())
        .map(|raw| {
            let core = raw.trim_end_matches(|c: char| !c.is_alphanumeric());
            Tok { raw, word: core.to_lowercase(), stop: core.len() < raw.len() }
        })
        .collect()
}

/// Đổi các cụm số trong một đoạn chép lời.
pub fn digits_in(text: &str) -> String {
    let t = tokens(text);
    let mut out: Vec<String> = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        let before = i.checked_sub(1).map(|k| t[k].word.as_str()).filter(|_| i > 0 && !t[i - 1].stop);
        let date_word = matches!(before, Some("ngày" | "tháng" | "mùng" | "mồng"));
        if let Some((value, n, marked)) = number(&t, i) {
            let mut used = n;
            let mut text_value = group_digits(value);
            // phần thập phân: "ba phẩy năm" = 3,5
            let last = i + n - 1;
            if !t[last].stop && t.get(last + 1).is_some_and(|x| x.word == "phẩy") {
                let mut decimals = String::new();
                let mut k = last + 2;
                while let Some(d) = t.get(k).and_then(|x| digit(&x.word)) {
                    decimals.push_str(&d.to_string());
                    k += 1;
                    if t[k - 1].stop {
                        break;
                    }
                }
                if !decimals.is_empty() {
                    text_value = format!("{text_value},{decimals}");
                    used = k - i;
                }
            }
            let decimal = text_value.contains(',');
            let end = i + used - 1;
            let percent = !t[end].stop && t.get(end + 1).is_some_and(|x| x.word == "phần") && t.get(end + 2).is_some_and(|x| x.word == "trăm");
            // Số đơn sau "ngày/tháng" dễ nhầm ("mỗi ngày một số", "hàng tháng một lần"): chỉ đổi khi đúng dạng ngày tháng.
            let next = t.get(i + used).filter(|_| !t[i + used - 1].stop).map(|x| x.word.as_str());
            let shaped = used >= 2
                || match before {
                    Some("tháng") => next.is_none() || next == Some("năm"),
                    _ => next == Some("tháng"),
                };
            let ok_date = date_word
                && shaped
                && match before {
                    Some("tháng") => (1..=12).contains(&value),
                    _ => (1..=31).contains(&value),
                };
            // "mười" đứng một mình giữ chữ; từ 11 trở lên hoặc có từ hàng thì đổi
            let worth = (marked && (value >= 11 || used >= 2)) || decimal || percent || ok_date;
            if worth {
                let mut piece = text_value;
                let mut last_tok = &t[end];
                if percent {
                    piece.push('%');
                    used += 2;
                    last_tok = &t[i + used - 1];
                }
                // giữ dấu câu dính sau từ cuối của cụm
                let tail = &last_tok.raw[last_tok.raw.trim_end_matches(|c: char| !c.is_alphanumeric()).len()..];
                out.push(format!("{piece}{tail}"));
                i += used;
                continue;
            }
        }
        out.push(t[i].raw.to_string());
        i += 1;
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::digits_in as d;

    #[test]
    fn years_and_dates() {
        assert_eq!(d("hòa ước một nghìn chín trăm bảy tám bình thường"), "hòa ước 1978 bình thường");
        assert_eq!(d("thập niên một nghìn chín trăm bảy mươi, cách mạng"), "thập niên 1970, cách mạng");
        assert_eq!(d("năm hai nghìn không trăm hai mươi sáu"), "năm 2026");
        assert_eq!(d("năm hai nghìn hai mươi sáu"), "năm 2026");
        assert_eq!(d("ngày hai mươi tháng mười hai năm hai nghìn không trăm hai mươi sáu"), "ngày 20 tháng 12 năm 2026");
        assert_eq!(d("họp ngày mười lăm tháng ba"), "họp ngày 15 tháng 3");
        assert_eq!(d("hạn chót ngày năm tháng một"), "hạn chót ngày 5 tháng 1");
    }

    #[test]
    fn counts_money_percent() {
        assert_eq!(d("chuỗi mười lăm trận toàn thắng"), "chuỗi 15 trận toàn thắng");
        assert_eq!(d("tỷ số hai mươi mốt, hai mươi"), "tỷ số 21, 20");
        assert_eq!(d("kinh phí một triệu hai đồng"), "kinh phí 1.200.000 đồng");
        assert_eq!(d("ba trăm năm mươi triệu đồng"), "350.000.000 đồng");
        assert_eq!(d("hai mươi lăm nghìn người"), "25.000 người");
        assert_eq!(d("tăng năm mươi phần trăm"), "tăng 50%");
        assert_eq!(d("đạt năm phần trăm."), "đạt 5%.");
        assert_eq!(d("lãi ba phẩy năm phần trăm"), "lãi 3,5%");
        assert_eq!(d("một trăm linh năm hộ"), "105 hộ");
        assert_eq!(d("hai mươi tư giờ"), "24 giờ");
    }

    #[test]
    fn ordinary_words_stay() {
        for s in [
            "một số nước không được lên bục",
            "hai năm qua ba người đã làm",
            "mười phân vẹn mười",
            "không có ai tư vấn",
            "bảy giờ sáng",
            "người bệnh cũng đã từng tới nigeria",
        ] {
            assert_eq!(d(s), s);
        }
        assert_eq!(d("một trăm năm cô đơn"), "100 năm cô đơn");
        assert_eq!(d("năm nay tháng năm mưa nhiều"), "năm nay tháng năm mưa nhiều");
        assert_eq!(d("mỗi ngày một số nước"), "mỗi ngày một số nước");
        assert_eq!(d("hàng tháng một lần"), "hàng tháng một lần");
        assert_eq!(d("ngày một tăng"), "ngày một tăng");
        assert_eq!(d("chín mươi chín mươi mốt"), "90 91");
        assert_eq!(d("bảy mươi hai bảy mươi ba"), "72 73");
        assert_eq!(d("hạn ngày mười tháng năm năm hai nghìn hai mươi bảy"), "hạn ngày 10 tháng 5 năm 2027");
    }

    #[test]
    fn punctuation_and_capitals_survive() {
        assert_eq!(d("Hai mươi người đến. Mười tám người về;"), "20 người đến. 18 người về;");
    }
}
