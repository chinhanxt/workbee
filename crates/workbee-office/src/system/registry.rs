//! Truy cập registry `HKEY_CURRENT_USER` của Windows.
//!
//! WHY trait: mọi việc ghi registry của bản gốc (macro, Protected View, từ điển, add-in, font)
//! được kiểm bằng `MemoryRegistry` trên Linux; chỉ `WindowsRegistry` chạm registry thật.
//! Mọi khoá là đường dẫn tương đối dưới `HKEY_CURRENT_USER`, ví dụ `Software\Microsoft\Office`.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::error::{OfficeError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegValue {
    Dword(u32),
    Text(String),
    /// Kiểu khác (nhị phân, nhiều chuỗi...): chỉ cần biết là có.
    Other,
}

impl RegValue {
    pub fn as_text(&self) -> Option<&str> {
        match self {
            RegValue::Text(s) => Some(s),
            _ => None,
        }
    }
}

pub trait Registry {
    fn set_dword(&self, key: &str, name: &str, value: u32) -> Result<()>;
    fn set_string(&self, key: &str, name: &str, value: &str) -> Result<()>;
    /// Xoá một giá trị; không có thì thôi.
    fn delete_value(&self, key: &str, name: &str) -> Result<()>;
    /// Xoá cả cây khoá; không có thì thôi.
    fn delete_key(&self, key: &str) -> Result<()>;
    /// Các giá trị của khoá theo thứ tự registry trả; khoá không có thì rỗng.
    fn values(&self, key: &str) -> Vec<(String, RegValue)>;
    /// Tên các khoá con trực tiếp; khoá không có thì rỗng.
    fn subkeys(&self, key: &str) -> Vec<String>;
    fn key_exists(&self, key: &str) -> bool;
}

/// Registry thật của người dùng hiện tại (chỉ biên dịch trên Windows).
#[cfg(windows)]
pub struct WindowsRegistry;

#[cfg(windows)]
impl WindowsRegistry {
    fn hkcu() -> winreg::RegKey {
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
    }

    fn err(key: &str, error: std::io::Error) -> OfficeError {
        OfficeError::Invalid(format!("Không ghi được cài đặt vào Windows ({key}): {error}"))
    }
}

#[cfg(windows)]
impl Registry for WindowsRegistry {
    fn set_dword(&self, key: &str, name: &str, value: u32) -> Result<()> {
        let (k, _) = Self::hkcu()
            .create_subkey(key)
            .map_err(|e| Self::err(key, e))?;
        k.set_value(name, &value).map_err(|e| Self::err(key, e))
    }

    fn set_string(&self, key: &str, name: &str, value: &str) -> Result<()> {
        let (k, _) = Self::hkcu()
            .create_subkey(key)
            .map_err(|e| Self::err(key, e))?;
        k.set_value(name, &value).map_err(|e| Self::err(key, e))
    }

