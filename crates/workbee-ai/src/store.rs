//! Kho gói AI trên máy: dò trạng thái, tải (tiếp tục khi đứt mạng, kiểm SHA-256), giải nén bộ máy, xoá.
//! Mọi thứ nằm trong `<thư mục dữ liệu Workbee>/ai`, không cần quyền quản trị.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use sha2::{Digest, Sha256};
use workbee_office::error::{OfficeError, Result};
use workbee_office::pdf::engine::hidden_command;
use workbee_office::tools::ToolContext;

use crate::catalog::{Asset, Engine, Pack, PackId, Unpack};

/// Thư mục gốc của AI (cho phép đổi bằng `WORKBEE_AI_DIR` khi thử nghiệm).
pub fn ai_dir() -> PathBuf {
    std::env::var_os("WORKBEE_AI_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| workbee_office::deps::data_dir().join("ai"))
}

pub fn models_dir() -> PathBuf {
    ai_dir().join("models")
}

fn engines_dir() -> PathBuf {
    ai_dir().join("engine")
}

/// Đường dẫn tệp model đã tải.
pub fn model_path(asset: &Asset) -> PathBuf {
    models_dir().join(asset.name)
}

fn marker(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".ok");
    path.with_file_name(name)
}

/// Tệp/thư mục đã tải xong và đúng bản trong danh mục: dấu `.ok` ghi SHA-256 của bản đã cài.
/// WHY so nội dung dấu: danh mục đổi bản (vd. bộ nghe CPU → bản card đồ hoạ) thì máy cũ tự tải lại phần đổi.
fn ready(path: &Path, asset: &Asset) -> bool {
    path.exists() && std::fs::read_to_string(marker(path)).is_ok_and(|m| m.trim().eq_ignore_ascii_case(asset.sha256))
}

/// Tệp chạy của bộ máy nếu đã cài. Tìm trong cây thư mục giải nén vì mỗi bản đóng gói đặt khác nhau.
pub fn engine_program(engine: Engine) -> Option<PathBuf> {
    let dir = engines_dir().join(engine.dir_name());
    if !engine.asset().is_some_and(|asset| ready(&dir, &asset)) {
        return None;
    }
    find_file(&dir, engine.program(), 4)
}

