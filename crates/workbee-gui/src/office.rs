//! Lệnh Tauri của cửa sổ "Tiện ích văn phòng": chạy việc Word/Excel, công cụ chữ tiếng Việt và
//! cấu hình Office trên máy. Lõi nằm ở crate `workbee-office`; ở đây chỉ nối dây và báo tiến trình.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use workbee_office::{FileReport, OfficeRequest};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Sự kiện tiến trình gửi về cửa sổ văn phòng.
pub const OFFICE_PROGRESS_EVENT: &str = "office-progress";
/// Kết quả từng file, gửi ngay khi file đó xong (giao diện hiện dần).
pub const OFFICE_ITEM_EVENT: &str = "office-item";
/// Dòng nhật ký của việc dài (cài thành phần bổ sung...).
pub const OFFICE_LOG_EVENT: &str = "office-log";

/// WHY static: cửa sổ văn phòng chỉ chạy một việc một lúc; cờ huỷ và cờ đang chạy không cần gắn với
/// `AppState` của việc chuyển đổi (hai hàng đợi độc lập).
static CANCEL: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, Serialize)]
pub struct OfficeProgress {
    pub done: usize,
    pub total: usize,
}

/// Giữ cờ RUNNING trong suốt việc, kể cả khi việc panic.
struct RunningGuard;

impl RunningGuard {
    fn acquire() -> Result<RunningGuard, String> {
        RUNNING
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| RunningGuard)
            .map_err(|_| "Đang có một việc văn phòng chạy. Chờ xong hoặc bấm Dừng.".to_string())
    }
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|error| format!("Việc bị dừng bất thường: {error}"))?
}

/// Chạy một việc Word/Excel/đổi mã trên danh sách file hoặc thư mục.
#[tauri::command]
pub async fn office_run(request: serde_json::Value, app: AppHandle) -> Result<Vec<FileReport>, String> {
    let request: OfficeRequest = serde_json::from_value(request)
        .map_err(|error| format!("Tham số không hợp lệ: {error}"))?;
    if request.targets.is_empty() {
        return Err("Chưa chọn file hoặc thư mục nào.".into());
    }
    blocking(move || {
        let _guard = RunningGuard::acquire()?;
        CANCEL.store(false, Ordering::SeqCst);
        let mut progress = |done: usize, total: usize| {
            if let Err(error) = app.emit(OFFICE_PROGRESS_EVENT, OfficeProgress { done, total }) {
                tracing::warn!(%error, "không gửi được tiến trình văn phòng");
            }
        };
        let item_app = app.clone();
        let mut item = move |report: &FileReport| {
            if let Err(error) = item_app.emit(OFFICE_ITEM_EVENT, report) {
                tracing::warn!(%error, "không gửi được kết quả từng file");
            }
        };
        workbee_office::run_streaming(&request, &mut progress, &mut item, &|| CANCEL.load(Ordering::SeqCst))
            .map_err(|error| error.to_string())
    })
    .await
}

/// Chạy công cụ mở rộng theo tên (trộn thư, PDF, OCR, so sánh văn bản...), xem `workbee_office::tools`.
/// Dùng chung cờ chạy/dừng và sự kiện tiến trình với `office_run`.
#[tauri::command]
pub async fn office_tool(name: String, args: serde_json::Value, app: AppHandle) -> Result<serde_json::Value, String> {
    blocking(move || {
        let _guard = RunningGuard::acquire()?;
        CANCEL.store(false, Ordering::SeqCst);
        let mut progress = |done: usize, total: usize| {
            if let Err(error) = app.emit(OFFICE_PROGRESS_EVENT, OfficeProgress { done, total }) {
                tracing::warn!(%error, "không gửi được tiến trình văn phòng");
            }
        };
        let cancelled = || CANCEL.load(Ordering::SeqCst);
        let item_app = app.clone();
        let mut item = move |report: &FileReport| {
            if let Err(error) = item_app.emit(OFFICE_ITEM_EVENT, report) {
                tracing::warn!(%error, "không gửi được kết quả từng file");
            }
        };
        let log_app = app.clone();
        let mut log = move |line: &str| {
            if let Err(error) = log_app.emit(OFFICE_LOG_EVENT, line) {
                tracing::warn!(%error, "không gửi được nhật ký");
            }
        };
        let mut ctx = workbee_office::tools::ToolContext {
            log: Some(&mut log),
            item: Some(&mut item),
            progress: &mut progress,
            cancelled: &cancelled,
        };
        workbee_office::tools::run_tool(&name, args, &mut ctx).map_err(|error| error.to_string())
    })
    .await
}

/// Chữ trợ lý AI viết ra, gửi từng mẩu để giao diện hiện ngay (luồng).
pub const AI_TOKEN_EVENT: &str = "ai-token";

