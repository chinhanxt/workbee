//! Thành phần bổ sung (LibreOffice, Tesseract + tiếng Việt, Ghostscript, Poppler, FFmpeg): dò trạng thái
//! và tự cài bằng một nút, đúng cách của từng hệ điều hành. Người dùng không phải gõ lệnh.
//!
//! - Linux: một lệnh `pkexec` cài cả lô bằng apt/dnf/zypper/pacman (hỏi mật khẩu đồ hoạ một lần);
//!   không có pkexec thì LibreOffice cài qua Flatpak `--user`.
//! - Windows: winget; Ghostscript dùng bộ cài chính thức từ GitHub, chạy im lặng.
//! - macOS: Homebrew; không có Homebrew thì LibreOffice tải .dmg chính thức chép vào ~/Applications.
//! - Dữ liệu tiếng Việt cho Tesseract luôn tải thẳng vào thư mục dữ liệu Workbee (không cần quyền).

pub mod plan;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::pdf::engine::{self, hidden_command};
use crate::tools::ToolContext;
pub use plan::{DepId, InstallEnv, Os, PackageManager, Plan, Step};

/// Thời gian tối đa một bước cài (LibreOffice qua mạng chậm có thể mất lâu).
const STEP_TIMEOUT: Duration = Duration::from_secs(60 * 45);
const TESSDATA_LANGS: [&str; 3] = ["vie", "eng", "osd"];

/// Thư mục dữ liệu Workbee (cùng quy ước với workbee-core).
pub fn data_dir() -> PathBuf {
    match std::env::var_os("WORKBEE_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => directories::ProjectDirs::from("", "", "Workbee")
            .map(|d| d.data_local_dir().to_path_buf())
            .unwrap_or_else(|| std::env::temp_dir().join("workbee")),
    }
}

/// Thư mục dữ liệu Tesseract do Workbee tải (vie, eng, osd).
pub fn tessdata_dir() -> PathBuf {
    data_dir().join("tessdata")
}

fn has_traineddata(dir: &Path, lang: &str) -> bool {
    std::fs::metadata(dir.join(format!("{lang}.traineddata"))).is_ok_and(|m| m.len() > 0)
}

/// Thư mục tessdata riêng của Workbee nếu đã có đủ dữ liệu tiếng Việt và tiếng Anh.
pub fn local_tessdata() -> Option<PathBuf> {
    let dir = tessdata_dir();
    (has_traineddata(&dir, "vie") && has_traineddata(&dir, "eng")).then_some(dir)
}

// ------------------------------------------------------------------ trạng thái

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    pub id: DepId,
    pub name: &'static str,
    pub purpose: &'static str,
    pub installed: bool,
    pub path: Option<String>,
    pub installable: bool,
    /// Cách cài trên máy này, viết cho người dùng ("Kho phần mềm của máy", "Trình cài ứng dụng của Windows"...).
    pub method: String,
    pub needs_admin: bool,
    pub size_hint: &'static str,
    /// Lý do không tự cài được (nếu có).
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepsStatus {
    pub os: Os,
    pub components: Vec<Component>,
}

/// Dò công cụ cài có trên máy.
pub fn install_env() -> InstallEnv {
    let os = Os::current();
    let package_manager = if os == Os::Linux {
        [
            ("apt-get", PackageManager::Apt),
            ("dnf", PackageManager::Dnf),
            ("zypper", PackageManager::Zypper),
            ("pacman", PackageManager::Pacman),
        ]
        .into_iter()
        .find(|(program, _)| which::which(program).is_ok())
        .map(|(_, pm)| pm)
    } else {
        None
    };
    let brew = (os == Os::Macos)
        .then(|| {
            which::which("brew").ok().or_else(|| {
                ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
                    .iter()
                    .map(PathBuf::from)
                    .find(|p| p.is_file())
            })
        })
        .flatten();
    InstallEnv {
        os,
        package_manager,
        pkexec: os == Os::Linux && which::which("pkexec").is_ok(),
        flatpak: os == Os::Linux && which::which("flatpak").is_ok(),
        winget: os == Os::Windows && which::which("winget").is_ok(),
        brew,
        arch: if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else {
            "x86_64"
        },
    }
}

