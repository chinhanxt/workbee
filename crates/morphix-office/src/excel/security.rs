//! Bảo mật workbook: tác giả/tiêu đề, xoá thông tin cá nhân, khoá/mở khoá
//! (thay `_TLE_APPLYSECURITYTOWORKBOOK` của bản AutoIt).

use base64::Engine;
use sha2::{Digest, Sha512};

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::props;
use crate::task::{Outcome, ProtectMode, SecurityOptions};
use crate::xml::Element;

use super::schema::{STYLESHEET, WORKBOOK, WORKSHEET, XF};
use super::sheets::{list_sheets, workbook_part};
use super::styles::styles_part;

/// Số vòng băm Excel 2013+ dùng mặc định.
pub const SPIN_COUNT: u32 = 100_000;
const ANONYMOUS: &str = "Tác giả";

/// Mật khẩu đã băm theo chuẩn của Excel 2013+ (ECMA-376 phần "Agile" cho bảo vệ sheet/workbook).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordHash {
    pub hash: String,
    pub salt: String,
    pub spin_count: u32,
}

/// Băm mật khẩu: H0 = SHA512(salt ‖ UTF-16LE(mật khẩu)), Hn = SHA512(Hn-1 ‖ n dạng u32 LE).
pub fn hash_password(password: &str, salt: &[u8], spin_count: u32) -> PasswordHash {
    let mut hasher = Sha512::new();
    hasher.update(salt);
    for unit in password.encode_utf16() {
        hasher.update(unit.to_le_bytes());
    }
    let mut hash = hasher.finalize();
    for i in 0..spin_count {
        let mut hasher = Sha512::new();
        hasher.update(hash);
        hasher.update(i.to_le_bytes());
        hash = hasher.finalize();
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    PasswordHash {
        hash: b64.encode(hash),
        salt: b64.encode(salt),
        spin_count,
    }
}

fn new_password_hash(password: &str) -> Result<Option<PasswordHash>> {
    if password.is_empty() {
        return Ok(None);
    }
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt)
        .map_err(|e| OfficeError::Invalid(format!("Không tạo được muối mật khẩu: {e}")))?;
    Ok(Some(hash_password(password, &salt, SPIN_COUNT)))
}

/// Áp tác giả/tiêu đề, xoá thông tin cá nhân và chế độ khoá.
pub fn security(pkg: &mut Package, o: &SecurityOptions) -> Result<Outcome> {
    let mut done = Vec::new();
    if props::set_author_title(pkg, &o.author, &o.title)? {
        done.push("đặt tác giả/tiêu đề");
    }
    if o.clean_metadata {
        props::clean_personal_info(pkg, !o.author.trim().is_empty())?;
        anonymize_comment_authors(pkg)?;
        done.push("xoá thông tin cá nhân");
    }
    match o.protect {
        ProtectMode::Keep => {}
        ProtectMode::Unlock => {
            unlock(pkg)?;
            done.push("mở khoá toàn bộ");
        }
        ProtectMode::HeaderFooterOnly => {
            let hash = new_password_hash(&o.password)?;
            protect_workbook(pkg, hash.as_ref())?;
            done.push("khoá cấu trúc workbook");
        }
        ProtectMode::ReadOnly => {
            let hash = new_password_hash(&o.password)?;
            lock_read_only(pkg, hash.as_ref())?;
            done.push("khoá chỉ xem");
        }
    }
    if done.is_empty() {
        return Ok(Outcome::unchanged("Không có thiết lập bảo mật nào cần đổi."));
    }
    let mut message = format!("Đã {}.", done.join(", "));
    if matches!(o.protect, ProtectMode::ReadOnly | ProtectMode::HeaderFooterOnly) && o.password.is_empty() {
        message.push_str(" Không đặt mật khẩu nên ai cũng gỡ khoá được.");
    }
    Ok(Outcome::modified(message))
}