/// Việc AI chạy trên máy (`workbee_ai::run_tool`): dùng chung cờ chạy/dừng, tiến trình, kết quả từng file
/// với công cụ văn phòng, thêm sự kiện `ai-token` cho chữ đang viết.
#[tauri::command]
pub async fn ai_tool(name: String, args: serde_json::Value, app: AppHandle) -> Result<serde_json::Value, String> {
    blocking(move || {
        // WHY trạng thái không giữ cờ chạy: Cài đặt hỏi trạng thái gói AI cả khi đang có việc khác chạy.
        let _guard = if name == "ai_status" { None } else { Some(RunningGuard::acquire()?) };
        if _guard.is_some() {
            CANCEL.store(false, Ordering::SeqCst);
        }
        let mut progress = |done: usize, total: usize| {
            if let Err(error) = app.emit(OFFICE_PROGRESS_EVENT, OfficeProgress { done, total }) {
                tracing::warn!(%error, "không gửi được tiến trình AI");
            }
        };
        let cancelled = || CANCEL.load(Ordering::SeqCst);
        let item_app = app.clone();
        let mut item = move |report: &FileReport| {
            if let Err(error) = item_app.emit(OFFICE_ITEM_EVENT, report) {
                tracing::warn!(%error, "không gửi được kết quả từng file");
            }
        };
        let log_app = app.clone();
        let mut log = move |line: &str| {
            if let Err(error) = log_app.emit(OFFICE_LOG_EVENT, line) {
                tracing::warn!(%error, "không gửi được nhật ký");
            }
        };
        let token_app = app.clone();
        let mut token = move |piece: &str| {
            if let Err(error) = token_app.emit(AI_TOKEN_EVENT, piece) {
                tracing::warn!(%error, "không gửi được chữ AI");
            }
        };
        let mut ctx = workbee_office::tools::ToolContext {
            log: Some(&mut log),
            item: Some(&mut item),
            progress: &mut progress,
            cancelled: &cancelled,
        };
        workbee_ai::run_tool(&name, args, &mut ctx, &mut token).map_err(|error| error.to_string())
    })
    .await
}

/// Dừng việc văn phòng đang chạy sau file hiện tại.
#[tauri::command]
pub fn office_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// Công cụ chữ tiếng Việt trên đoạn chữ dán vào.
#[tauri::command]
pub async fn office_text_tool(tool: serde_json::Value, input: String) -> Result<String, String> {
    let tool: workbee_office::vn::TextTool = serde_json::from_value(tool)
        .map_err(|error| format!("Tham số không hợp lệ: {error}"))?;
    blocking(move || workbee_office::vn::run_text_tool(&tool, &input).map_err(|e| e.to_string())).await
}

/// Việc cấu hình Office/hệ thống (font, add-in, macro, từ điển...).
#[tauri::command]
pub async fn office_system(action: serde_json::Value) -> Result<serde_json::Value, String> {
    let action: workbee_office::system::SystemAction = serde_json::from_value(action)
        .map_err(|error| format!("Tham số không hợp lệ: {error}"))?;
    blocking(move || {
        let report = workbee_office::system::run(&action).map_err(|e| e.to_string())?;
        serde_json::to_value(report).map_err(|e| e.to_string())
    })
    .await
}

/// Hệ điều hành và các việc hệ thống dùng được trên máy này.
#[tauri::command]
pub async fn office_capabilities() -> Result<serde_json::Value, String> {
    blocking(|| {
        serde_json::to_value(workbee_office::system::capabilities()).map_err(|e| e.to_string())
    })
    .await
}

/// Tên font cài trên máy, để chọn font trong biểu mẫu. Lỗi thì trả danh sách rỗng (giao diện có sẵn font phổ biến).
#[tauri::command]
pub async fn office_fonts() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(installed_fonts)
        .await
        .unwrap_or_default()
}

fn installed_fonts() -> Vec<String> {
    let mut fonts = platform_fonts();
    fonts.sort_by_key(|name| name.to_lowercase());
    fonts.dedup();
    fonts
}

#[cfg(target_os = "windows")]
fn platform_fonts() -> Vec<String> {
    let mut out = Vec::new();
    for root in [
        r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts",
        r"HKCU\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts",
    ] {
        let Ok(output) = hidden_command("reg").args(["query", root]).output() else {
            continue;
        };
        out.extend(parse_reg_font_names(&String::from_utf8_lossy(&output.stdout)));
    }
    out
}

/// Tên font từ kết quả `reg query ...\Fonts`: mỗi dòng `    Arial Bold (TrueType)    REG_SZ    arialbd.ttf`.
pub fn parse_reg_font_names(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.trim().split("    REG_").next())
        .filter(|name| !name.is_empty() && !name.starts_with("HKEY"))
        .map(|name| {
            let name = name.trim();
            let name = name.split(" (").next().unwrap_or(name);
            // "Arial Bold" và "Arial" cùng một họ: bỏ hậu tố kiểu chữ phổ biến.
            let mut family = name.to_string();
            for style in [" Bold Italic", " Bold", " Italic", " Light", " Semibold", " Black"] {
                if let Some(stripped) = family.strip_suffix(style) {
                    family = stripped.to_string();
                }
            }
            family
        })
        .filter(|name| !name.is_empty())
        .collect()
}

