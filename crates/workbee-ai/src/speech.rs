//! Ghi âm/video → chữ tiếng Việt (bộ nghe), thêm dấu câu bằng trợ lý (nếu có), xuất TXT/SRT/Word,
//! và lập biên bản cuộc họp theo văn phong Nghị định 30.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use workbee_office::error::{OfficeError, Result};
use workbee_office::output::atomic_write;
use workbee_office::pdf::doc::sibling;
use workbee_office::pdf::engine::hidden_command;
use workbee_office::task::FileReport;
use workbee_office::tools::ToolContext;

use crate::catalog::{Engine, Pack, PackId};
use crate::engine::{self, Ask, Lease};
use crate::scan::markdown_to_docx;
use crate::store;
use crate::text::{split_parts, SYSTEM};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechOutput {
    Txt,
    Srt,
    Docx,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeArgs {
    pub files: Vec<PathBuf>,
    #[serde(default = "default_outputs")]
    pub outputs: Vec<SpeechOutput>,
    /// Thêm dấu câu, viết hoa bằng trợ lý (cần Gói trợ lý).
    #[serde(default = "yes")]
    pub punctuate: bool,
    /// Lập biên bản họp (cần Gói trợ lý).
    #[serde(default)]
    pub minutes: bool,
    /// Thông tin cuộc họp người dùng gõ thêm (tên, thời gian, địa điểm, chủ trì…).
    #[serde(default)]
    pub meeting: String,
}

fn default_outputs() -> Vec<SpeechOutput> {
    vec![SpeechOutput::Docx]
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeReply {
    pub reports: Vec<FileReport>,
    /// Bản chép lời của tệp cuối (để giao diện hiện ngay).
    pub preview: String,
}

fn invalid(message: impl Into<String>) -> OfficeError {
    OfficeError::Invalid(message.into())
}

/// WAV đã đúng định dạng bộ nghe cần (PCM 16-bit, 16 kHz, một kênh): đọc đầu tệp RIFF.
pub fn is_listener_wav(path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let mut head = [0u8; 4096];
    let n = std::io::Read::read(&mut file, &mut head).unwrap_or(0);
    let head = &head[..n];
    if n < 36 || &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return false;
    }
    let mut at = 12;
    while at + 8 <= head.len() {
        let size = u32::from_le_bytes([head[at + 4], head[at + 5], head[at + 6], head[at + 7]]) as usize;
        if &head[at..at + 4] == b"fmt " && at + 24 <= head.len() {
            let f = &head[at + 8..];
            let format = u16::from_le_bytes([f[0], f[1]]);
            let channels = u16::from_le_bytes([f[2], f[3]]);
            let rate = u32::from_le_bytes([f[4], f[5], f[6], f[7]]);
            let bits = u16::from_le_bytes([f[14], f[15]]);
            return format == 1 && channels == 1 && rate == 16_000 && bits == 16;
        }
        at += 8 + size + (size & 1);
    }
    false
}

/// Đổi âm thanh/video sang WAV 16 kHz mono (định dạng bộ nghe cần) bằng ffmpeg đi kèm.
/// WAV đã đúng định dạng thì chép thẳng: máy chưa có ffmpeg vẫn chép lời được tệp ghi âm chuẩn.
fn to_wav(input: &Path, wav: &Path) -> Result<()> {
    if is_listener_wav(input) {
        std::fs::copy(input, wav).map_err(|e| OfficeError::io(input, e))?;
        return Ok(());
    }
    let ffmpeg = workbee_core::find_ffmpeg().ok_or_else(|| invalid("Thiếu bộ xử lý âm thanh. Vào Cài đặt › Thành phần bổ sung để cài."))?;
    let mut command = hidden_command(&ffmpeg);
    command
        .args(["-v", "error", "-y", "-i"])
        .arg(input)
        .args(["-vn", "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(wav);
    let output = command.output().map_err(|e| invalid(format!("Không chạy được bộ xử lý âm thanh: {e}")))?;
    if !output.status.success() {
        return Err(invalid(format!(
            "Không đọc được âm thanh của {}: {}",
            input.file_name().unwrap_or_default().to_string_lossy(),
            String::from_utf8_lossy(&output.stderr).lines().last().unwrap_or("tệp hỏng hoặc không có tiếng")
        )));
    }
    Ok(())
}

/// Chọn card cho bộ nghe từ dòng `ggml_vulkan: N = TÊN … | uma: X |` (uma 1 = card tích hợp dùng chung RAM).
/// WHY: máy 169 đo được card rời chép 243 giây ghi âm trong 22 giây, card tích hợp mất 307 giây (chậm hơn CPU).
/// Thiết bị cho bộ nghe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerDevice {
    Gpu(usize),
    Cpu,
}

pub fn pick_listener_device(log: &str) -> Option<ListenerDevice> {
    let devices: Vec<(usize, bool)> = log
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("ggml_vulkan: ")?;
            let (index, info) = rest.split_once(" = ")?;
            let index: usize = index.trim().parse().ok()?;
            Some((index, info.contains("uma: 1")))
        })
        .collect();
    if devices.is_empty() {
        return None;
    }
    // Chỉ có card tích hợp (dùng chung RAM): CPU nhanh hơn (máy 169: card Intel 307 s, CPU ~6 phút khi
    // đang bị chương trình khác chiếm 5 nhân; máy rảnh CPU còn nhanh hơn).
    if devices.iter().all(|(_, shared)| *shared) {
        return Some(ListenerDevice::Cpu);
    }
    if devices.len() == 1 {
        return None;
    }
    devices.iter().find(|(_, shared)| !shared).map(|(i, _)| ListenerDevice::Gpu(*i))
}