fn find_file(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    if depth == 0 {
        return None;
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .find_map(|e| find_file(&e.path(), name, depth - 1))
}

pub fn pack_installed(id: PackId) -> bool {
    let pack = Pack::get(id);
    pack.engine.is_none_or(|e| engine_program(e).is_some()) && pack.models.iter().all(|m| ready(&model_path(m), m))
}

// ------------------------------------------------------------------ trạng thái

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackStatus {
    pub id: PackId,
    pub name: &'static str,
    pub purpose: &'static str,
    pub installed: bool,
    /// Có bản cho hệ điều hành này không.
    pub available: bool,
    /// Dung lượng còn phải tải (byte).
    pub download_bytes: u64,
    /// Dung lượng trên đĩa khi đã cài (byte).
    pub disk_bytes: u64,
    pub min_ram_gb: u32,
    /// Workbee khuyên dùng gói này cho máy hiện tại.
    pub recommended: bool,
    /// Lý do chưa dùng được (nếu có).
    pub note: Option<String>,
    /// Có tệp tải dở (bấm Tải sẽ tải tiếp từ chỗ dở).
    pub partial: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    pub ram_gb: Option<u32>,
    pub packs: Vec<PackStatus>,
    /// Gói trợ lý đang dùng (bản đầy đủ nếu có, không thì bản nhẹ).
    pub assistant: Option<PackId>,
    pub listener: bool,
    pub photo: bool,
}

pub fn status() -> AiStatus {
    let ram = total_ram_gb();
    let packs = PackId::ALL
        .iter()
        .map(|&id| {
            let pack = Pack::get(id);
            // Gói không có bộ máy ngoài (model chạy trong app) thì máy nào cũng dùng được.
            let available = pack.engine.is_none_or(|e| e.asset().is_some());
            let installed = pack_installed(id);
            let missing: u64 = pack
                .models
                .iter()
                .filter(|m| !ready(&model_path(m), m))
                .map(|m| m.size)
                .sum::<u64>()
                + match pack.engine {
                    Some(e) if engine_program(e).is_none() => e.asset().map_or(0, |a| a.size),
                    _ => 0,
                };
            let recommended = match id {
                PackId::Assistant => ram.is_none_or(|r| r >= 12),
                PackId::AssistantLite => ram.is_some_and(|r| r < 12),
                PackId::Listener | PackId::Photo => true,
            };
            PackStatus {
                id,
                name: pack.name,
                purpose: pack.purpose,
                installed,
                available,
                download_bytes: missing,
                disk_bytes: pack.download_size(),
                min_ram_gb: pack.min_ram_gb,
                recommended,
                note: (!available).then(|| "Gói này chưa có bản cho máy này.".to_string()),
                partial: pack.models.iter().any(|m| model_path(m).with_extension("part").exists()),
            }
        })
        .collect();
    AiStatus {
        ram_gb: ram,
        packs,
        assistant: assistant_pack(),
        listener: pack_installed(PackId::Listener),
        photo: pack_installed(PackId::Photo),
    }
}

/// Gói trợ lý dùng cho việc: ưu tiên bản đầy đủ.
pub fn assistant_pack() -> Option<PackId> {
    [PackId::Assistant, PackId::AssistantLite].into_iter().find(|&id| pack_installed(id))
}

/// RAM của máy (GB, làm tròn).
pub fn total_ram_gb() -> Option<u32> {
    let bytes = ram_bytes()?;
    Some(((bytes as f64) / 1024f64.powi(3)).round() as u32)
}

#[cfg(target_os = "linux")]
fn ram_bytes() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: u64 = info.lines().find(|l| l.starts_with("MemTotal:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

#[cfg(target_os = "macos")]
fn ram_bytes() -> Option<u64> {
    let out = std::process::Command::new("sysctl").args(["-n", "hw.memsize"]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[cfg(windows)]
fn ram_bytes() -> Option<u64> {
    let mut command = hidden_command(Path::new("powershell.exe"));
    command.args(["-NoProfile", "-Command", "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory"]);
    let out = command.output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn ram_bytes() -> Option<u64> {
    None
}

// ------------------------------------------------------------------ cài, xoá

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallReply {
    pub status: AiStatus,
}

/// Tải đủ bộ máy + model của gói. Tiến độ báo theo MB qua `ctx.progress`.
pub fn install(id: PackId, ctx: &mut ToolContext<'_>) -> Result<InstallReply> {
    let pack = Pack::get(id);
    let mut todo: Vec<(Asset, PathBuf)> = Vec::new();
    if let Some(engine) = pack.engine {
        let asset = engine.asset().ok_or_else(|| OfficeError::Invalid(format!("{} chưa có bản cho máy này.", pack.name)))?;
        if engine_program(engine).is_none() {
            todo.push((asset, engines_dir().join(engine.dir_name())));
        }
    }
    for model in &pack.models {
        let path = model_path(model);
        if !ready(&path, model) {
            todo.push((*model, path));
        }
    }
    let total_mb = mb(todo.iter().map(|(a, _)| a.size).sum());
    let mut done_mb = 0usize;
    for (asset, target) in todo {
        ctx.log_line(&format!("Đang tải {} ({} MB)…", pack.name, mb(asset.size)));
        let file = fetch(&asset, &target, done_mb, total_mb, ctx)?;
        if asset.unpack != Unpack::None {
            ctx.log_line("Đang giải nén…");
            unpack(&file, &target, asset.unpack)?;
            let _ = std::fs::remove_file(&file);
        }
        std::fs::write(marker(&target), asset.sha256).map_err(|e| OfficeError::io(&target, e))?;
        done_mb += mb(asset.size);
        (ctx.progress)(done_mb, total_mb.max(1));
    }
    Ok(InstallReply { status: status() })
}

/// Xoá model của gói; bộ máy chỉ xoá khi không còn gói nào dùng.
pub fn remove(id: PackId) -> Result<AiStatus> {
    crate::engine::stop();
    let pack = Pack::get(id);
    for model in &pack.models {
        let path = model_path(model);
        for p in [marker(&path), path.clone(), path.with_extension("part")] {
            if p.exists() {
                std::fs::remove_file(&p).map_err(|e| OfficeError::io(&p, e))?;
            }
        }
    }
    let Some(engine) = pack.engine else {
        return Ok(status());
    };
    let still_used = PackId::ALL
        .iter()
        .any(|&other| other != id && Pack::get(other).engine == Some(engine) && pack_installed(other));
    if !still_used {
        let dir = engines_dir().join(engine.dir_name());
        let _ = std::fs::remove_file(marker(&dir));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| OfficeError::io(&dir, e))?;
        }
    }
    Ok(status())
}

fn mb(bytes: u64) -> usize {
    (bytes / (1024 * 1024)) as usize
}

fn curl_program() -> &'static str {
    if cfg!(windows) {
        "curl.exe"
    } else {
        "curl"
    }
}

/// Tải một tệp về `<target>.part` (tiếp tục từ chỗ dở), kiểm SHA-256, trả đường dẫn tệp đã tải.
fn fetch(asset: &Asset, target: &Path, done_mb: usize, total_mb: usize, ctx: &mut ToolContext<'_>) -> Result<PathBuf> {
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| OfficeError::io(dir, e))?;
    let partial = if asset.unpack == Unpack::None {
        target.with_extension("part")
    } else {
        dir.join(format!("{}.download", asset.name))
    };
    // Tệp dở lớn hơn tệp thật (lỗi lần trước) thì tải lại từ đầu.
    if std::fs::metadata(&partial).is_ok_and(|m| m.len() > asset.size) {
        let _ = std::fs::remove_file(&partial);
    }
    for attempt in 1..=3 {
        let mut command = hidden_command(Path::new(curl_program()));
        command
            .args(["-fL", "-sS", "--connect-timeout", "30", "--retry", "5", "-C", "-", "-o"])
            .arg(&partial)
            .arg(asset.url)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|e| OfficeError::Invalid(format!("Không chạy được bộ tải tệp: {e}")))?;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| OfficeError::io(&partial, e))? {
                break status;
            }
            if (ctx.cancelled)() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(OfficeError::Invalid("Đã dừng tải. Lần sau bấm Tải sẽ tải tiếp từ chỗ dở.".into()));
            }
            let have = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
            (ctx.progress)(done_mb + mb(have), total_mb.max(1));
            std::thread::sleep(Duration::from_millis(400));
        };
        let have = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
        if status.success() && have == asset.size {
            break;
        }
        let mut reason = String::new();
        if let Some(mut err) = child.stderr.take() {
            let _ = err.read_to_string(&mut reason);
        }
        tracing::warn!(attempt, url = asset.url, %reason, "tải gói AI chưa xong");
        if attempt == 3 {
            return Err(OfficeError::Invalid(
                "Chưa tải được gói AI (mạng chập chờn hoặc bị chặn). Bấm Tải lại để tải tiếp từ chỗ dở.".into(),
            ));
        }
    }
    ctx.log_line("Đang kiểm tra tệp tải về…");
    let actual = sha256_file(&partial)?;
    if !actual.eq_ignore_ascii_case(asset.sha256) {
        let _ = std::fs::remove_file(&partial);
        return Err(OfficeError::Invalid(
            "Tệp tải về bị lỗi (không khớp mã kiểm tra) nên đã xoá. Bấm Tải lại.".into(),
        ));
    }
    if asset.unpack == Unpack::None {
        std::fs::rename(&partial, target).map_err(|e| OfficeError::io(target, e))?;
        return Ok(target.to_path_buf());
    }
    Ok(partial)
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path).map_err(|e| OfficeError::io(path, e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf).map_err(|e| OfficeError::io(path, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Giải nén bộ máy vào `dest` (xoá bản cũ trước).
fn unpack(archive: &Path, dest: &Path, kind: Unpack) -> Result<()> {
    if dest.exists() {
        std::fs::remove_dir_all(dest).map_err(|e| OfficeError::io(dest, e))?;
    }
    std::fs::create_dir_all(dest).map_err(|e| OfficeError::io(dest, e))?;
    let file = std::fs::File::open(archive).map_err(|e| OfficeError::io(archive, e))?;
    match kind {
        Unpack::TarGz => {
            let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
            tar.set_preserve_permissions(true);
            tar.unpack(dest).map_err(|e| OfficeError::io(dest, e))?;
        }
        Unpack::Zip => {
            let mut zip = zip::ZipArchive::new(file)
                .map_err(|e| OfficeError::Invalid(format!("Gói tải về bị hỏng: {e}")))?;
            zip.extract(dest).map_err(|e| OfficeError::Invalid(format!("Không giải nén được gói: {e}")))?;
        }
        Unpack::None => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_program_in_nested_folder() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("llama-b1").join("bin");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("llama-server"), b"").unwrap();
        assert_eq!(find_file(dir.path(), "llama-server", 4), Some(nested.join("llama-server")));
        assert_eq!(find_file(dir.path(), "missing", 4), None);
    }

    #[test]
    fn sha256_matches_known_value() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(sha256_file(&file).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
