//! Dò các chương trình ngoài mà công cụ PDF/OCR dùng (LibreOffice, Microsoft Office, Ghostscript,
//! Tesseract, pdftoppm) và chạy chúng an toàn: ẩn cửa sổ console trên Windows, có giới hạn thời gian.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::error::{OfficeError, Result};

/// Link tải LibreOffice, đưa vào thông báo khi máy chưa có bộ máy chuyển PDF.
pub const LIBREOFFICE_URL: &str = "https://vi.libreoffice.org/download/download/";

/// Cách gọi LibreOffice: file chạy trực tiếp, hoặc bản Flatpak trên Linux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibreOffice {
    Binary(PathBuf),
    Flatpak,
}

impl LibreOffice {
    /// Lệnh chạy `soffice` với các đối số cho sẵn.
    pub fn command(&self) -> Command {
        match self {
            LibreOffice::Binary(path) => hidden_command(path),
            LibreOffice::Flatpak => {
                let mut command = hidden_command(Path::new("flatpak"));
                command.args(["run", "--command=soffice", "org.libreoffice.LibreOffice"]);
                command
            }
        }
    }

    pub fn describe(&self) -> String {
        match self {
            LibreOffice::Binary(path) => path.display().to_string(),
            LibreOffice::Flatpak => "flatpak org.libreoffice.LibreOffice".into(),
        }
    }
}

/// Ứng dụng Microsoft Office đăng ký COM trên Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MsOffice {
    pub word: bool,
    pub excel: bool,
    pub powerpoint: bool,
}

impl MsOffice {
    pub fn any(&self) -> bool {
        self.word || self.excel || self.powerpoint
    }
}

/// Bộ máy có trên máy này.
#[derive(Debug, Clone, Default)]
pub struct Engines {
    pub libreoffice: Option<LibreOffice>,
    pub ms_office: MsOffice,
    pub ghostscript: Option<PathBuf>,
    pub tesseract: Option<PathBuf>,
    pub pdftoppm: Option<PathBuf>,
}

/// Trạng thái bộ máy gửi về giao diện.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub os: &'static str,
    pub libreoffice: Option<String>,
    pub ms_office: MsOffice,
    pub ghostscript: Option<String>,
    pub tesseract: Option<String>,
    pub pdftoppm: Option<String>,
    /// Có bộ máy nào chuyển Word/Excel sang PDF được không.
    pub can_convert: bool,
    /// Hướng dẫn cài LibreOffice theo hệ điều hành.
    pub libreoffice_hint: String,
    pub ghostscript_hint: String,
}

pub fn os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

impl Engines {
    pub fn status(&self) -> EngineStatus {
        EngineStatus {
            os: os_name(),
            libreoffice: self.libreoffice.as_ref().map(LibreOffice::describe),
            ms_office: self.ms_office,
            ghostscript: self.ghostscript.as_ref().map(|p| p.display().to_string()),
            tesseract: self.tesseract.as_ref().map(|p| p.display().to_string()),
            pdftoppm: self.pdftoppm.as_ref().map(|p| p.display().to_string()),
            can_convert: self.libreoffice.is_some() || self.ms_office.any(),
            libreoffice_hint: libreoffice_hint(),
            ghostscript_hint: ghostscript_hint(),
        }
    }
}

/// WHY không còn lệnh cài: Workbee tự cài bằng một nút (xem `crate::deps`), thông báo chỉ chỉ chỗ bấm.
pub fn libreoffice_hint() -> String {
    "Bấm \"Cài bộ chuyển sang PDF\" (hoặc vào Cài đặt → Thành phần bổ sung) để Workbee tự cài.".into()
}

pub fn ghostscript_hint() -> String {
    "Nén mạnh hơn cần bộ nén PDF mạnh: bấm \"Cài bộ nén PDF mạnh\" để Workbee tự cài.".into()
}

/// Dò mọi bộ máy. Gọi mỗi lần cần (rẻ): người dùng có thể vừa cài thêm.
pub fn detect() -> Engines {
    Engines {
        libreoffice: find_libreoffice(),
        ms_office: find_ms_office(),
        ghostscript: find_ghostscript(),
        tesseract: find_tesseract(),
        pdftoppm: find_pdftoppm(),
    }
}

