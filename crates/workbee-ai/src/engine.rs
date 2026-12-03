//! Máy chủ AI cục bộ: bật `llama-server` khi có việc, giữ một model trong bộ nhớ, tự tắt sau 5 phút rảnh
//! để trả RAM/VRAM. Chỉ nghe ở `127.0.0.1`, cổng ngẫu nhiên.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use workbee_office::error::{OfficeError, Result};
use workbee_office::pdf::engine::hidden_command;

use crate::catalog::{Engine, Pack, PackId};
use crate::http;
use crate::store;

const IDLE_STOP: Duration = Duration::from_secs(300);
const START_TIMEOUT: Duration = Duration::from_secs(240);
/// Ngữ cảnh đủ cho văn bản ~40 trang; model hỗ trợ dài hơn nhưng tốn RAM.
const CONTEXT: u32 = 32_768;

struct Running {
    child: Child,
    port: u16,
    pack: PackId,
}

static SERVER: Mutex<Option<Running>> = Mutex::new(None);
static BUSY: AtomicUsize = AtomicUsize::new(0);
static LAST_USED: AtomicU64 = AtomicU64::new(0);
static WATCHER: Once = Once::new();

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn lock() -> std::sync::MutexGuard<'static, Option<Running>> {
    SERVER.lock().unwrap_or_else(|p| p.into_inner())
}

/// Tắt máy chủ AI nếu đang chạy (khi thoát app, xoá gói, đổi model).
pub fn stop() {
    if let Some(mut running) = lock().take() {
        let _ = running.child.kill();
        let _ = running.child.wait();
        tracing::info!("đã tắt máy chủ AI");
    }
}

/// Đang giữ máy chủ cho một việc; thả ra thì đếm giờ rảnh lại từ đầu.
pub struct Lease {
    pub port: u16,
}

impl Drop for Lease {
    fn drop(&mut self) {
        LAST_USED.store(now(), Ordering::SeqCst);
        BUSY.fetch_sub(1, Ordering::SeqCst);
    }
}

fn start_watcher() {
    WATCHER.call_once(|| {
        let _ = std::thread::Builder::new().name("workbee-ai-idle".into()).spawn(|| loop {
            std::thread::sleep(Duration::from_secs(20));
            let idle = now().saturating_sub(LAST_USED.load(Ordering::SeqCst));
            if BUSY.load(Ordering::SeqCst) == 0 && idle >= IDLE_STOP.as_secs() && lock().is_some() {
                tracing::info!(idle, "máy chủ AI rảnh lâu, tắt để trả bộ nhớ");
                stop();
            }
        });
    });
}

/// Gói trợ lý để dùng, hoặc lỗi dễ hiểu khi chưa tải.
pub fn require_assistant() -> Result<PackId> {
    store::assistant_pack().ok_or_else(|| {
        OfficeError::Invalid("Chưa có Gói trợ lý. Vào Cài đặt › Gói AI, bấm Tải (một lần, dùng không cần mạng).".into())
    })
}

/// Lấy máy chủ đang chạy đúng gói `pack`, bật mới nếu cần.
pub fn acquire(pack: PackId, cancelled: &dyn Fn() -> bool) -> Result<Lease> {
    start_watcher();
    BUSY.fetch_add(1, Ordering::SeqCst);
    LAST_USED.store(now(), Ordering::SeqCst);
    let result = ensure(pack, cancelled);
    match result {
        Ok(port) => Ok(Lease { port }),
        Err(error) => {
            BUSY.fetch_sub(1, Ordering::SeqCst);
            Err(error)
        }
    }
}