/// Đường dẫn của thành phần nếu đã có trên máy. Dò lại mỗi lần (người dùng có thể vừa cài).
pub fn locate(id: DepId) -> Option<String> {
    let show = |p: PathBuf| p.display().to_string();
    match id {
        DepId::Libreoffice => engine::find_libreoffice().map(|l| l.describe()),
        DepId::Tesseract => engine::find_tesseract().map(show),
        DepId::TesseractVie => {
            if let Some(dir) = local_tessdata() {
                return Some(show(dir));
            }
            let tesseract = engine::find_tesseract()?;
            crate::pdf::ocr::system_languages(&tesseract)
                .iter()
                .any(|l| l == "vie")
                .then(|| "gói tiếng Việt cho bộ đọc chữ".to_string())
        }
        DepId::Ghostscript => engine::find_ghostscript().map(show),
        DepId::Poppler => engine::find_pdftoppm().map(show),
        DepId::Ffmpeg => engine::find_ffmpeg().map(show),
    }
}

fn method(env: &InstallEnv, id: DepId) -> String {
    if id == DepId::TesseractVie {
        return "Tải về thư mục Workbee".into();
    }
    match env.os {
        Os::Linux if env.pkexec && env.package_manager.is_some() => "Kho phần mềm của máy".into(),
        Os::Linux => "Kho phần mềm của máy".into(),
        Os::Windows if id == DepId::Ghostscript => "Bộ cài chính thức".into(),
        Os::Windows => "Trình cài ứng dụng của Windows".into(),
        Os::Macos if env.brew.is_some() => "Trình cài ứng dụng cho Mac".into(),
        Os::Macos => "Bộ cài chính thức".into(),
    }
}

pub fn status() -> DepsStatus {
    let env = install_env();
    let components = DepId::ALL
        .iter()
        .map(|&id| {
            let path = locate(id);
            let single = plan::plan(&env, &[id]);
            let note = single.unsupported.first().map(|(_, reason)| reason.clone());
            let needs_admin = single
                .steps
                .iter()
                .any(|s| matches!(s, Step::Run { admin: true, .. } | Step::WindowsGhostscript));
            Component {
                id,
                name: id.name(),
                purpose: id.purpose(),
                installed: path.is_some(),
                path,
                installable: note.is_none(),
                method: method(&env, id),
                needs_admin,
                size_hint: id.size_hint(),
                note,
            }
        })
        .collect();
    DepsStatus {
        os: env.os,
        components,
    }
}

// ------------------------------------------------------------------ cài đặt

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallArgs {
    pub ids: Vec<DepId>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub id: DepId,
    pub name: &'static str,
    pub ok: bool,
    pub message: String,
}

/// Cài các thành phần còn thiếu trong `ids`; trả kết quả từng thành phần sau khi dò lại.
pub fn install(args: InstallArgs, ctx: &mut ToolContext<'_>) -> Result<Vec<InstallResult>> {
    if args.ids.is_empty() {
        return Err(OfficeError::Invalid("Chưa chọn thành phần nào để cài.".into()));
    }
    let missing: Vec<DepId> = args
        .ids
        .iter()
        .copied()
        .filter(|id| locate(*id).is_none())
        .collect();
    let env = install_env();
    let plan = plan::plan(&env, &missing);
    let mut errors: Vec<(DepId, String)> = plan.unsupported.clone();
    let total = plan.steps.len();
    for (index, step) in plan.steps.iter().enumerate() {
        if (ctx.cancelled)() {
            for id in step.ids() {
                errors.push((id, "Đã dừng trước khi cài.".into()));
            }
            continue;
        }
        (ctx.progress)(index, total);
        if let Err(error) = run_step(step, ctx) {
            ctx.log_line(&format!("Lỗi: {error}"));
            for id in step.ids() {
                errors.push((id, error.to_string()));
            }
        }
    }
    (ctx.progress)(total, total);
    Ok(args
        .ids
        .iter()
        .map(|&id| {
            let found = locate(id);
            let error = errors.iter().find(|(e, _)| *e == id).map(|(_, m)| m.clone());
            let (ok, message) = match (found, error) {
                (Some(_), _) if !missing.contains(&id) => (true, format!("{} đã có sẵn.", id.name())),
                (Some(_), _) => (true, format!("Đã cài {}.", plan::lower_first(id.name()))),
                (None, Some(error)) => (false, error),
                (None, None) => (
                    false,
                    format!(
                        "Đã chạy bộ cài nhưng chưa thấy {}. Đóng hẳn rồi mở lại Workbee để nhận.",
                        plan::lower_first(id.name())
                    ),
                ),
            };
            InstallResult {
                id,
                name: id.name(),
                ok,
                message,
            }
        })
        .collect())
}

