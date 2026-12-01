//! Cấu hình Office và hệ thống trên máy: font Tiểu học, add-in, macro, Protected View, từ điển,
//! Normal.dotm và dọn macro virus.
//!
//! Gộp từ các nút tab "Add-in - Tiện ích - Font chữ" và "Bảo mật - Fix" của Tiện ích văn phòng v3.1.
//! Bản gốc điều khiển Word/Excel qua COM; ở đây chỉ ghi file và registry nên không cần mở Office.
//! Mọi đường dẫn tính từ `Host`, để test chạy được trên một thư mục tạm với registry trong bộ nhớ.

mod addins;
mod cleaner;
mod dictionary;
mod fonts;
mod normal;
mod office;
pub mod registry;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::task::WordFormatOptions;
use registry::Registry;

pub use addins::{EXCEL_ADDIN_NAME, WORD_ADDIN_NAME};
pub use dictionary::dictionary_words;

/// Ứng dụng Office có add-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficeApp {
    Word,
    Excel,
}

impl OfficeApp {
    pub fn label(self) -> &'static str {
        match self {
            OfficeApp::Word => "Word",
            OfficeApp::Excel => "Excel",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SystemAction {
    /// Cài bộ font Tiểu học (HP001, HLHOCTRO) cho người dùng hiện tại.
    InstallFonts,
    /// Chép 2 add-in (Tienichword.dotm, VnTools-Excel) vào thư mục khởi động của Word/Excel.
    InstallAddins,
    /// Bật macro và quyền truy cập VBA cho Word/Excel/PowerPoint (Windows).
    EnableMacros,
    /// Tắt Protected View, màn hình Start, kiểm tra chính tả (Windows).
    #[serde(rename_all = "camelCase")]
    OfficeTweaks {
        disable_protected_view: bool,
        disable_start_screen: bool,
        disable_spell_check: bool,
    },
    /// Liệt kê add-in của Word hoặc Excel.
    ListAddins { app: OfficeApp },
    /// Cài một add-in người dùng chọn.
    AddAddin { app: OfficeApp, path: PathBuf },
    /// Gỡ/tắt add-in theo tên (tên file hoặc ProgID).
    RemoveAddin { app: OfficeApp, name: String },
    /// Đặt font/khổ/lề/giãn dòng mặc định cho văn bản mới của Word (sửa Normal.dotm).
    SetNormalTemplate(WordFormatOptions),
    /// Cài từ điển chính tả tiếng Việt.
    InstallDictionary,
    /// Dọn macro (virus) trong thư mục khởi động Office và các thư mục đã chọn.
    CleanMacroViruses { folders: Vec<PathBuf> },
}

impl SystemAction {
    /// Tên `kind` trong JSON, dùng cho `Capabilities::supported`.
    pub fn kind(&self) -> &'static str {
        match self {
            SystemAction::InstallFonts => "install_fonts",
            SystemAction::InstallAddins => "install_addins",
            SystemAction::EnableMacros => "enable_macros",
            SystemAction::OfficeTweaks { .. } => "office_tweaks",
            SystemAction::ListAddins { .. } => "list_addins",
            SystemAction::AddAddin { .. } => "add_addin",
            SystemAction::RemoveAddin { .. } => "remove_addin",
            SystemAction::SetNormalTemplate(_) => "set_normal_template",
            SystemAction::InstallDictionary => "install_dictionary",
            SystemAction::CleanMacroViruses { .. } => "clean_macro_viruses",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemReport {
    pub message: String,
    pub items: Vec<SystemItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemItem {
    pub name: String,
    pub status: String,
    pub path: Option<PathBuf>,
}

impl SystemItem {
    pub fn new(name: impl Into<String>, status: impl Into<String>, path: Option<PathBuf>) -> Self {
        SystemItem {
            name: name.into(),
            status: status.into(),
            path,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// `windows`, `macos` hoặc `linux`.
    pub os: String,
    /// Máy có Microsoft Office (Word hoặc Excel).
    pub office_detected: bool,
    /// Các `kind` của `SystemAction` dùng được trên máy này.
    pub supported: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Os::Windows => "windows",
            Os::MacOs => "macos",
            Os::Linux => "linux",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Os::Windows => "Windows",
            Os::MacOs => "macOS",
            Os::Linux => "Linux",
        }
    }
}

/// Thư mục Office dùng chung của Microsoft Office for Mac (sandbox nhóm ứng dụng).
const MAC_OFFICE_GROUP: &str = "Library/Group Containers/UBF8T346G9.Office";

/// Môi trường máy: hệ điều hành, các thư mục gốc, registry. `Host::current` cho máy thật;
/// test dựng `Host::sandbox` trên thư mục tạm.
pub struct Host<'a> {
    pub os: Os,
    pub home: PathBuf,
    /// `%APPDATA%` (Windows).
    pub app_data: PathBuf,
    /// `%LOCALAPPDATA%` (Windows).
    pub local_app_data: PathBuf,
    /// `$XDG_DATA_HOME` hoặc `~/.local/share` (Linux).
    pub xdg_data: PathBuf,
    /// `$XDG_CONFIG_HOME` hoặc `~/.config` (Linux).
    pub xdg_config: PathBuf,
    /// Thư mục dữ liệu của Workbee (cách ly file macro).
    pub data_dir: PathBuf,
    /// Có file nào trong danh sách này thì coi như máy có Office.
    pub office_markers: Vec<PathBuf>,
    pub registry: &'a dyn Registry,
    /// Cho phép chạy lệnh ngoài (`fc-cache`, `tasklist`, `pgrep`). Tắt trong test.
    pub run_commands: bool,
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Thư mục dữ liệu Workbee, cùng quy tắc với `workbee_core::data_dir`.
fn workbee_data_dir() -> PathBuf {
    if let Some(dir) = env_path("WORKBEE_DATA_DIR") {
        return dir;
    }
    directories::ProjectDirs::from("", "", "Workbee")
        .map(|d| d.data_local_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("workbee"))
}

impl<'a> Host<'a> {
    pub fn current(registry: &'a dyn Registry) -> Host<'a> {
        let os = Os::current();
        let base = directories::BaseDirs::new();
        let home = base
            .as_ref()
            .map(|b| b.home_dir().to_path_buf())
            .or_else(|| env_path("HOME"))
            .or_else(|| env_path("USERPROFILE"))
            .unwrap_or_else(std::env::temp_dir);
        let app_data = env_path("APPDATA").unwrap_or_else(|| join_all(&home, "AppData/Roaming"));
        let local_app_data = env_path("LOCALAPPDATA").unwrap_or_else(|| join_all(&home, "AppData/Local"));
        let xdg_data = env_path("XDG_DATA_HOME").unwrap_or_else(|| join_all(&home, ".local/share"));
        let xdg_config = env_path("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let office_markers = match os {
            Os::Windows => {
                let mut dirs: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
                    .iter()
                    .filter_map(|v| env_path(v))
                    .collect();
                dirs.dedup();
                dirs.iter()
                    .flat_map(|d| {
                        ["Office16", "Office15", "Office14"]
                            .iter()
                            .flat_map(move |v| {
                                [
                                    join_all(d, "Microsoft Office/root").join(v).join("WINWORD.EXE"),
                                    d.join("Microsoft Office").join(v).join("WINWORD.EXE"),
                                    join_all(d, "Microsoft Office/root").join(v).join("EXCEL.EXE"),
                                    d.join("Microsoft Office").join(v).join("EXCEL.EXE"),
                                ]
                            })
                    })
                    .collect()
            }
            Os::MacOs => vec![
                PathBuf::from("/Applications/Microsoft Word.app"),
                PathBuf::from("/Applications/Microsoft Excel.app"),
                join_all(&home, "Applications/Microsoft Word.app"),
            ],
            Os::Linux => Vec::new(),
        };
        Host {
            os,
            home,
            app_data,
            local_app_data,
            xdg_data,
            xdg_config,
            data_dir: workbee_data_dir(),
            office_markers,
            registry,
            run_commands: true,
        }
    }

    /// Máy giả dưới thư mục `root` (dùng cho test): mọi thư mục gốc nằm trong `root`, không chạy lệnh ngoài.
    pub fn sandbox(os: Os, root: &Path, registry: &'a dyn Registry) -> Host<'a> {
        let home = root.join("home");
        Host {
            os,
            app_data: join_all(&home, "AppData/Roaming"),
            local_app_data: join_all(&home, "AppData/Local"),
            xdg_data: join_all(&home, ".local/share"),
            xdg_config: home.join(".config"),
            data_dir: root.join("workbee-data"),
            office_markers: vec![root.join("office-installed")],
            home,
            registry,
            run_commands: false,
        }
    }

    fn mac_office(&self) -> PathBuf {
        self.home.join(MAC_OFFICE_GROUP)
    }

    /// Thư mục add-in tự chạy của Word/Excel; Linux không có Office nên `None`.
    pub fn startup_dir(&self, app: OfficeApp) -> Option<PathBuf> {
        match (self.os, app) {
            (Os::Windows, OfficeApp::Word) => Some(join_all(&self.app_data, "Microsoft/Word/STARTUP")),
            (Os::Windows, OfficeApp::Excel) => Some(join_all(&self.app_data, "Microsoft/Excel/XLSTART")),
            (Os::MacOs, app) => Some(
                self.mac_office()
                    .join("User Content/Startup")
                    .join(app.label()),
            ),
            (Os::Linux, _) => None,
        }
    }

    /// Thư mục AddIns cũ của Office trên Windows.
    pub fn legacy_addins_dir(&self) -> Option<PathBuf> {
        (self.os == Os::Windows).then(|| join_all(&self.app_data, "Microsoft/AddIns"))
    }

    /// Normal.dotm của Word.
    pub fn normal_template(&self) -> Option<PathBuf> {
        match self.os {
            Os::Windows => Some(join_all(&self.app_data, "Microsoft/Templates/Normal.dotm")),
            Os::MacOs => Some(self.mac_office().join("User Content/Templates/Normal.dotm")),
            Os::Linux => None,
        }
    }

    /// Thư mục font của người dùng hiện tại (không cần quyền quản trị).
    pub fn font_dir(&self) -> PathBuf {
        match self.os {
            Os::Windows => join_all(&self.local_app_data, "Microsoft/Windows/Fonts"),
            Os::MacOs => join_all(&self.home, "Library/Fonts"),
            Os::Linux => join_all(&self.xdg_data, "fonts/workbee-tieu-hoc"),
        }
    }

    /// File từ điển tự tạo tiếng Việt.
    pub fn dictionary_path(&self) -> PathBuf {
        match self.os {
            Os::Windows => join_all(&self.app_data, "Microsoft/UProof/Vietnam.dic"),
            Os::MacOs => self.mac_office().join("Vietnam.dic"),
            Os::Linux => self
                .xdg_config
                .join("libreoffice/4/user/wordbook/vietnamese.dic"),
        }
    }

    pub fn quarantine_dir(&self) -> PathBuf {
        self.data_dir.join("quarantine")
    }

    pub fn office_detected(&self) -> bool {
        if self.office_markers.iter().any(|p| p.exists()) {
            return true;
        }
        self.os == Os::Windows
            && office::office_versions_present(self.registry)
                .iter()
                .any(|v| {
                    self.registry
                        .key_exists(&format!(r"Software\Microsoft\Office\{v}\Word"))
                        || self
                            .registry
                            .key_exists(&format!(r"Software\Microsoft\Office\{v}\Excel"))
                })
    }

    /// Các `kind` dùng được trên hệ điều hành này.
    pub fn supported_kinds(&self) -> Vec<&'static str> {
        let mut kinds = vec!["install_fonts", "install_dictionary", "clean_macro_viruses"];
        match self.os {
            Os::Windows => kinds.extend([
                "install_addins",
                "enable_macros",
                "office_tweaks",
                "list_addins",
                "add_addin",
                "remove_addin",
                "set_normal_template",
            ]),
            Os::MacOs => kinds.extend([
                "install_addins",
                "list_addins",
                "add_addin",
                "remove_addin",
                "set_normal_template",
            ]),
            Os::Linux => {}
        }
        kinds
    }

    /// Word đang chạy thì không được sửa Normal.dotm (Word ghi đè lại khi thoát).
    pub fn word_running(&self) -> bool {
        if !self.run_commands {
            return false;
        }
        let output = match self.os {
            Os::Windows => std::process::Command::new("tasklist")
                .args(["/FI", "IMAGENAME eq WINWORD.EXE", "/NH"])
                .output(),
            Os::MacOs => std::process::Command::new("pgrep")
                .args(["-x", "Microsoft Word"])
                .output(),
            Os::Linux => return false,
        };
        match output {
            Ok(out) => match self.os {
                Os::Windows => String::from_utf8_lossy(&out.stdout)
                    .to_ascii_uppercase()
                    .contains("WINWORD.EXE"),
                _ => out.status.success(),
            },
            Err(_) => false,
        }
    }

    fn require(&self, action: &SystemAction) -> Result<()> {
        if self.supported_kinds().contains(&action.kind()) {
            Ok(())
        } else {
            Err(OfficeError::Invalid(format!(
                "Việc này không dùng được trên {} (cần Microsoft Office trên Windows{}).",
                self.os.label(),
                if matches!(action.kind(), "enable_macros" | "office_tweaks") {
                    ""
                } else {
                    " hoặc macOS"
                }
            )))
        }
    }
}

fn platform_registry() -> Box<dyn Registry> {
    #[cfg(windows)]
    {
        Box::new(registry::WindowsRegistry)
    }
    #[cfg(not(windows))]
    {
        Box::new(registry::NoRegistry)
    }
}

/// Khả năng của máy hiện tại, để giao diện ẩn các nút không dùng được.
pub fn capabilities() -> Capabilities {
    let registry = platform_registry();
    capabilities_for(&Host::current(registry.as_ref()))
}

pub fn capabilities_for(host: &Host) -> Capabilities {
    Capabilities {
        os: host.os.id().to_string(),
        office_detected: host.office_detected(),
        supported: host
            .supported_kinds()
            .into_iter()
            .map(str::to_string)
            .collect(),
    }
}

/// Chạy một việc hệ thống trên máy hiện tại.
pub fn run(action: &SystemAction) -> Result<SystemReport> {
    let registry = platform_registry();
    let host = Host::current(registry.as_ref());
    run_with(&host, action, &crate::word::apply_defaults_to_template)
}

/// Hàm áp định dạng mặc định vào template; tách ra để test `SetNormalTemplate` không phụ thuộc module Word.
pub type TemplateApplier =
    dyn Fn(&mut crate::package::Package, &WordFormatOptions) -> Result<crate::task::Outcome>;

pub fn run_with(
    host: &Host,
    action: &SystemAction,
    apply_template: &TemplateApplier,
) -> Result<SystemReport> {
    host.require(action)?;
    match action {
        SystemAction::InstallFonts => fonts::install_fonts(host),
        SystemAction::InstallAddins => addins::install_bundled(host),
        SystemAction::EnableMacros => office::enable_macros(host),
        SystemAction::OfficeTweaks {
            disable_protected_view,
            disable_start_screen,
            disable_spell_check,
        } => office::tweaks(
            host,
            *disable_protected_view,
            *disable_start_screen,
            *disable_spell_check,
        ),
        SystemAction::ListAddins { app } => addins::list(host, *app),
        SystemAction::AddAddin { app, path } => addins::add(host, *app, path),
        SystemAction::RemoveAddin { app, name } => addins::remove(host, *app, name),
        SystemAction::SetNormalTemplate(options) => {
            normal::set_normal_template(host, options, apply_template)
        }
        SystemAction::InstallDictionary => dictionary::install(host),
        SystemAction::CleanMacroViruses { folders } => cleaner::clean(host, folders),
    }
}

/// Ghi file, tạo thư mục cha nếu cần.
fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| OfficeError::io(parent, e))?;
    }
    crate::output::atomic_write(path, bytes)
}

/// Bỏ dấu "tải từ Internet" (Mark of the Web) để Office không chặn macro của add-in vừa chép.
fn unblock(path: &Path) {
    if cfg!(windows) {
        let mut stream = path.as_os_str().to_os_string();
        stream.push(":Zone.Identifier");
        let _ = std::fs::remove_file(PathBuf::from(stream));
    }
}

/// Mốc thời gian `yyyyMMdd_HHmmss` (giờ UTC) cho tên bản sao lưu.
fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    format_timestamp(secs)
}

fn format_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Thuật toán civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}_{:02}{:02}{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Ghép đường dẫn tương đối viết bằng `/` theo từng thành phần, để trên Windows ra đúng `\`
/// (giá trị ghi vào registry phải là đường dẫn chuẩn, không lẫn hai kiểu dấu).
pub(crate) fn join_all(base: &std::path::Path, relative: &str) -> std::path::PathBuf {
    relative
        .split('/')
        .filter(|part| !part.is_empty())
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_formats_utc_date() {
        assert_eq!(format_timestamp(0), "19700101_000000");
        // 2026-11-30 15:04:05 UTC
        assert_eq!(format_timestamp(1_796_051_045), "20261130_150405");
    }

    #[test]
    fn action_json_matches_gui_contract() {
        let a: SystemAction = serde_json::from_str(
            r#"{"kind":"office_tweaks","disableProtectedView":true,"disableStartScreen":false,"disableSpellCheck":true}"#,
        )
        .unwrap();
        assert_eq!(
            a,
            SystemAction::OfficeTweaks {
                disable_protected_view: true,
                disable_start_screen: false,
                disable_spell_check: true
            }
        );
        let r: SystemAction =
            serde_json::from_str(r#"{"kind":"remove_addin","app":"excel","name":"x.xlam"}"#)
                .unwrap();
        assert_eq!(r.kind(), "remove_addin");
        let n: SystemAction =
            serde_json::from_str(r#"{"kind":"set_normal_template","font":"Arial","fontSize":13}"#)
                .unwrap();
        match n {
            SystemAction::SetNormalTemplate(o) => {
                assert_eq!(o.font, "Arial");
                assert_eq!(o.font_size, 13.0);
            }
            other => panic!("{other:?}"),
        }
        let c = serde_json::to_value(Capabilities {
            os: "linux".into(),
            office_detected: false,
            supported: vec![],
        })
        .unwrap();
        assert!(c.get("officeDetected").is_some());
    }

    #[test]
    fn paths_follow_each_platform() {
        let reg = registry::MemoryRegistry::new();
        let root = Path::new("/r");
        let win = Host::sandbox(Os::Windows, root, &reg);
        assert_eq!(
            win.startup_dir(OfficeApp::Excel).unwrap(),
            Path::new("/r/home/AppData/Roaming/Microsoft/Excel/XLSTART")
        );
        let mac = Host::sandbox(Os::MacOs, root, &reg);
        assert_eq!(
            mac.startup_dir(OfficeApp::Word).unwrap(),
            Path::new(
                "/r/home/Library/Group Containers/UBF8T346G9.Office/User Content/Startup/Word"
            )
        );
        let linux = Host::sandbox(Os::Linux, root, &reg);
        assert!(linux.startup_dir(OfficeApp::Word).is_none());
        assert_eq!(
            linux.dictionary_path(),
            Path::new("/r/home/.config/libreoffice/4/user/wordbook/vietnamese.dic")
        );
        assert!(!linux.supported_kinds().contains(&"enable_macros"));
    }
}