fn ensure(pack: PackId, cancelled: &dyn Fn() -> bool) -> Result<u16> {
    let mut guard = lock();
    if let Some(running) = guard.as_mut() {
        let alive = running.child.try_wait().map(|s| s.is_none()).unwrap_or(false);
        if alive && running.pack == pack {
            return Ok(running.port);
        }
        let _ = running.child.kill();
        let _ = running.child.wait();
        *guard = None;
    }
    let spec = Pack::get(pack);
    if spec.engine != Some(Engine::Llama) {
        return Err(OfficeError::Invalid("Gói này không chạy trên máy chủ chữ/ảnh.".into()));
    }
    let program = store::engine_program(Engine::Llama)
        .ok_or_else(|| OfficeError::Invalid("Bộ máy AI chưa cài đủ. Tải lại gói trong Cài đặt › Gói AI.".into()))?;
    let model = store::model_path(&spec.models[0]);
    let eyes = spec.models.get(1).map(store::model_path);
    let port = free_port()?;
    let log_path = store::ai_dir().join("may-chu.log");
    let log = std::fs::File::create(&log_path).map_err(|e| OfficeError::io(&log_path, e))?;
    let mut command = hidden_command(&program);
    command
        .arg("-m")
        .arg(&model)
        .args(["--host", "127.0.0.1", "--port", &port.to_string()])
        .args(["-c", &CONTEXT.to_string(), "-np", "1", "--jinja", "--no-webui", "--reasoning-budget", "0"])
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone().map_err(|e| OfficeError::io(&log_path, e))?))
        .stderr(Stdio::from(log));
    if let Some(eyes) = &eyes {
        command.arg("--mmproj").arg(eyes);
    }
    if let Some(device) = best_device(&program) {
        command.args(["--device", &device]);
    }
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    die_with_parent(&mut command);
    tracing::info!(port, model = %model.display(), "bật máy chủ AI");
    let child = spawn_detached(command).map_err(|e| OfficeError::Invalid(format!("Không bật được máy chủ AI: {e}")))?;
    *guard = Some(Running { child, port, pack });
    drop(guard);
    wait_ready(port, &log_path, cancelled)?;
    Ok(port)
}

fn wait_ready(port: u16, log_path: &Path, cancelled: &dyn Fn() -> bool) -> Result<()> {
    let started = Instant::now();
    loop {
        if cancelled() {
            stop();
            return Err(OfficeError::Invalid("Đã dừng.".into()));
        }
        if let Ok(response) = http::request(port, "GET", "/health", None, Duration::from_secs(3)) {
            if response.status == 200 {
                return Ok(());
            }
        }
        let exited = lock()
            .as_mut()
            .is_none_or(|r| r.child.try_wait().map(|s| s.is_some()).unwrap_or(true));
        if exited || started.elapsed() > START_TIMEOUT {
            stop();
            let tail = std::fs::read_to_string(log_path)
                .unwrap_or_default()
                .lines()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            tracing::error!(%tail, "máy chủ AI không khởi động được");
            return Err(OfficeError::Invalid(
                "Máy chủ AI không khởi động được (máy có thể thiếu bộ nhớ). Đóng bớt ứng dụng rồi thử lại, hoặc dùng Gói trợ lý nhẹ.".into(),
            ));
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

fn free_port() -> Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|e| OfficeError::Invalid(format!("Không mở được cổng cho máy chủ AI: {e}")))?;
    listener
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| OfficeError::Invalid(format!("Không mở được cổng cho máy chủ AI: {e}")))
}

/// Bật tiến trình từ một luồng sống suốt đời app. WHY: trên Linux, tín hiệu "cha chết" (PR_SET_PDEATHSIG)
/// gắn với *luồng* đã bật tiến trình chứ không phải cả app; bật từ luồng việc tạm thời thì luồng đó kết
/// thúc là máy chủ AI bị tắt theo, lần sau phải nạp lại model (QA thấy máy chủ thành `<defunct>` sau mỗi việc).
fn spawn_detached(command: std::process::Command) -> std::io::Result<Child> {
    use std::sync::mpsc::{channel, Sender};
    type Request = (std::process::Command, Sender<std::io::Result<Child>>);
    static SPAWNER: Mutex<Option<Sender<Request>>> = Mutex::new(None);
    let mut guard = SPAWNER.lock().unwrap_or_else(|p| p.into_inner());
    if guard.is_none() {
        let (tx, rx) = channel::<Request>();
        std::thread::Builder::new().name("workbee-ai-spawner".into()).spawn(move || {
            for (mut command, reply) in rx {
                let _ = reply.send(command.spawn());
            }
        })?;
        *guard = Some(tx);
    }
    let (reply_tx, reply_rx) = channel();
    guard
        .as_ref()
        .ok_or_else(|| std::io::Error::other("không có luồng bật máy chủ"))?
        .send((command, reply_tx))
        .map_err(|_| std::io::Error::other("luồng bật máy chủ đã dừng"))?;
    drop(guard);
    reply_rx.recv().map_err(|_| std::io::Error::other("luồng bật máy chủ không trả lời"))?
}