fn first_existing(paths: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    paths.into_iter().find(|p| p.is_file())
}

fn program_files() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect()
}

pub fn find_libreoffice() -> Option<LibreOffice> {
    for name in ["soffice", "libreoffice"] {
        if let Ok(path) = which::which(name) {
            return Some(LibreOffice::Binary(path));
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "windows") {
        for base in program_files() {
            candidates.push(base.join("LibreOffice").join("program").join("soffice.exe"));
        }
    } else if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from(
            "/Applications/LibreOffice.app/Contents/MacOS/soffice",
        ));
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(
                PathBuf::from(home).join("Applications/LibreOffice.app/Contents/MacOS/soffice"),
            );
        }
    } else {
        candidates.push(PathBuf::from("/usr/bin/soffice"));
        candidates.push(PathBuf::from("/usr/lib/libreoffice/program/soffice"));
        candidates.push(PathBuf::from("/snap/bin/libreoffice"));
        if let Ok(entries) = std::fs::read_dir("/opt") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("libreoffice") {
                    candidates.push(entry.path().join("program").join("soffice"));
                }
            }
        }
    }
    if let Some(path) = first_existing(candidates) {
        return Some(LibreOffice::Binary(path));
    }
    if cfg!(target_os = "linux") && flatpak_has_libreoffice() {
        return Some(LibreOffice::Flatpak);
    }
    None
}

fn flatpak_has_libreoffice() -> bool {
    which::which("flatpak").is_ok()
        && hidden_command(Path::new("flatpak"))
            .args(["info", "org.libreoffice.LibreOffice"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
}

/// Microsoft Office trên Windows: ProgID COM có đăng ký trong HKCR.
pub fn find_ms_office() -> MsOffice {
    if !cfg!(target_os = "windows") {
        return MsOffice::default();
    }
    let registered = |prog_id: &str| {
        hidden_command(Path::new("reg"))
            .args(["query", &format!(r"HKCR\{prog_id}\CLSID")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    MsOffice {
        word: registered("Word.Application"),
        excel: registered("Excel.Application"),
        powerpoint: registered("PowerPoint.Application"),
    }
}

pub fn find_ghostscript() -> Option<PathBuf> {
    for name in ["gs", "gswin64c", "gswin32c"] {
        if let Ok(path) = which::which(name) {
            return Some(path);
        }
    }
    if cfg!(target_os = "windows") {
        for base in program_files() {
            let Ok(versions) = std::fs::read_dir(base.join("gs")) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = versions.flatten().map(|e| e.path()).collect();
            // WHY sắp ngược: thư mục phiên bản mới (gs10.x) đứng sau theo tên, ta muốn dùng bản mới nhất.
            dirs.sort();
            dirs.reverse();
            for dir in dirs {
                if let Some(found) = first_existing([
                    dir.join("bin").join("gswin64c.exe"),
                    dir.join("bin").join("gswin32c.exe"),
                ]) {
                    return Some(found);
                }
            }
        }
    }
    if cfg!(target_os = "macos") {
        return first_existing([
            PathBuf::from("/opt/homebrew/bin/gs"),
            PathBuf::from("/usr/local/bin/gs"),
        ]);
    }
    None
}

pub fn find_tesseract() -> Option<PathBuf> {
    if let Ok(path) = which::which("tesseract") {
        return Some(path);
    }
    let mut candidates = Vec::new();
    if cfg!(target_os = "windows") {
        for base in program_files() {
            candidates.push(base.join("Tesseract-OCR").join("tesseract.exe"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            candidates.push(
                PathBuf::from(local)
                    .join("Programs")
                    .join("Tesseract-OCR")
                    .join("tesseract.exe"),
            );
        }
    } else if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from("/opt/homebrew/bin/tesseract"));
        candidates.push(PathBuf::from("/usr/local/bin/tesseract"));
    }
    first_existing(candidates)
}

/// Thư mục winget đặt lối tắt cho gói dạng portable (Poppler, FFmpeg). Tiến trình đang chạy không thấy
/// thay đổi PATH sau khi cài nên phải dò thẳng thư mục này.
fn winget_links() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|local| {
        PathBuf::from(local)
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
    })
}

/// Chương trình theo tên: PATH, rồi thư mục winget (Windows), rồi Homebrew (macOS).
fn find_program(name: &str) -> Option<PathBuf> {
    if let Ok(path) = which::which(name) {
        return Some(path);
    }
    let mut candidates = Vec::new();
    if cfg!(target_os = "windows") {
        if let Some(links) = winget_links() {
            candidates.push(links.join(format!("{name}.exe")));
        }
    } else if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from("/opt/homebrew/bin").join(name));
        candidates.push(PathBuf::from("/usr/local/bin").join(name));
    }
    first_existing(candidates)
}

/// `pdftoppm` của Poppler (dựng ảnh trang PDF cho OCR).
pub fn find_pdftoppm() -> Option<PathBuf> {
    find_program("pdftoppm")
}

/// ffmpeg: bản đi kèm Workbee (cạnh file chạy, hoặc `../lib/workbee` trên Linux), rồi PATH,
/// winget, Homebrew — cùng thứ tự với workbee-core khi chuyển đổi âm thanh/video.
pub fn find_ffmpeg() -> Option<PathBuf> {
    let name = if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = [
                dir.join(name),
                dir.join("..").join("lib").join("workbee").join(name),
            ];
            if let Some(found) = first_existing(bundled) {
                return Some(found);
            }
        }
    }
    find_program("ffmpeg")
}

