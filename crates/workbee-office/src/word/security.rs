//! Bảo mật tài liệu Word (TLW_APPLYSECURITYSETTINGS): tác giả, tiêu đề, xoá thông tin cá nhân,
//! khoá chỉ đọc / chỉ khoá header-footer / mở khoá, có mật khẩu.
//!
//! Mật khẩu được băm như Word 2010+ (ECMA-376 phần 4 §2.15.1.28 và MS-OFFCRYPTO): khoá XOR 32 bit
//! kiểu cũ → chuỗi hex 8 ký tự (đảo byte) → UTF-16LE → SHA-512 có salt, lặp 100000 lần.

use base64::Engine;
use sha2::{Digest, Sha256, Sha384, Sha512};

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::props;
use crate::task::{Outcome, ProtectMode, SecurityOptions};
use crate::xml::{Element, Node};

use super::common::{body_mut, ensure_settings, main_part, part_dir, set_ordered, set_setting};
use super::schema;

const SPIN_COUNT: u32 = 100_000;
const ANONYMOUS_AUTHOR: &str = "Tác giả";

const INITIAL_CODE: [u16; 15] = [
    0xE1F0, 0x1D0F, 0xCC9C, 0x84C0, 0x110C, 0x0E10, 0xF1CE, 0x313E, 0x1872, 0xE139, 0xD40F, 0x84F9,
    0x280C, 0xA96A, 0x4EC3,
];

/// Cột đầu của ma trận mã hoá; 6 cột sau sinh bằng cách nhân đôi trong GF(2^16) với 0x1021.
const MATRIX_FIRST_COLUMN: [u16; 15] = [
    0xAEFC, 0x7B61, 0x4563, 0x0375, 0xD849, 0x6F45, 0xEB23, 0x47D3, 0xB861, 0x45A0, 0xAA51, 0x76B4,
    0x3730, 0x3331, 0x1021,
];

fn matrix(row: usize, bit: usize) -> u16 {
    let mut v = MATRIX_FIRST_COLUMN[row];
    for _ in 0..bit {
        v = if v & 0x8000 != 0 {
            (v << 1) ^ 0x1021
        } else {
            v << 1
        };
    }
    v
}

/// Byte "ANSI" của mật khẩu: byte thấp của mỗi ký tự, bằng 0 thì lấy byte cao (tối đa 15 ký tự).
fn ansi_bytes(password: &str) -> Vec<u8> {
    password
        .encode_utf16()
        .take(15)
        .map(|c| {
            let low = (c & 0xFF) as u8;
            if low != 0 {
                low
            } else {
                (c >> 8) as u8
            }
        })
        .collect()
}

/// Khoá 32 bit kiểu cũ của Word (word cao từ ma trận, word thấp là verifier).
pub fn legacy_key(password: &str) -> u32 {
    let bytes = ansi_bytes(password);
    if bytes.is_empty() {
        return 0;
    }
    let mut high = INITIAL_CODE[bytes.len() - 1];
    for (i, &b) in bytes.iter().enumerate() {
        let row = 15 - bytes.len() + i;
        for bit in 0..7 {
            if b & (1 << bit) != 0 {
                high ^= matrix(row, bit);
            }
        }
    }
    let rotate = |v: u16| ((v >> 14) & 1) | ((v << 1) & 0x7FFF);
    let mut low: u16 = 0;
    for &b in bytes.iter().rev() {
        low = rotate(low) ^ u16::from(b);
    }
    low = rotate(low) ^ (bytes.len() as u16) ^ 0xCE4B;
    (u32::from(high) << 16) | u32::from(low)
}

#[derive(Clone, Copy)]
enum Algo {
    Sha256,
    Sha384,
    Sha512,
}

fn digest(algo: Algo, parts: &[&[u8]]) -> Vec<u8> {
    fn run<D: Digest>(parts: &[&[u8]]) -> Vec<u8> {
        let mut h = D::new();
        for p in parts {
            h.update(p);
        }
        h.finalize().to_vec()
    }
    match algo {
        Algo::Sha256 => run::<Sha256>(parts),
        Algo::Sha384 => run::<Sha384>(parts),
        Algo::Sha512 => run::<Sha512>(parts),
    }
}