/// Máy chủ AI chết theo app trên Linux (app bị tắt đột ngột thì không để lại tiến trình chiếm RAM).
#[cfg(target_os = "linux")]
pub fn die_with_parent(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: chỉ gọi prctl, an toàn giữa fork và exec.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
}

#[cfg(not(target_os = "linux"))]
pub fn die_with_parent(_command: &mut std::process::Command) {}

/// Card đồ hoạ nên dùng. WHY: máy có cả card rời lẫn card tích hợp thì bộ máy có thể chia model sang
/// card tích hợp (bộ nhớ chung với RAM, chậm); chọn card rời, không có thì card nhiều bộ nhớ nhất.
fn best_device(program: &Path) -> Option<String> {
    static DEVICE: Mutex<Option<Option<String>>> = Mutex::new(None);
    let mut cached = DEVICE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(device) = cached.as_ref() {
        return device.clone();
    }
    let mut command = hidden_command(program);
    command.arg("--list-devices").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    let output = command.output().ok();
    let text = output
        .map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
        .unwrap_or_default();
    let choice = pick_device(&text);
    tracing::info!(?choice, "chọn card đồ hoạ cho AI");
    *cached = Some(choice.clone());
    choice
}

/// Card tích hợp dùng chung RAM (máy văn phòng phổ biến). Chip Apple cũng dùng chung bộ nhớ nhưng nhanh, không tính.
pub fn integrated_gpu(name: &str) -> bool {
    let n = name.to_lowercase();
    ["intel(r) graphics", "intel(r) uhd", "intel(r) hd", "iris", "radeon(tm) graphics", "radeon graphics", "radeon vega", "llvmpipe", "lavapipe"]
        .iter()
        .any(|k| n.contains(k))
}

/// Chọn từ danh sách dạng `  Vulkan0: NVIDIA GeForce RTX 5060 Ti (16311 MiB, 15060 MiB free)`.
/// Có card rời → card rời. Chỉ có card tích hợp → `none` (chạy CPU). WHY: máy 169 đo trợ lý trên card Intel
/// tích hợp chạy quá 30 phút chưa xong bộ thử mà CPU xong trong ~5 phút; bộ nghe card tích hợp cũng chậm hơn CPU.
fn pick_device(list: &str) -> Option<String> {
    let devices: Vec<(String, String, u64)> = list
        .lines()
        .filter_map(|line| {
            let (id, rest) = line.trim().split_once(": ")?;
            if id.contains(' ') || id.is_empty() {
                return None;
            }
            let mib = rest
                .rsplit_once('(')
                .and_then(|(_, m)| m.split_whitespace().next())
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0);
            Some((id.to_string(), rest.to_lowercase(), mib))
        })
        .collect();
    if devices.is_empty() {
        return None;
    }
    if devices.iter().all(|(_, name, _)| integrated_gpu(name)) {
        return Some("none".into());
    }
    if devices.len() == 1 {
        return None;
    }
    devices
        .iter()
        .filter(|(_, name, _)| !integrated_gpu(name))
        .max_by_key(|(_, _, mib)| *mib)
        .map(|(id, _, _)| id.clone())
}

// ------------------------------------------------------------------ trò chuyện

/// Ảnh đính kèm (JPEG đã thu nhỏ).
pub struct Image {
    pub jpeg: Vec<u8>,
}

/// Một yêu cầu tới trợ lý.
pub struct Ask<'a> {
    pub system: Option<&'a str>,
    pub prompt: &'a str,
    pub images: &'a [Image],
    pub max_tokens: u32,
    /// Bắt trả JSON hợp lệ.
    pub json: bool,
}