    fn delete_value(&self, key: &str, name: &str) -> Result<()> {
        use winreg::enums::KEY_ALL_ACCESS;
        match Self::hkcu().open_subkey_with_flags(key, KEY_ALL_ACCESS) {
            Ok(k) => match k.delete_value(name) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(Self::err(key, e)),
            },
            Err(_) => Ok(()),
        }
    }

    fn delete_key(&self, key: &str) -> Result<()> {
        match Self::hkcu().delete_subkey_all(key) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(Self::err(key, e)),
        }
    }

    fn values(&self, key: &str) -> Vec<(String, RegValue)> {
        use winreg::enums::RegType;
        let Ok(k) = Self::hkcu().open_subkey(key) else {
            return Vec::new();
        };
        k.enum_values()
            .filter_map(|item| item.ok())
            .map(|(name, raw)| {
                let value = match raw.vtype {
                    RegType::REG_DWORD => raw
                        .bytes
                        .get(..4)
                        .map(|b| RegValue::Dword(u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
                        .unwrap_or(RegValue::Other),
                    RegType::REG_SZ | RegType::REG_EXPAND_SZ => {
                        let wide: Vec<u16> = raw
                            .bytes
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|c| u16::from_le_bytes(*c))
                            .take_while(|c| *c != 0)
                            .collect();
                        RegValue::Text(String::from_utf16_lossy(&wide))
                    }
                    _ => RegValue::Other,
                };
                (name, value)
            })
            .collect()
    }

    fn subkeys(&self, key: &str) -> Vec<String> {
        match Self::hkcu().open_subkey(key) {
            Ok(k) => k.enum_keys().filter_map(|k| k.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    fn key_exists(&self, key: &str) -> bool {
        Self::hkcu().open_subkey(key).is_ok()
    }
}

/// Máy không có registry (macOS, Linux): đọc ra rỗng, ghi báo không hỗ trợ.
pub struct NoRegistry;

impl Registry for NoRegistry {
    fn set_dword(&self, _: &str, _: &str, _: u32) -> Result<()> {
        Err(OfficeError::Unsupported("Windows"))
    }
    fn set_string(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(OfficeError::Unsupported("Windows"))
    }
    fn delete_value(&self, _: &str, _: &str) -> Result<()> {
        Err(OfficeError::Unsupported("Windows"))
    }
    fn delete_key(&self, _: &str) -> Result<()> {
        Err(OfficeError::Unsupported("Windows"))
    }
    fn values(&self, _: &str) -> Vec<(String, RegValue)> {
        Vec::new()
    }
    fn subkeys(&self, _: &str) -> Vec<String> {
        Vec::new()
    }
    fn key_exists(&self, _: &str) -> bool {
        false
    }
}

/// Registry trong bộ nhớ để kiểm thử logic Windows trên mọi máy. Như Windows: tên khoá và giá trị giữ
/// nguyên hoa thường khi ghi, nhưng so khớp không phân biệt hoa thường.
/// Một khoá trong bộ nhớ: tên gốc và các giá trị.
type MemoryKey = (String, Vec<(String, RegValue)>);

#[derive(Default)]
pub struct MemoryRegistry {
    /// khoá viết thường → khoá
    keys: RefCell<BTreeMap<String, MemoryKey>>,
}

impl MemoryRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn norm(key: &str) -> String {
        key.trim_matches('\\').to_ascii_lowercase()
    }

    /// Tạo khoá rỗng (giả lập Office đã từng chạy).
    pub fn create_key(&self, key: &str) {
        self.keys
            .borrow_mut()
            .entry(Self::norm(key))
            .or_insert_with(|| (key.trim_matches('\\').to_string(), Vec::new()));
    }

    pub fn get(&self, key: &str, name: &str) -> Option<RegValue> {
        self.keys
            .borrow()
            .get(&Self::norm(key))
            .and_then(|(_, vals)| vals.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)))
            .map(|(_, v)| v.clone())
    }

    fn put(&self, key: &str, name: &str, value: RegValue) {
        self.create_key(key);
        let mut keys = self.keys.borrow_mut();
        let (_, vals) = keys.get_mut(&Self::norm(key)).expect("vừa tạo");
        match vals.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
            Some(slot) => slot.1 = value,
            None => vals.push((name.to_string(), value)),
        }
    }
}

impl Registry for MemoryRegistry {
    fn set_dword(&self, key: &str, name: &str, value: u32) -> Result<()> {
        self.put(key, name, RegValue::Dword(value));
        Ok(())
    }
    fn set_string(&self, key: &str, name: &str, value: &str) -> Result<()> {
        self.put(key, name, RegValue::Text(value.to_string()));
        Ok(())
    }
    fn delete_value(&self, key: &str, name: &str) -> Result<()> {
        if let Some((_, vals)) = self.keys.borrow_mut().get_mut(&Self::norm(key)) {
            vals.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        }
        Ok(())
    }
    fn delete_key(&self, key: &str) -> Result<()> {
        let k = Self::norm(key);
        let prefix = format!("{k}\\");
        self.keys
            .borrow_mut()
            .retain(|name, _| *name != k && !name.starts_with(&prefix));
        Ok(())
    }
    fn values(&self, key: &str) -> Vec<(String, RegValue)> {
        self.keys
            .borrow()
            .get(&Self::norm(key))
            .map(|(_, vals)| vals.clone())
            .unwrap_or_default()
    }
    fn subkeys(&self, key: &str) -> Vec<String> {
        let prefix = format!("{}\\", Self::norm(key));
        let mut out: Vec<String> = Vec::new();
        for (lower, (original, _)) in self.keys.borrow().iter() {
            if lower.starts_with(&prefix) {
                // Cắt phần tên gốc tương ứng (cùng độ dài byte vì chỉ đổi hoa thường ASCII).
                let rest = &original[prefix.len()..];
                let first = rest.split('\\').next().unwrap_or(rest).to_string();
                if !out.iter().any(|o: &String| o.eq_ignore_ascii_case(&first)) {
                    out.push(first);
                }
            }
        }
        out
    }
    fn key_exists(&self, key: &str) -> bool {
        let k = Self::norm(key);
        let prefix = format!("{k}\\");
        self.keys
            .borrow()
            .keys()
            .any(|name| *name == k || name.starts_with(&prefix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_registry_lists_subkeys_and_deletes_trees() {
        let reg = MemoryRegistry::new();
        reg.set_dword(
            r"Software\Microsoft\Office\16.0\Word\Security",
            "VBAWarnings",
            1,
        )
        .unwrap();
        reg.create_key(r"Software\Microsoft\Office\15.0\Common");
        assert_eq!(reg.subkeys(r"Software\Microsoft\Office"), ["15.0", "16.0"]);
        assert!(reg.key_exists(r"SOFTWARE\Microsoft\Office\16.0"));
        reg.delete_key(r"Software\Microsoft\Office\16.0").unwrap();
        assert!(!reg.key_exists(r"Software\Microsoft\Office\16.0\Word\Security"));
    }
}