/// Dò card một lần mỗi phiên: chạy bộ nghe trên 0,5 giây im lặng và đọc danh sách card nó in ra.
fn listener_device(program: &Path, model: &Path) -> Option<ListenerDevice> {
    static DEVICE: std::sync::Mutex<Option<Option<ListenerDevice>>> = std::sync::Mutex::new(None);
    let mut cached = DEVICE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(device) = *cached {
        return device;
    }
    let probe = (|| -> Option<ListenerDevice> {
        let dir = tempfile::tempdir().ok()?;
        let wav = dir.path().join("im-lang.wav");
        std::fs::write(&wav, silent_wav(8000)).ok()?;
        let mut command = hidden_command(program);
        command.arg("-m").arg(model).args(["-l", "vi", "-f"]).arg(&wav).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        if let Some(dir) = program.parent() {
            command.current_dir(dir);
            #[cfg(target_os = "linux")]
            command.env("LD_LIBRARY_PATH", dir);
        }
        let output = command.output().ok()?;
        pick_listener_device(&String::from_utf8_lossy(&output.stderr))
    })();
    tracing::info!(?probe, "chọn card cho bộ nghe");
    *cached = Some(probe);
    probe
}

/// WAV 16 kHz mono 16-bit toàn im lặng, `samples` mẫu.
fn silent_wav(samples: u32) -> Vec<u8> {
    let data = samples * 2;
    let mut wav = Vec::with_capacity(44 + data as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&16_000u32.to_le_bytes());
    wav.extend_from_slice(&32_000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    wav.resize(44 + data as usize, 0);
    wav
}

/// Chạy bộ nghe trên `wav`, báo tiến độ phần trăm, trả các đoạn có mốc thời gian.
fn listen(wav: &Path, out_base: &Path, ctx: &mut ToolContext<'_>, file_index: usize, files: usize) -> Result<Vec<Segment>> {
    let program = store::engine_program(Engine::Whisper).ok_or_else(|| invalid("Chưa có Gói nghe ghi âm. Vào Cài đặt › Gói AI để tải."))?;
    let model = store::model_path(&Pack::get(PackId::Listener).models[0]);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8);
    let device = listener_device(&program, &model);
    let mut command = hidden_command(&program);
    match device {
        Some(ListenerDevice::Gpu(index)) => {
            command.args(["-dev", &index.to_string()]);
        }
        Some(ListenerDevice::Cpu) => {
            command.arg("-ng");
        }
        None => {}
    }
    command
        .arg("-m")
        .arg(&model)
        // WHY -nt: bộ nghe tiếng Việt (tinh chỉnh không kèm dấu thời gian) giải mã kém khi bật dấu thời gian —
        // máy 169 đo 816/930 từ, sai 16,8%; tắt đi thì 926/930 từ, sai 5,2%. Mốc thời gian còn theo khúc 30 giây.
        .args(["-l", "vi", "-t", &threads.to_string(), "-nt", "-oj", "-pp", "-np", "-f"])
        .arg(wav)
        .arg("-of")
        .arg(out_base)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
        #[cfg(target_os = "linux")]
        command.env("LD_LIBRARY_PATH", dir);
    }
    engine::die_with_parent(&mut command);
    let mut child = command.spawn().map_err(|e| invalid(format!("Không bật được bộ nghe: {e}")))?;
    let stderr = child.stderr.take();
    if let Some(stderr) = stderr {
        for line in BufReader::new(stderr).lines().map_while(std::result::Result::ok) {
            if (ctx.cancelled)() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(invalid("Đã dừng."));
            }
            // "whisper_print_progress_callback: progress =  45%"
            if let Some(pct) = line.split("progress =").nth(1).and_then(|p| p.trim().trim_end_matches('%').trim().parse::<usize>().ok()) {
                (ctx.progress)(file_index * 100 + pct.min(100), files * 100);
            }
        }
    }
    let status = child.wait().map_err(|e| invalid(format!("Bộ nghe dừng bất thường: {e}")))?;
    let json_path = out_base.with_extension("json");
    if !status.success() || !json_path.exists() {
        return Err(invalid("Bộ nghe không chép được tệp này (tệp quá ngắn, không có tiếng, hoặc máy thiếu bộ nhớ)."));
    }
    let raw = std::fs::read(&json_path).map_err(|e| OfficeError::io(&json_path, e))?;
    parse_segments(&String::from_utf8_lossy(&raw))
}