/// Gửi yêu cầu, nhận chữ theo luồng: `on_token` nhận từng mẩu chữ ngay khi model viết ra.
pub fn ask(lease: &Lease, ask: &Ask<'_>, cancelled: &dyn Fn() -> bool, on_token: &mut dyn FnMut(&str)) -> Result<String> {
    use base64::Engine as _;
    let mut content: Vec<Value> = ask
        .images
        .iter()
        .map(|img| {
            json!({"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&img.jpeg))}})
        })
        .collect();
    content.push(json!({"type": "text", "text": ask.prompt}));
    let mut messages = Vec::new();
    if let Some(system) = ask.system {
        messages.push(json!({"role": "system", "content": system}));
    }
    messages.push(json!({"role": "user", "content": content}));
    let mut body = json!({
        "messages": messages,
        "stream": true,
        "temperature": 0.2,
        "top_p": 0.9,
        "max_tokens": ask.max_tokens,
        "chat_template_kwargs": {"enable_thinking": false},
    });
    if ask.json {
        body["response_format"] = json!({"type": "json_object"});
        body["temperature"] = json!(0);
    }
    let response = http::request(
        lease.port,
        "POST",
        "/v1/chat/completions",
        Some(&body.to_string()),
        Duration::from_secs(600),
    )?;
    if response.status != 200 {
        let status = response.status;
        let detail = response.text().unwrap_or_default();
        tracing::error!(status, %detail, "máy chủ AI báo lỗi");
        let hint = if detail.contains("exceed") || detail.contains("context") {
            "Văn bản quá dài cho một lần đọc. Chia nhỏ văn bản rồi thử lại."
        } else {
            "Máy chủ AI báo lỗi. Thử lại; nếu vẫn lỗi, khởi động lại Workbee."
        };
        return Err(OfficeError::Invalid(hint.into()));
    }
    let mut out = String::new();
    let mut stopped = false;
    response.lines(|line| {
        if cancelled() {
            stopped = true;
            return Ok(false);
        }
        let Some(data) = line.strip_prefix("data: ") else { return Ok(true) };
        if data == "[DONE]" {
            return Ok(false);
        }
        if let Ok(event) = serde_json::from_str::<Value>(data) {
            if let Some(piece) = event["choices"][0]["delta"]["content"].as_str() {
                out.push_str(piece);
                on_token(piece);
            }
        }
        Ok(true)
    })?;
    if stopped {
        return Err(OfficeError::Invalid("Đã dừng.".into()));
    }
    Ok(out)
}

/// Thư mục log máy chủ (để báo lỗi chi tiết khi cần).
pub fn log_file() -> PathBuf {
    store::ai_dir().join("may-chu.log")
}

/// Đọc nhanh phần đầu log (chẩn đoán).
pub fn log_head() -> String {
    let mut text = String::new();
    if let Ok(mut f) = std::fs::File::open(log_file()) {
        let _ = f.by_ref().take(4096).read_to_string(&mut text);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_discrete_gpu_over_bigger_integrated() {
        let list = "Available devices:\n  Vulkan0: NVIDIA GeForce RTX 5060 Ti (16311 MiB, 15060 MiB free)\n  Vulkan1: Intel(R) Graphics (RPL-S) (23893 MiB, 19127 MiB free)\n";
        assert_eq!(pick_device(list).as_deref(), Some("Vulkan0"));
    }

    #[test]
    fn integrated_only_runs_on_cpu() {
        assert_eq!(pick_device("Available devices:\n  Vulkan0: Intel(R) UHD Graphics 620 (8000 MiB, 7000 MiB free)\n").as_deref(), Some("none"));
        assert_eq!(pick_device("  Vulkan0: AMD Radeon(TM) Graphics (4000 MiB, 3000 MiB free)\n").as_deref(), Some("none"));
    }

    #[test]
    fn single_discrete_or_apple_needs_no_choice() {
        assert_eq!(pick_device("  Vulkan0: NVIDIA GeForce GTX 1650 (4096 MiB, 3000 MiB free)\n"), None);
        assert_eq!(pick_device("  MTL0: Apple M2 (16384 MiB, 12000 MiB free)\n"), None);
    }

    #[test]
    fn unknown_card_beats_integrated() {
        let list = "  Vulkan0: Intel(R) UHD (4000 MiB, 3000 MiB free)\n  Vulkan1: Some GPU (8000 MiB, 7000 MiB free)\n";
        assert_eq!(pick_device(list).as_deref(), Some("Vulkan1"));
    }
}