/// Lệnh không bật cửa sổ console trên Windows (app GUI gọi lệnh console thì Windows hiện cửa sổ đen).
pub fn hidden_command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Chạy lệnh, chờ tối đa `timeout`; quá giờ thì giết tiến trình và báo lỗi. Thu stdout/stderr.
pub fn run_with_timeout(mut command: Command, timeout: Duration, what: &str) -> Result<Output> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| OfficeError::Invalid(format!("Không chạy được {what}: {e}")))?;
    // WHY đọc ở luồng riêng: chương trình in nhiều ra stdout/stderr sẽ treo khi ống đầy nếu chỉ chờ.
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_thread = std::thread::spawn(move || read_all(stdout));
    let err_thread = std::thread::spawn(move || read_all(stderr));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(OfficeError::Invalid(format!(
                    "Đã dừng {what} vì chạy quá {} giây.",
                    timeout.as_secs()
                )));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(OfficeError::Invalid(format!("Lỗi khi chờ {what}: {e}"))),
        }
    };
    Ok(Output {
        status,
        stdout: out_thread.join().unwrap_or_default(),
        stderr: err_thread.join().unwrap_or_default(),
    })
}

fn read_all(pipe: Option<impl std::io::Read>) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Some(mut pipe) = pipe {
        let _ = pipe.read_to_end(&mut buf);
    }
    buf
}

/// URL `file://` cho đường dẫn tuyệt đối (LibreOffice nhận hồ sơ người dùng ở dạng URL).
pub fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !text.starts_with('/') {
        // Ổ đĩa Windows: file:///C:/...
        out.push('/');
    }
    for byte in text.bytes() {
        let keep = byte.is_ascii_alphanumeric() || b"/-_.~:".contains(&byte);
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_escape_spaces_and_unicode() {
        assert_eq!(
            file_url(Path::new("/tmp/hồ sơ")),
            "file:///tmp/h%E1%BB%93%20s%C6%A1"
        );
        assert_eq!(
            file_url(Path::new(r"C:\Users\An\lo")),
            "file:///C:/Users/An/lo"
        );
    }

    #[test]
    fn timeout_kills_slow_process() {
        if cfg!(target_os = "windows") {
            return;
        }
        let mut command = Command::new("sleep");
        command.arg("5");
        let started = Instant::now();
        let error = run_with_timeout(command, Duration::from_millis(300), "sleep").unwrap_err();
        assert!(error.to_string().contains("quá"));
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn hints_point_to_the_one_click_installer() {
        assert!(libreoffice_hint().contains("Cài bộ chuyển sang PDF"));
        assert!(ghostscript_hint().contains("Cài bộ nén PDF mạnh"));
    }
}