/// Tên tác giả bình luận (kiểu cũ) và người bình luận (kiểu mới) thành "Tác giả".
fn anonymize_comment_authors(pkg: &mut Package) -> Result<()> {
    let names: Vec<String> = pkg
        .part_names()
        .filter(|n| {
            let file = n.rsplit('/').next().unwrap_or(n);
            n.starts_with("xl/") && file.starts_with("comments") && file.ends_with(".xml")
        })
        .map(str::to_string)
        .collect();
    for part in names {
        pkg.edit_xml(&part, |doc| {
            if let Some(authors) = doc.root.child_mut("authors") {
                for author in authors.elements_mut().filter(|e| e.local() == "author") {
                    author.set_text(ANONYMOUS);
                }
            }
            Ok(())
        })?;
    }
    let persons: Vec<String> = pkg
        .part_names()
        .filter(|n| n.starts_with("xl/persons/") && n.ends_with(".xml"))
        .map(str::to_string)
        .collect();
    for part in persons {
        pkg.edit_xml(&part, |doc| {
            for person in doc.root.elements_mut().filter(|e| e.local() == "person") {
                person.set_attr("displayName", ANONYMOUS);
                person.remove_attr("userId");
                person.remove_attr("providerId");
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Bỏ mọi khoá sheet/workbook và tắt ẩn công thức (bản gốc đặt `FormulaHidden = False`).
fn unlock(pkg: &mut Package) -> Result<()> {
    for sheet in list_sheets(pkg)? {
        pkg.edit_xml(&sheet.part, |doc| {
            doc.root.remove_children(&["sheetProtection"]);
            Ok(())
        })?;
    }
    let wb = workbook_part(pkg)?;
    pkg.edit_xml(&wb, |doc| {
        doc.root.remove_children(&["workbookProtection"]);
        Ok(())
    })?;
    if let Some(part) = styles_part(pkg)? {
        pkg.edit_xml(&part, |doc| {
            if let Some(xfs) = doc.root.child_mut("cellXfs") {
                for xf in xfs.elements_mut().filter(|e| e.local() == "xf") {
                    if let Some(p) = xf.child_mut("protection") {
                        p.remove_attr("hidden");
                    }
                    super::sheets::drop_if_empty(xf, "protection");
                }
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Khoá cấu trúc workbook (không thêm/xoá/đổi tên sheet).
fn protect_workbook(pkg: &mut Package, hash: Option<&PasswordHash>) -> Result<()> {
    let wb = workbook_part(pkg)?;
    pkg.edit_xml(&wb, |doc| {
        doc.root.remove_children(&["workbookProtection"]);
        let mut protection = Element::new(doc.root.sibling_name("workbookProtection"));
        if let Some(h) = hash {
            protection.set_attr("workbookAlgorithmName", "SHA-512");
            protection.set_attr("workbookHashValue", h.hash.clone());
            protection.set_attr("workbookSaltValue", h.salt.clone());
            protection.set_attr("workbookSpinCount", h.spin_count.to_string());
        }
        protection.set_attr("lockStructure", "1");
        doc.root.insert_ordered(protection, WORKBOOK);
        Ok(())
    })
}

/// Khoá tuyệt đối như bản gốc: mọi ô bị khoá và ẩn công thức, mọi sheet bị khoá, không chọn được ô,
/// cấu trúc workbook bị khoá.
fn lock_read_only(pkg: &mut Package, hash: Option<&PasswordHash>) -> Result<()> {
    if let Some(part) = styles_part(pkg)? {
        pkg.edit_xml(&part, |doc| {
            let xfs = doc.root.child_or_insert_ordered("cellXfs", STYLESHEET);
            for xf in xfs.elements_mut().filter(|e| e.local() == "xf") {
                let protection = xf.child_or_insert_ordered("protection", XF);
                protection.remove_attr("locked");
                protection.set_attr("hidden", "1");
                xf.set_attr("applyProtection", "1");
            }
            Ok(())
        })?;
    }
    for sheet in list_sheets(pkg)? {
        pkg.edit_xml(&sheet.part, |doc| {
            doc.root.remove_children(&["sheetProtection"]);
            let mut protection = Element::new(doc.root.sibling_name("sheetProtection"));
            if let Some(h) = hash {
                protection.set_attr("algorithmName", "SHA-512");
                protection.set_attr("hashValue", h.hash.clone());
                protection.set_attr("saltValue", h.salt.clone());
                protection.set_attr("spinCount", h.spin_count.to_string());
            }
            for flag in ["sheet", "objects", "scenarios", "selectLockedCells", "selectUnlockedCells"] {
                protection.set_attr(flag, "1");
            }
            doc.root.insert_ordered(protection, WORKSHEET);
            Ok(())
        })?;
    }
    protect_workbook(pkg, hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_hash_matches_python_reference() {
        // python3: h=sha512(bytes(range(16))+"Mật khẩu1".encode("utf-16-le")).digest();
        // for i in range(1000): h=sha512(h+i.to_bytes(4,"little")).digest()
        let salt: Vec<u8> = (0u8..16).collect();
        let h = hash_password("Mật khẩu1", &salt, 1000);
        assert_eq!(h.salt, "AAECAwQFBgcICQoLDA0ODw==");
        assert_eq!(h.hash, "HleQ9F0PmvH2ZypW96u6iuVLaXEvXUHqzD5ZNN+k7EZQfXX7jw9B5pziLzx7DJBXUmFiNOglpMdIqKILPTR78Q==");
    }
}