fn utf16le(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// Băm lặp: H0 = H(salt ‖ dữ liệu), Hi+1 = H(Hi ‖ i dạng u32 little-endian).
fn spin_hash(algo: Algo, data: &[u8], salt: &[u8], spin: u32) -> Vec<u8> {
    let mut h = digest(algo, &[salt, data]);
    for i in 0..spin {
        h = digest(algo, &[&h, &i.to_le_bytes()]);
    }
    h
}

/// Dữ liệu đưa vào hàm băm theo cách của Word: hex 8 ký tự HOA của khoá cũ đã đảo byte, UTF-16LE.
fn word_password_input(password: &str) -> Vec<u8> {
    utf16le(&format!("{:08X}", legacy_key(password).swap_bytes()))
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn unb64(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD
        .decode(s.trim())
        .ok()
}

/// `w:documentProtection` có mật khẩu (dạng Word 2010+: rsaAES, SHA-512).
fn protection_element(edit: &str, password: &str) -> Result<Element> {
    let mut e = Element::new("w:documentProtection")
        .with_attr("w:edit", edit)
        .with_attr("w:enforcement", "1");
    if !password.is_empty() {
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt)
            .map_err(|e| OfficeError::Invalid(format!("Không tạo được salt ngẫu nhiên: {e}")))?;
        let hash = spin_hash(
            Algo::Sha512,
            &word_password_input(password),
            &salt,
            SPIN_COUNT,
        );
        e.set_attr("w:cryptProviderType", "rsaAES");
        e.set_attr("w:cryptAlgorithmClass", "hash");
        e.set_attr("w:cryptAlgorithmType", "typeAny");
        e.set_attr("w:cryptAlgorithmSid", "14");
        e.set_attr("w:cryptSpinCount", SPIN_COUNT.to_string());
        e.set_attr("w:hash", b64(&hash));
        e.set_attr("w:salt", b64(&salt));
    }
    Ok(e)
}

/// Kết quả kiểm mật khẩu với khoá đang có trong file.
#[derive(Debug, PartialEq, Eq)]
enum Check {
    Ok,
    Wrong,
    /// Thuật toán không hỗ trợ kiểm (ví dụ SHA-1): không xác minh được.
    Unknown,
}

fn verify(protection: &Element, password: &str) -> Check {
    let hash = protection
        .attr_local("hash")
        .or_else(|| protection.attr_local("hashValue"));
    let salt = protection
        .attr_local("salt")
        .or_else(|| protection.attr_local("saltValue"));
    let (Some(hash), Some(salt)) = (hash.and_then(unb64), salt.and_then(unb64)) else {
        // Khoá không mật khẩu: ai cũng gỡ được.
        return Check::Ok;
    };
    let spin = protection
        .attr_local("cryptSpinCount")
        .or_else(|| protection.attr_local("spinCount"))
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(SPIN_COUNT);
    let algo = match (
        protection.attr_local("cryptAlgorithmSid"),
        protection
            .attr_local("algorithmName")
            .map(str::to_ascii_uppercase)
            .as_deref(),
    ) {
        (Some("12"), _) | (_, Some("SHA-256")) => Algo::Sha256,
        (Some("13"), _) | (_, Some("SHA-384")) => Algo::Sha384,
        (Some("14"), _) | (_, Some("SHA-512")) => Algo::Sha512,
        _ => return Check::Unknown,
    };
    // WHY thử hai cách: dạng `cryptAlgorithmSid` băm qua khoá cũ; một số phần mềm ghi dạng
    // `algorithmName` băm thẳng mật khẩu UTF-16.
    let candidates = [word_password_input(password), utf16le(password)];
    if candidates
        .iter()
        .any(|data| spin_hash(algo, data, &salt, spin) == hash)
    {
        Check::Ok
    } else {
        Check::Wrong
    }
}

fn is_enforced(p: &Element) -> bool {
    matches!(p.attr_local("enforcement"), Some("1" | "true" | "on"))
}

/// Bỏ vùng cho phép sửa của "mọi người" trong thân (DeleteAllEditableRanges(-1)).
fn remove_everyone_ranges(body: &mut Element) -> usize {
    let ids: Vec<String> = body
        .descendants("permStart")
        .iter()
        .filter(|p| p.attr_local("edGrp") == Some("everyone"))
        .filter_map(|p| p.attr_local("id").map(str::to_string))
        .collect();
    if ids.is_empty() {
        return 0;
    }
    fn strip(e: &mut Element, ids: &[String]) {
        e.children.retain(|n| {
            !matches!(n, Node::Element(c) if matches!(c.local(), "permStart" | "permEnd")
                && c.attr_local("id").is_some_and(|id| ids.iter().any(|x| x == id)))
        });
        for c in e.elements_mut() {
            strip(c, ids);
        }
    }
    strip(body, &ids);
    ids.len()
}

/// Cho mọi người sửa toàn bộ thân (vùng permStart…permEnd bao cả thân); header/footer vẫn khoá.
fn add_everyone_range(body: &mut Element) {
    let mut max_id = 0i64;
    body.walk(&mut |e| {
        if matches!(e.local(), "permStart" | "bookmarkStart") {
            if let Some(id) = e.attr_local("id").and_then(|v| v.parse::<i64>().ok()) {
                max_id = max_id.max(id);
            }
        }
    });
    let id = (max_id + 1000).to_string();
    let end_at = body
        .children
        .iter()
        .position(|n| matches!(n, Node::Element(e) if e.local() == "sectPr"))
        .unwrap_or(body.children.len());
    body.children.insert(
        end_at,
        Node::Element(Element::new("w:permEnd").with_attr("w:id", id.clone())),
    );
    body.children.insert(
        0,
        Node::Element(
            Element::new("w:permStart")
                .with_attr("w:id", id)
                .with_attr("w:edGrp", "everyone"),
        ),
    );
}

/// Đổi tên người bình luận / người sửa (w:author, w:initials) thành tên chung.
fn anonymize_authors(pkg: &mut Package, main: &str) -> Result<usize> {
    let dir = part_dir(main).to_string();
    let parts: Vec<String> = pkg
        .part_names()
        .filter(|n| {
            n.starts_with(&format!("{dir}/")) && n.ends_with(".xml") && !n.contains("/_rels/")
        })
        .map(str::to_string)
        .collect();
    let mut changed = 0;
    for part in parts {
        let Ok(mut doc) = pkg.xml(&part) else {
            continue;
        };
        let mut n = 0;
        doc.root.walk_mut(&mut |e| {
            for (k, v) in e.attrs.iter_mut() {
                let local = crate::xml::local(k);
                if local == "author" && v != ANONYMOUS_AUTHOR {
                    *v = ANONYMOUS_AUTHOR.to_string();
                    n += 1;
                } else if local == "initials" && v != "TG" {
                    *v = "TG".to_string();
                    n += 1;
                } else if local == "userId" || local == "providerId" {
                    v.clear();
                    n += 1;
                }
            }
        });
        if n > 0 {
            pkg.set_xml(&part, &doc);
            changed += n;
        }
    }
    Ok(changed)
}

pub fn security(pkg: &mut Package, o: &SecurityOptions) -> Result<Outcome> {
    let main = main_part(pkg)?;
    let settings = ensure_settings(pkg, &main)?;
    let current = pkg
        .xml(&settings)?
        .root
        .child("documentProtection")
        .cloned();
    // Như bản gốc: đang khoá mà muốn đổi trạng thái khoá thì phải đúng mật khẩu cũ.
    if o.protect != ProtectMode::Keep {
        if let Some(p) = current.as_ref().filter(|p| is_enforced(p)) {
            if verify(p, &o.password) == Check::Wrong {
                return Err(OfficeError::Invalid(
                    "Mật khẩu không đúng: tài liệu đang bị khoá bằng mật khẩu khác.".into(),
                ));
            }
        }
    }
    let mut notes = Vec::new();
    if o.clean_metadata {
        props::clean_personal_info(pkg, !o.author.trim().is_empty())?;
        let n = anonymize_authors(pkg, &main)?;
        pkg.edit_xml(&settings, |s| {
            set_setting(&mut s.root, "removePersonalInformation", true);
            set_setting(&mut s.root, "removeDateAndTime", true);
            Ok(())
        })?;
        notes.push(format!(
            "xoá thông tin cá nhân ({n} tên người sửa/bình luận)"
        ));
    }
    if props::set_author_title(pkg, &o.author, &o.title)? {
        notes.push("đặt tác giả/tiêu đề".to_string());
    }
    match o.protect {
        ProtectMode::Keep => {}
        ProtectMode::Unlock => {
            pkg.edit_xml(&settings, |s| {
                s.root.remove_children(&["documentProtection"]);
                Ok(())
            })?;
            pkg.edit_xml(&main, |doc| {
                remove_everyone_ranges(body_mut(doc)?);
                Ok(())
            })?;
            notes.push("mở khoá hoàn toàn".to_string());
        }
        ProtectMode::HeaderFooterOnly | ProtectMode::ReadOnly => {
            let header_only = o.protect == ProtectMode::HeaderFooterOnly;
            pkg.edit_xml(&main, |doc| {
                let body = body_mut(doc)?;
                remove_everyone_ranges(body);
                if header_only {
                    add_everyone_range(body);
                }
                Ok(())
            })?;
            let protection = protection_element("readOnly", &o.password)?;
            pkg.edit_xml(&settings, |s| {
                set_ordered(&mut s.root, protection, schema::SETTINGS);
                Ok(())
            })?;
            let with_pw = if o.password.is_empty() {
                "không mật khẩu"
            } else {
                "có mật khẩu"
            };
            notes.push(if header_only {
                format!("khoá đầu trang/chân trang, vẫn cho sửa nội dung ({with_pw})")
            } else {
                format!("khoá chỉ xem ({with_pw})")
            });
        }
    }
    if notes.is_empty() {
        return Ok(Outcome::unchanged("Không có thay đổi nào được chọn."));
    }
    Ok(Outcome::modified(format!("Đã {}.", notes.join(", "))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_key_matches_spec_example() {
        // ECMA-376 phần 4: mật khẩu "Example" có khoá 0x64CEED7E (đảo byte: 7EEDCE64).
        assert_eq!(legacy_key("Example"), 0x64CE_ED7E);
        assert_eq!(
            format!("{:08X}", legacy_key("Example").swap_bytes()),
            "7EEDCE64"
        );
        assert_eq!(legacy_key(""), 0);
    }

    #[test]
    fn matrix_generation_matches_known_rows() {
        let row15: Vec<u16> = (0..7).map(|b| matrix(14, b)).collect();
        assert_eq!(
            row15,
            [0x1021, 0x2042, 0x4084, 0x8108, 0x1231, 0x2462, 0x48C4]
        );
        let row1: Vec<u16> = (0..7).map(|b| matrix(0, b)).collect();
        assert_eq!(
            row1,
            [0xAEFC, 0x4DD9, 0x9BB2, 0x2745, 0x4E8A, 0x9D14, 0x2A09]
        );
    }

    #[test]
    fn protection_round_trips_with_verify() {
        let p = protection_element("readOnly", "MậtKhẩu123").unwrap();
        assert_eq!(verify(&p, "MậtKhẩu123"), Check::Ok);
        assert_eq!(verify(&p, "sai"), Check::Wrong);
        let open = protection_element("readOnly", "").unwrap();
        assert_eq!(verify(&open, "gì cũng được"), Check::Ok);
    }
}