#[cfg(target_os = "linux")]
fn platform_fonts() -> Vec<String> {
    let Ok(output) = std::process::Command::new("fc-list")
        .args([":", "family"])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split(',').next())
        .map(|name| name.trim().replace('\\', ""))
        .filter(|name| !name.is_empty())
        .collect()
}

#[cfg(target_os = "macos")]
fn platform_fonts() -> Vec<String> {
    let mut dirs = vec![
        PathBuf::from("/Library/Fonts"),
        PathBuf::from("/System/Library/Fonts"),
        PathBuf::from("/System/Library/Fonts/Supplemental"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join("Library/Fonts"));
    }
    dirs.iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            matches!(ext.as_str(), "ttf" | "otf" | "ttc")
                .then(|| path.file_stem()?.to_str().map(str::to_string))
                .flatten()
        })
        .collect()
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn platform_fonts() -> Vec<String> {
    Vec::new()
}

#[cfg(target_os = "windows")]
fn hidden_command(program: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    // WHY CREATE_NO_WINDOW: app GUI gọi lệnh console thì Windows bật cửa sổ đen thoáng qua.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// Lệnh mở trình quản lý file tại thư mục (và chọn file nếu được).
pub fn reveal_command(path: &Path) -> (OsString, Vec<OsString>) {
    #[cfg(target_os = "windows")]
    {
        if path.is_file() {
            let mut arg = OsString::from("/select,");
            arg.push(path.as_os_str());
            return (OsString::from("explorer"), vec![arg]);
        }
        (OsString::from("explorer"), vec![path.as_os_str().to_os_string()])
    }
    #[cfg(target_os = "macos")]
    {
        if path.is_file() {
            return (
                OsString::from("open"),
                vec![OsString::from("-R"), path.as_os_str().to_os_string()],
            );
        }
        (OsString::from("open"), vec![path.as_os_str().to_os_string()])
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let dir = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        (
            OsString::from("gio"),
            vec![OsString::from("open"), dir.as_os_str().to_os_string()],
        )
    }
}

/// Mở thư mục chứa file kết quả.
#[tauri::command]
pub async fn office_reveal(path: String) -> Result<(), String> {
    blocking(move || {
        let path = PathBuf::from(path);
        if !path.exists() {
            return Err(format!("Không còn thấy {}", path.display()));
        }
        let (program, args) = reveal_command(&path);
        std::process::Command::new(&program)
            .args(&args)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Không mở được trình quản lý file: {error}"))
    })
    .await
}

/// Địa chỉ được phép mở bằng trình duyệt/kho ứng dụng (chỉ http(s) và Microsoft Store).
pub fn allowed_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://") || url.starts_with("ms-windows-store://")
}

/// Lệnh mở một địa chỉ bằng ứng dụng mặc định của hệ điều hành.
pub fn open_url_command(url: &str) -> (OsString, Vec<OsString>) {
    #[cfg(target_os = "windows")]
    {
        // WHY explorer: `start` là lệnh nội bộ của cmd; explorer mở URL bằng trình mặc định, không bật console.
        (OsString::from("explorer"), vec![OsString::from(url)])
    }
    #[cfg(target_os = "macos")]
    {
        (OsString::from("open"), vec![OsString::from(url)])
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        (OsString::from("xdg-open"), vec![OsString::from(url)])
    }
}

/// Mở trang hướng dẫn/tải (brew.sh, App Installer) khi không tự cài được.
#[tauri::command]
pub async fn office_open_url(url: String) -> Result<(), String> {
    if !allowed_url(&url) {
        return Err("Địa chỉ không hợp lệ.".into());
    }
    blocking(move || {
        let (program, args) = open_url_command(&url);
        std::process::Command::new(&program)
            .args(&args)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Không mở được trình duyệt: {error}"))
    })
    .await
}

/// Mở Khay chuyển đổi file từ cửa sổ chính.
#[tauri::command]
pub async fn office_open_khay(app: AppHandle) -> Result<(), String> {
    crate::windows::open_khay(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_font_registry_output() {
        let text = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts\r\n    Arial (TrueType)    REG_SZ    arial.ttf\r\n    Arial Bold (TrueType)    REG_SZ    arialbd.ttf\r\n    Times New Roman (TrueType)    REG_SZ    times.ttf\r\n";
        let names = parse_reg_font_names(text);
        assert_eq!(names, ["Arial", "Arial", "Times New Roman"]);
    }

    #[test]
    fn only_web_and_store_urls_can_be_opened() {
        assert!(allowed_url("https://brew.sh"));
        assert!(allowed_url("ms-windows-store://pdp/?productid=9NBLGGH4NNS1"));
        assert!(!allowed_url("file:///etc/passwd"));
        assert!(!allowed_url("javascript:alert(1)"));
    }

    #[test]
    fn only_one_office_job_runs_at_a_time() {
        let first = RunningGuard::acquire().unwrap();
        assert!(RunningGuard::acquire().is_err());
        drop(first);
        assert!(RunningGuard::acquire().is_ok());
    }
}