fn run_step(step: &Step, ctx: &mut ToolContext<'_>) -> Result<()> {
    match step {
        Step::Run {
            label,
            program,
            args,
            ..
        } => {
            ctx.log_line(&format!("{label}…"));
            let mut command = hidden_command(Path::new(program));
            command.args(args);
            let code = run_logged(command, ctx, label)?;
            match code {
                0 => Ok(()),
                // pkexec: 126 = người dùng đóng hộp thoại mật khẩu, 127 = không được cấp quyền.
                126 if program == "pkexec" => Err(OfficeError::Invalid(
                    "Bạn đã đóng hộp thoại mật khẩu nên chưa cài. Bấm lại và nhập mật khẩu máy.".into(),
                )),
                127 if program == "pkexec" => Err(OfficeError::Invalid(
                    "Tài khoản này không được phép cài phần mềm. Nhờ người quản trị máy cài giúp.".into(),
                )),
                // winget: gói đã cài sẵn (mã 0x8A15002B) vẫn tính là xong.
                code if program == "winget" && winget_already_installed(code) => Ok(()),
                code => Err(OfficeError::Invalid(format!(
                    "{label} không thành công (mã {code}). Xem chi tiết ở nhật ký cài."
                ))),
            }
        }
        Step::Tessdata => {
            let dir = tessdata_dir();
            download_tessdata(&dir, ctx)
        }
        Step::MacLibreofficeDmg { arch } => install_libreoffice_dmg(arch, ctx),
        Step::WindowsGhostscript => install_windows_ghostscript(ctx),
    }
}

/// Mã thoát winget khi gói đã có (APPINSTALLER_CLI_ERROR_PACKAGE_ALREADY_INSTALLED).
pub fn winget_already_installed(code: i32) -> bool {
    code as u32 == 0x8A15_002B
}

