//! Ngày tháng viết bằng chữ theo thể thức văn bản hành chính (NĐ 30/2020/NĐ-CP).

use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{OfficeError, Result};

/// Ngày hôm nay theo giờ Việt Nam (UTC+7): (ngày, tháng, năm).
pub fn today_vietnam() -> (u32, u32, i64) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    civil_from_days((secs + 7 * 3600).div_euclid(86_400))
}

/// Số ngày kể từ 1970-01-01 → (ngày, tháng, năm) theo lịch Gregory (thuật toán của H. Hinnant).
fn civil_from_days(days: i64) -> (u32, u32, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (d, m, y)
}

fn days_in_month(month: u32, year: i64) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

/// Đọc "dd/mm/yyyy" (chấp nhận `-` và `.`); chuỗi rỗng là hôm nay.
fn parse_date(input: &str) -> Result<(u32, u32, i64)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(today_vietnam());
    }
    let parts: Vec<&str> = trimmed.split(['/', '-', '.']).map(str::trim).collect();
    let invalid =
        || OfficeError::Invalid(format!("\"{trimmed}\" không phải ngày dạng dd/mm/yyyy."));
    if parts.len() != 3 {
        return Err(invalid());
    }
    let day: u32 = parts[0].parse().map_err(|_| invalid())?;
    let month: u32 = parts[1].parse().map_err(|_| invalid())?;
    let mut year: i64 = parts[2].parse().map_err(|_| invalid())?;
    if parts[2].len() <= 2 {
        year += 2000;
    }
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(month, year) {
        return Err(invalid());
    }
    Ok((day, month, year))
}

/// "ngày 30 tháng 11 năm 2026". Theo NĐ30, ngày dưới 10 và tháng dưới 3 thêm số 0 phía trước
/// ("ngày 05 tháng 02 năm 2026").
pub fn date_text(input: &str) -> Result<String> {
    let (day, month, year) = parse_date(input)?;
    let day = if day < 10 {
        format!("0{day}")
    } else {
        day.to_string()
    };
    let month = if month < 3 {
        format!("0{month}")
    } else {
        month.to_string()
    };
    Ok(format!("ngày {day} tháng {month} năm {year}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1, 1, 1970));
        assert_eq!(civil_from_days(20_787), (30, 11, 2026));
        assert_eq!(civil_from_days(11_016), (29, 2, 2000));
    }
}