/// Đọc JSON của bộ nghe: `{"transcription":[{"offsets":{"from":0,"to":3000},"text":"..."}]}`.
pub fn parse_segments(json: &str) -> Result<Vec<Segment>> {
    let value: Json = serde_json::from_str(json).map_err(|_| invalid("Kết quả của bộ nghe sai định dạng."))?;
    Ok(value["transcription"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|s| {
                    // Bộ nghe đôi khi mở đoạn bằng dấu câu của đoạn trước (".ba ngày mưa").
                    let text = s["text"].as_str()?.trim().trim_start_matches(['.', ',', ';', ' ']).trim().to_string();
                    (!text.is_empty()).then(|| Segment {
                        start_ms: s["offsets"]["from"].as_u64().unwrap_or(0),
                        end_ms: s["offsets"]["to"].as_u64().unwrap_or(0),
                        text,
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Thêm dấu câu/viết hoa cho từng lô đoạn; lô nào AI trả sai số dòng thì giữ nguyên bản gốc.
fn punctuate(segments: &mut [Segment], lease: &Lease, ctx: &mut ToolContext<'_>) -> Result<()> {
    // WHY lô theo số chữ, nhỏ: bộ nghe tiếng Việt trả đoạn dài ~30 giây; lô lớn thì JSON bị cắt cụt, và AI có xu
    // hướng tóm gọn đoạn dài (QA 02/12: mất 26% số từ). Lô ~600 ký tự giữ AI bám sát từng từ.
    let ranges = batch_ranges(segments, 600);
    let batches = ranges.len();
    let mut rejected = 0usize;
    for (b, range) in ranges.into_iter().enumerate() {
        let chunk = &mut segments[range];
        if (ctx.cancelled)() {
            return Err(invalid("Đã dừng."));
        }
        ctx.log_line(&format!("Đang thêm dấu câu ({}/{batches})…", b + 1));
        let lines_in: Vec<String> = chunk.iter().map(|s| s.text.clone()).collect();
        let prompt = format!(
            "Mỗi phần tử trong mảng JSON sau là lời nói tiếng Việt chép tự động, chưa có dấu câu và viết hoa. \
Với từng phần tử: chỉ thêm dấu câu (. , ? ! :) và viết hoa đầu câu, tên riêng. GIỮ NGUYÊN TỪNG TỪ: không bỏ, không thêm, \
không đổi, không sửa chính tả, không đổi chữ thành số, không tóm tắt. \
Trả về JSON {{\"lines\": [..]}} có đúng {} phần tử, cùng thứ tự.\n\n{}",
            chunk.len(),
            serde_json::to_string(&lines_in).unwrap_or_default()
        );
        let chars: usize = lines_in.iter().map(|t| t.chars().count()).sum();
        let ask = Ask { system: None, prompt: &prompt, images: &[], max_tokens: (chars as u32).saturating_mul(2).clamp(512, 4000), json: true };
        let lines: Vec<String> = engine::ask(lease, &ask, ctx.cancelled, &mut |_| {})
            .ok()
            .and_then(|reply| serde_json::from_str::<Json>(&reply).ok())
            .and_then(|v| v["lines"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()))
            .unwrap_or_default();
        let complete: bool = lines.len() == lines_in.len();
        for (i, segment) in chunk.iter_mut().enumerate() {
            match lines.get(i).filter(|_| complete) {
                Some(line) if same_words(&segment.text, line) => segment.text = line.trim().to_string(),
                _ => {
                    rejected += 1;
                    segment.text = plain_sentence(&segment.text);
                }
            }
        }
    }
    if rejected > 0 {
        tracing::warn!(rejected, total = segments.len(), "AI đổi từ khi thêm dấu câu, giữ lời gốc cho các đoạn đó");
    }
    Ok(())
}

/// Các từ (bỏ dấu câu, chữ thường) của một đoạn.
fn bare_words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '/' || c == '-'))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Bản có dấu câu giữ đúng lời gốc: lệch không quá 8% số từ (cho phép AI tách/gộp vài từ ghép).
/// WHY: bản chép lời là bằng chứng cuộc họp; AI "viết lại cho hay" là sai, thà để chữ thường còn hơn sai lời.
pub fn same_words(original: &str, punctuated: &str) -> bool {
    let a = bare_words(original);
    let b = bare_words(punctuated);
    if a.is_empty() {
        return b.is_empty();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            cur.push((prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + usize::from(x != y)));
        }
        prev = cur;
    }
    prev[b.len()] as f64 / a.len() as f64 <= 0.08
}

/// Lời gốc giữ nguyên, chỉ viết hoa chữ đầu và thêm dấu chấm cuối.
fn plain_sentence(text: &str) -> String {
    let t = text.trim();
    let mut chars = t.chars();
    let Some(first) = chars.next() else { return String::new() };
    let mut out: String = first.to_uppercase().chain(chars).collect();
    if !out.ends_with(['.', '?', '!', '…']) {
        out.push('.');
    }
    out
}

/// Chia các đoạn thành lô liền nhau, mỗi lô tối đa `limit` ký tự (đoạn dài hơn giới hạn thì đứng riêng một lô).
pub fn batch_ranges(segments: &[Segment], limit: usize) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut size = 0;
    for (i, s) in segments.iter().enumerate() {
        let len = s.text.chars().count();
        if i > start && size + len > limit {
            ranges.push(start..i);
            start = i;
            size = 0;
        }
        size += len;
    }
    if start < segments.len() {
        ranges.push(start..segments.len());
    }
    ranges
}

fn clock(ms: u64, srt: bool) -> String {
    let (h, m, s, milli) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000);
    if srt {
        format!("{h:02}:{m:02}:{s:02},{milli:03}")
    } else if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub fn to_srt(segments: &[Segment]) -> String {
    subtitle_cues(segments, 84)
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}\n{} --> {}\n{}\n", i + 1, clock(s.start_ms, true), clock(s.end_ms, true), s.text))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Chia mỗi khúc (tới 30 giây) thành dòng phụ đề ngắn không quá `max_chars`, ưu tiên ngắt ở cuối câu,
/// thời gian rải theo độ dài chữ (bộ nghe không trả mốc từng từ khi chạy chế độ chính xác).
pub fn subtitle_cues(segments: &[Segment], max_chars: usize) -> Vec<Segment> {
    let mut cues = Vec::new();
    for seg in segments {
        let mut pieces: Vec<String> = Vec::new();
        let mut current = String::new();
        for word in seg.text.split_whitespace() {
            if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > max_chars {
                pieces.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
            if word.ends_with(['.', '?', '!']) && current.chars().count() > max_chars / 3 {
                pieces.push(std::mem::take(&mut current));
            }
        }
        if !current.is_empty() {
            pieces.push(current);
        }
        let total: usize = pieces.iter().map(|p| p.chars().count()).sum::<usize>().max(1);
        let span = seg.end_ms.saturating_sub(seg.start_ms);
        let mut at = seg.start_ms;
        let mut used = 0usize;
        for piece in pieces {
            used += piece.chars().count();
            let end = seg.start_ms + span * used as u64 / total as u64;
            cues.push(Segment { start_ms: at, end_ms: end, text: piece });
            at = end;
        }
    }
    cues
}

/// Đoạn văn liền mạch: gộp các câu, xuống đoạn khi lặng trên 2 giây; mỗi đoạn có mốc thời gian.
pub fn to_paragraphs(segments: &[Segment]) -> Vec<(u64, String)> {
    let mut paragraphs: Vec<(u64, String)> = Vec::new();
    let mut last_end = 0u64;
    for s in segments {
        let new_paragraph = paragraphs.is_empty() || s.start_ms.saturating_sub(last_end) > 2000 || paragraphs.last().is_some_and(|(_, p)| p.chars().count() > 600);
        if new_paragraph {
            paragraphs.push((s.start_ms, s.text.clone()));
        } else if let Some((_, p)) = paragraphs.last_mut() {
            p.push(' ');
            p.push_str(&s.text);
        }
        last_end = s.end_ms;
    }
    paragraphs
}

fn transcript_markdown(title: &str, segments: &[Segment]) -> String {
    let mut md = format!("# Bản chép lời: {title}\n\n");
    for (start, text) in to_paragraphs(segments) {
        md.push_str(&format!("**[{}]** {}\n\n", clock(start, false), text));
    }
    md
}

const MINUTES: &str = "Từ bản chép lời cuộc họp dưới đây, lập BIÊN BẢN CUỘC HỌP theo văn phong Nghị định 30/2020/NĐ-CP, viết bằng Markdown đúng khung:\n\
# BIÊN BẢN\n## <tên cuộc họp>\n**Thời gian:** ...\n\n**Địa điểm:** ...\n\n**Chủ trì:** ...\n\n**Thư ký:** ...\n\n**Thành phần tham dự:** ...\n\n\
## I. NỘI DUNG CUỘC HỌP\n(diễn biến chính, ý kiến theo từng người phát biểu nếu nhận ra)\n## II. KẾT LUẬN\n## III. PHÂN CÔNG THỰC HIỆN\n\
| STT | Nội dung công việc | Người/đơn vị thực hiện | Thời hạn |\n|---|---|---|---|\n\n\
Thông tin không có trong chép lời thì ghi \"...\". Không bịa tên người, số liệu, thời hạn.";

fn minutes(transcript: &str, meeting: &str, lease: &Lease, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<String> {
    let source = if transcript.chars().count() > 45_000 {
        let parts = split_parts(transcript, 20_000);
        let mut notes = String::new();
        for (i, part) in parts.iter().enumerate() {
            ctx.log_line(&format!("Cuộc họp dài, đang ghi ý phần {}/{}…", i + 1, parts.len()));
            let ask = Ask {
                system: Some(SYSTEM),
                prompt: &format!("<chep_loi>\n{part}\n</chep_loi>\n\nGhi lại các ý phát biểu, đề xuất, kết luận, việc được giao (ai, hạn) trong đoạn chép lời trên, gạch đầu dòng ngắn."),
                images: &[],
                max_tokens: 1500,
                json: false,
            };
            notes.push_str(&engine::ask(lease, &ask, ctx.cancelled, &mut |_| {})?);
            notes.push('\n');
        }
        notes
    } else {
        transcript.to_string()
    };
    ctx.log_line("Đang lập biên bản…");
    let extra = if meeting.trim().is_empty() { String::new() } else { format!("\n\nThông tin cuộc họp do người dùng cung cấp: {}", meeting.trim()) };
    let prompt = format!("<chep_loi>\n{source}\n</chep_loi>{extra}\n\n{MINUTES}");
    let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 4096, json: false };
    engine::ask(lease, &ask, ctx.cancelled, token)
}

pub fn transcribe(args: TranscribeArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<TranscribeReply> {
    if args.files.is_empty() {
        return Err(invalid("Chọn tệp ghi âm hoặc video trước."));
    }
    if store::engine_program(Engine::Whisper).is_none() || !store::pack_installed(PackId::Listener) {
        return Err(invalid("Chưa có Gói nghe ghi âm. Vào Cài đặt › Gói AI, bấm Tải (một lần, dùng không cần mạng)."));
    }
    let assistant = store::assistant_pack();
    if args.minutes && assistant.is_none() {
        return Err(invalid("Lập biên bản cần thêm Gói trợ lý. Vào Cài đặt › Gói AI để tải."));
    }
    let work = tempfile::tempdir().map_err(|e| invalid(format!("Không tạo được thư mục tạm: {e}")))?;
    let mut reports = Vec::new();
    let mut preview = String::new();
    let files = args.files.len();
    for (index, file) in args.files.iter().enumerate() {
        let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let result = (|| -> Result<(Vec<PathBuf>, String)> {
            ctx.log_line(&format!("Đang chuẩn bị âm thanh {name}…"));
            let wav = work.path().join(format!("{index}.wav"));
            to_wav(file, &wav)?;
            ctx.log_line(&format!("Đang nghe {name}…"));
            let mut segments = listen(&wav, &work.path().join(format!("{index}")), ctx, index, files)?;
            if segments.is_empty() {
                return Err(invalid("Không nghe thấy lời nói nào trong tệp."));
            }
            // Bộ nghe chỉ nhả chữ thường không dấu câu; trợ lý (nếu có) làm cho dễ đọc.
            let lease = match (args.punctuate || args.minutes, assistant) {
                (true, Some(pack)) => Some(engine::acquire(pack, ctx.cancelled)?),
                _ => None,
            };
            if let (true, Some(lease)) = (args.punctuate, lease.as_ref()) {
                punctuate(&mut segments, lease, ctx)?;
            }
            // Số đọc thành chữ → chữ số ("một nghìn chín trăm bảy tám" → 1978), bằng luật, sau bước dấu câu.
            for segment in segments.iter_mut() {
                segment.text = crate::vi_number::digits_in(&segment.text);
            }
            let mut written = Vec::new();
            let plain: String = to_paragraphs(&segments).into_iter().map(|(start, p)| format!("[{}] {p}", clock(start, false))).collect::<Vec<_>>().join("\n\n");
            token(&plain);
            for output in &args.outputs {
                let (ext, bytes) = match output {
                    SpeechOutput::Txt => ("txt", plain.clone().into_bytes()),
                    SpeechOutput::Srt => ("srt", to_srt(&segments).into_bytes()),
                    SpeechOutput::Docx => ("docx", markdown_to_docx(&transcript_markdown(&name, &segments))?),
                };
                let out = sibling(file, "-chep-loi", ext);
                atomic_write(&out, &bytes)?;
                written.push(out);
            }
            if args.minutes {
                if let Some(lease) = lease.as_ref() {
                    token("\n\n");
                    let text: String = segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
                    let md = minutes(&text, &args.meeting, lease, ctx, token)?;
                    let out = sibling(file, "-bien-ban", "docx");
                    atomic_write(&out, &markdown_to_docx(&md)?)?;
                    written.push(out);
                }
            }
            Ok((written, plain))
        })();
        match result {
            Ok((written, plain)) => {
                preview = plain;
                for out in written {
                    let report = FileReport { input: file.clone(), output: Some(out), ok: true, message: "Đã chép lời".into() };
                    ctx.emit(&report);
                    reports.push(report);
                }
            }
            Err(OfficeError::Invalid(m)) if m == "Đã dừng." => return Err(invalid(m)),
            Err(e) => {
                let report = FileReport { input: file.clone(), output: None, ok: false, message: e.to_string() };
                ctx.emit(&report);
                reports.push(report);
            }
        }
    }
    Ok(TranscribeReply { reports, preview })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav_header(format: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
        let mut v = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        v.extend(16u32.to_le_bytes());
        v.extend(format.to_le_bytes());
        v.extend(channels.to_le_bytes());
        v.extend(rate.to_le_bytes());
        v.extend((rate * u32::from(channels) * u32::from(bits) / 8).to_le_bytes());
        v.extend((channels * bits / 8).to_le_bytes());
        v.extend(bits.to_le_bytes());
        v.extend(b"data\0\0\0\0");
        v
    }

    #[test]
    fn only_16k_mono_pcm16_wav_skips_the_converter() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [
            (wav_header(1, 1, 16_000, 16), true),
            (wav_header(3, 1, 16_000, 32), false), // số thực (FLEURS)
            (wav_header(1, 2, 16_000, 16), false),
            (wav_header(1, 1, 44_100, 16), false),
            (b"ID3 not a wav at all, an mp3 file header...".to_vec(), false),
        ];
        for (i, (bytes, want)) in cases.iter().enumerate() {
            let path = dir.path().join(format!("{i}.wav"));
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(is_listener_wav(&path), *want, "trường hợp {i}");
        }
    }

    fn seg(a: u64, b: u64, t: &str) -> Segment {
        Segment { start_ms: a, end_ms: b, text: t.into() }
    }

    #[test]
    fn listener_prefers_discrete_card() {
        let log = "ggml_vulkan: Found 2 Vulkan devices:\nggml_vulkan: 0 = Intel(R) UHD (Intel Mesa) | uma: 1 | fp16: 1\nggml_vulkan: 1 = NVIDIA GeForce RTX 3050 (NVIDIA) | uma: 0 | fp16: 1\n";
        assert_eq!(pick_listener_device(log), Some(ListenerDevice::Gpu(1)));
        assert_eq!(pick_listener_device("ggml_vulkan: 0 = Intel(R) UHD | uma: 1 |"), Some(ListenerDevice::Cpu));
        assert_eq!(pick_listener_device("ggml_vulkan: 0 = NVIDIA GTX 1650 | uma: 0 |"), None);
        assert_eq!(pick_listener_device("whisper_init: Metal"), None);
    }

    #[test]
    fn silent_wav_has_valid_header() {
        let wav = silent_wav(100);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav.len(), 44 + 200);
    }

    #[test]
    fn punctuation_must_keep_every_word() {
        assert!(same_words("ba ngày mưa một lần ngộ độc", "Ba ngày mưa, một lần ngộ độc."));
        // AI tóm gọn / đổi từ: bỏ.
        assert!(!same_words("ngày thứ ba mưa mỗi đứa ôm một cái điện thoại nhưng hôm cuối thì đẹp", "Ngày thứ ba, điều này rất đẹp."));
        assert!(!same_words("ba ngày mưa", "3 ngày mưa và nắng"));
        assert_eq!(plain_sentence("ba ngày mưa"), "Ba ngày mưa.");
        assert_eq!(plain_sentence("xong chưa?"), "Xong chưa?");
    }

    #[test]
    fn batches_follow_text_length() {
        let segs: Vec<Segment> = [500, 500, 500, 2000, 10].iter().map(|n| seg(0, 0, &"a".repeat(*n))).collect();
        assert_eq!(batch_ranges(&segs, 1200), vec![0..2, 2..3, 3..4, 4..5]);
        assert!(batch_ranges(&[], 1200).is_empty());
    }

    #[test]
    fn reads_listener_json() {
        let json = r#"{"transcription":[{"offsets":{"from":0,"to":2500},"text":" ba ngày mưa"},{"offsets":{"from":2500,"to":3000},"text":"  "}]}"#;
        assert_eq!(parse_segments(json).unwrap(), vec![seg(0, 2500, "ba ngày mưa")]);
    }

    #[test]
    fn long_chunk_becomes_short_timed_cues() {
        let cues = subtitle_cues(&[seg(0, 30_000, "Ba ngày mưa. Một lần ngộ độc, hai lần cãi nhau vì bản đồ. Một tháng sau bạn kể chuyến đi vui nhất năm.")], 40);
        assert!(cues.len() >= 3, "{cues:?}");
        assert!(cues.iter().all(|c| c.text.chars().count() <= 40));
        assert_eq!(cues.first().unwrap().start_ms, 0);
        assert_eq!(cues.last().unwrap().end_ms, 30_000);
        assert!(cues.windows(2).all(|w| w[0].end_ms == w[1].start_ms));
    }

    #[test]
    fn srt_has_numbered_cues_with_millis() {
        let srt = to_srt(&[seg(0, 1500, "Xin chào."), seg(61_000, 3_723_456, "Hết.")]);
        assert!(srt.starts_with("1\n00:00:00,000 --> 00:00:01,500\nXin chào.\n"));
        assert!(srt.contains("2\n00:01:01,000 --> 01:02:03,456\nHết."));
    }

    #[test]
    fn pauses_start_new_paragraphs() {
        let p = to_paragraphs(&[seg(0, 1000, "Một."), seg(1200, 2000, "Hai."), seg(5000, 6000, "Ba.")]);
        assert_eq!(p, vec![(0, "Một. Hai.".to_string()), (5000, "Ba.".to_string())]);
    }
}