/// Chạy lệnh, đẩy từng dòng stdout/stderr vào nhật ký; dừng khi người dùng bấm Dừng hoặc quá giờ.
fn run_logged(mut command: Command, ctx: &mut ToolContext<'_>, what: &str) -> Result<i32> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| OfficeError::Invalid(format!("Không chạy được {what}: {e}")))?;
    let (sender, receiver) = mpsc::channel::<String>();
    let mut readers = Vec::new();
    for pipe in [
        child.stdout.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
        child.stderr.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let sender = sender.clone();
        readers.push(std::thread::spawn(move || {
            for line in BufReader::new(pipe).split(b'\n').map_while(|l| l.ok()) {
                // WHY tách theo \r: winget/curl vẽ thanh tiến trình bằng \r trên cùng một dòng.
                for part in String::from_utf8_lossy(&line).split('\r') {
                    let part = part.trim();
                    if !part.is_empty() && sender.send(part.to_string()).is_err() {
                        return;
                    }
                }
            }
        }));
    }
    drop(sender);
    let started = Instant::now();
    loop {
        while let Ok(line) = receiver.try_recv() {
            ctx.log_line(&line);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                for reader in readers {
                    let _ = reader.join();
                }
                while let Ok(line) = receiver.try_recv() {
                    ctx.log_line(&line);
                }
                return Ok(status.code().unwrap_or(-1));
            }
            Ok(None) => {}
            Err(e) => return Err(OfficeError::Invalid(format!("Lỗi khi chờ {what}: {e}"))),
        }
        if (ctx.cancelled)() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(OfficeError::Invalid("Đã dừng theo yêu cầu.".into()));
        }
        if started.elapsed() > STEP_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(OfficeError::Invalid(format!("{what} chạy quá lâu nên đã dừng.")));
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Tải `url` về `dest` bằng curl (có sẵn trên Linux, macOS, Windows 10+), ghi qua file tạm rồi đổi tên.
pub fn download(url: &str, dest: &Path, ctx: &mut ToolContext<'_>) -> Result<()> {
    let dir = dest.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| OfficeError::io(dir, e))?;
    let partial = dest.with_extension("part");
    let mut command = hidden_command(Path::new(curl_program()));
    command
        .args(["-fL", "--retry", "3", "--connect-timeout", "30", "-sS", "-o"])
        .arg(&partial)
        .arg(url);
    let code = run_logged(command, ctx, "Tải tệp")?;
    let size = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
    if code != 0 || size == 0 {
        let _ = std::fs::remove_file(&partial);
        return Err(OfficeError::Invalid(
            "Không tải được tệp cần cài. Kiểm tra kết nối mạng rồi thử lại.".into(),
        ));
    }
    std::fs::rename(&partial, dest).map_err(|e| OfficeError::io(dest, e))
}

fn curl_program() -> &'static str {
    if cfg!(target_os = "windows") {
        "curl.exe"
    } else {
        "curl"
    }
}

/// Đọc nội dung một URL nhỏ (trang liệt kê, JSON) qua curl.
fn fetch_text(url: &str) -> Result<String> {
    let mut command = hidden_command(Path::new(curl_program()));
    command.args(["-fsSL", "--retry", "3", "--connect-timeout", "30", url]);
    let output = engine::run_with_timeout(command, Duration::from_secs(120), "bộ tải tệp")?;
    if !output.status.success() {
        return Err(OfficeError::Invalid(
            "Không đọc được thông tin bản cài mới nhất. Kiểm tra kết nối mạng rồi thử lại.".into(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Tải dữ liệu Tesseract (vie, eng, osd) còn thiếu vào `dir`.
pub fn download_tessdata(dir: &Path, ctx: &mut ToolContext<'_>) -> Result<()> {
    for lang in TESSDATA_LANGS {
        if has_traineddata(dir, lang) {
            continue;
        }
        let language = match lang {
            "vie" => "tiếng Việt",
            "eng" => "tiếng Anh",
            _ => "nhận hướng trang",
        };
        ctx.log_line(&format!("Đang tải gói {language} cho bộ đọc chữ…"));
        download(&plan::tessdata_url(lang), &dir.join(format!("{lang}.traineddata")), ctx)?;
    }
    ctx.log_line("Đã có gói tiếng Việt cho bộ đọc chữ.");
    Ok(())
}

fn install_libreoffice_dmg(arch: &str, ctx: &mut ToolContext<'_>) -> Result<()> {
    ctx.log_line("Tìm bản mới nhất của bộ chuyển PDF…");
    let listing = fetch_text("https://download.documentfoundation.org/libreoffice/stable/")?;
    let version = plan::latest_libreoffice_version(&listing)
        .ok_or_else(|| OfficeError::Invalid("Không tìm được bản cài của bộ chuyển PDF để tải.".into()))?;
    let work = tempfile::tempdir().map_err(|e| OfficeError::io(std::env::temp_dir(), e))?;
    let dmg = work.path().join("LibreOffice.dmg");
    ctx.log_line(&format!("Đang tải bộ chuyển PDF bản {version} (khoảng 350 MB)…"));
    download(&plan::libreoffice_dmg_url(&version, arch), &dmg, ctx)?;
    let mount = work.path().join("mnt");
    std::fs::create_dir_all(&mount).map_err(|e| OfficeError::io(&mount, e))?;
    let mut attach = hidden_command(Path::new("hdiutil"));
    attach.args(["attach", "-nobrowse", "-readonly", "-mountpoint"]).arg(&mount).arg(&dmg);
    if run_logged(attach, ctx, "Mở tệp cài")? != 0 {
        return Err(OfficeError::Invalid("Không mở được tệp cài của bộ chuyển PDF.".into()));
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| OfficeError::Invalid("Không xác định được thư mục người dùng.".into()))?;
    let apps = home.join("Applications");
    std::fs::create_dir_all(&apps).map_err(|e| OfficeError::io(&apps, e))?;
    ctx.log_line("Chép bộ chuyển PDF vào thư mục Ứng dụng…");
    let mut copy = hidden_command(Path::new("ditto"));
    copy.arg(mount.join("LibreOffice.app")).arg(apps.join("LibreOffice.app"));
    let copied = run_logged(copy, ctx, "Chép bộ chuyển PDF");
    let mut detach = hidden_command(Path::new("hdiutil"));
    detach.args(["detach", "-quiet"]).arg(&mount);
    let _ = run_logged(detach, ctx, "Đóng tệp cài");
    match copied? {
        0 => Ok(()),
        code => Err(OfficeError::Invalid(format!("Không chép được bộ chuyển PDF (mã {code})."))),
    }
}

fn install_windows_ghostscript(ctx: &mut ToolContext<'_>) -> Result<()> {
    ctx.log_line("Tìm bản mới nhất của bộ nén PDF mạnh…");
    let release = fetch_text("https://api.github.com/repos/ArtifexSoftware/ghostpdl-downloads/releases/latest")?;
    let url = plan::ghostscript_asset_url(&release)
        .ok_or_else(|| OfficeError::Invalid("Không tìm được bộ cài của bộ nén PDF mạnh để tải.".into()))?;
    let work = tempfile::tempdir().map_err(|e| OfficeError::io(std::env::temp_dir(), e))?;
    let setup = work.path().join("ghostscript-setup.exe");
    ctx.log_line("Đang tải bộ nén PDF mạnh…");
    download(&url, &setup, ctx)?;
    ctx.log_line("Đang cài bộ nén PDF mạnh (Windows sẽ hỏi quyền một lần)…");
    // WHY Start-Process -Verb RunAs: bộ cài Ghostscript ghi vào Program Files nên cần UAC; /S = cài im lặng.
    let script = format!(
        "$p = Start-Process -FilePath '{}' -ArgumentList '/S' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
        setup.display().to_string().replace('\'', "''")
    );
    let mut command = hidden_command(Path::new("powershell"));
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    match run_logged(command, ctx, "Cài bộ nén PDF mạnh")? {
        0 => Ok(()),
        code => Err(OfficeError::Invalid(format!(
            "Chưa cài được bộ nén PDF mạnh (mã {code}). Nếu Windows hỏi quyền, hãy bấm Có."
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winget_already_installed_code_is_success() {
        assert!(winget_already_installed(0x8A15_002Bu32 as i32));
        assert!(!winget_already_installed(1));
    }

    #[test]
    fn tessdata_dir_follows_the_workbee_data_dir() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("WORKBEE_DATA_DIR", dir.path());
        assert_eq!(tessdata_dir(), dir.path().join("tessdata"));
        assert_eq!(local_tessdata(), None);
        std::fs::create_dir_all(tessdata_dir()).unwrap();
        std::fs::write(tessdata_dir().join("vie.traineddata"), b"x").unwrap();
        std::fs::write(tessdata_dir().join("eng.traineddata"), b"x").unwrap();
        assert_eq!(local_tessdata(), Some(dir.path().join("tessdata")));
        std::env::remove_var("WORKBEE_DATA_DIR");
    }

    #[test]
    fn status_lists_every_component() {
        let status = status();
        assert_eq!(status.components.len(), DepId::ALL.len());
        assert!(status.components.iter().all(|c| !c.purpose.is_empty()));
    }
}
