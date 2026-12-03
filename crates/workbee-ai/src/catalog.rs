//! Danh mục gói AI: mọi tệp tải về đều ghim phiên bản (URL cố định) và kiểm SHA-256.
//! Trong app chỉ hiện tên gói theo việc; tên model nằm ở đây và trong docs/AI.md.

use serde::{Deserialize, Serialize};

/// Gói người dùng tải bằng một nút.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackId {
    /// Văn bản + nhìn ảnh, bản đầy đủ (máy từ 12 GB RAM).
    Assistant,
    /// Văn bản + nhìn ảnh, bản nhẹ cho máy 8 GB RAM.
    AssistantLite,
    /// Nghe ghi âm tiếng Việt → chữ.
    Listener,
    /// Ảnh thẻ: tách người khỏi nền + dò khuôn mặt (model nhỏ, chạy ngay trong app).
    Photo,
}

impl PackId {
    pub const ALL: [PackId; 4] = [PackId::Assistant, PackId::AssistantLite, PackId::Listener, PackId::Photo];
}

/// Cách xử lý tệp sau khi tải.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unpack {
    /// Giữ nguyên (model).
    None,
    TarGz,
    Zip,
}

/// Một tệp tải về.
#[derive(Debug, Clone, Copy)]
pub struct Asset {
    /// Tên lưu trong thư mục AI: model là tên tệp, bộ máy là tên thư mục giải nén.
    pub name: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
    pub unpack: Unpack,
}

/// Bộ máy chạy model chữ/ảnh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Llama,
    Whisper,
}

impl Engine {
    pub fn dir_name(self) -> &'static str {
        match self {
            Engine::Llama => "llama",
            Engine::Whisper => "whisper",
        }
    }

    /// Tên tệp chạy chính trong thư mục bộ máy.
    pub fn program(self) -> &'static str {
        match (self, cfg!(windows)) {
            (Engine::Llama, false) => "llama-server",
            (Engine::Llama, true) => "llama-server.exe",
            (Engine::Whisper, false) => "whisper-cli",
            (Engine::Whisper, true) => "whisper-cli.exe",
        }
    }

    /// Bản dựng sẵn cho máy này; `None` khi nền tảng chưa có bản (vd. bộ nghe trên macOS).
    pub fn asset(self) -> Option<Asset> {
        match self {
            Engine::Llama => llama_asset(),
            Engine::Whisper => whisper_asset(),
        }
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn llama_asset() -> Option<Asset> {
    Some(Asset {
        name: "llama",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12893/llama-b12893-bin-ubuntu-vulkan-x64.tar.gz",
        sha256: "710bc36ffa46c861f5589535a2a986e70c4f36d4a884b0bd0112f90c2a6fda2c",
        size: 38_169_826,
        unpack: Unpack::TarGz,
    })
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn llama_asset() -> Option<Asset> {
    Some(Asset {
        name: "llama",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12893/llama-b12893-bin-win-vulkan-x64.zip",
        sha256: "a4be553a2ab31998e68f79f6b8421b17d8823ffbea785beeef45ab73b868dc7e",
        size: 40_125_727,
        unpack: Unpack::Zip,
    })
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn llama_asset() -> Option<Asset> {
    Some(Asset {
        name: "llama",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12893/llama-b12893-bin-macos-arm64.tar.gz",
        sha256: "9b593d8aa6aaa361ba68f279cbfa6c95ccff26e826152f26ff320af754693507",
        size: 16_978_962,
        unpack: Unpack::TarGz,
    })
}

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(windows, target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
)))]
fn llama_asset() -> Option<Asset> {
    None
}

// Bộ nghe tự dựng có card đồ hoạ (.github/workflows/whisper.yml, release whisper-1.9.6-workbee.1):
// bản CPU chính thức chép 4 phút ghi âm mất ~6 phút, bản Vulkan trên card rời 22 giây.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn whisper_asset() -> Option<Asset> {
    Some(Asset {
        name: "whisper",
        url: "https://github.com/chinhanxt/workbee/releases/download/whisper-1.9.6-workbee.1/whisper-linux-x64-vulkan.tar.gz",
        sha256: "d62ec75fa7112f631a38a61a30e5d0737f2f93f6e2ad2883c3466037736a2e43",
        size: 20_554_501,
        unpack: Unpack::TarGz,
    })
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn whisper_asset() -> Option<Asset> {
    Some(Asset {
        name: "whisper",
        url: "https://github.com/chinhanxt/workbee/releases/download/whisper-1.9.6-workbee.1/whisper-windows-x64-vulkan.zip",
        sha256: "35c267728cd12da21614d9a58c7b532d71e762b2e4fe7ad42e492c42eaec3632",
        size: 16_996_776,
        unpack: Unpack::Zip,
    })
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn whisper_asset() -> Option<Asset> {
    Some(Asset {
        name: "whisper",
        url: "https://github.com/chinhanxt/workbee/releases/download/whisper-1.9.6-workbee.1/whisper-macos-arm64-metal.tar.gz",
        sha256: "57e795c04819fda433c3ba81ec4a9f8845f860e3e3f4547ecb6bf546d17a9c5f",
        size: 2_129_530,
        unpack: Unpack::TarGz,
    })
}

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(windows, target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
)))]
fn whisper_asset() -> Option<Asset> {
    None
}

const QWEN4B: Asset = Asset {
    name: "tro-ly.gguf",
    url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
    sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
    size: 2_740_937_888,
    unpack: Unpack::None,
};
const QWEN4B_EYES: Asset = Asset {
    name: "tro-ly-mat.gguf",
    url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/mmproj-F16.gguf",
    sha256: "cd88edcf8d031894960bb0c9c5b9b7e1fea6ebee02b9f7ce925a00d12891f864",
    size: 672_423_616,
    unpack: Unpack::None,
};
const QWEN2B: Asset = Asset {
    name: "tro-ly-nhe.gguf",
    url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/Qwen3.5-2B-Q4_K_M.gguf",
    sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
    size: 1_280_835_840,
    unpack: Unpack::None,
};
const QWEN2B_EYES: Asset = Asset {
    name: "tro-ly-nhe-mat.gguf",
    url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/mmproj-F16.gguf",
    sha256: "7035e9cb8d7c6a9681d07eef9a364783e86ea4cd73faab2eabb4f43a101830c7",
    size: 668_227_264,
    unpack: Unpack::None,
};
const PHOWHISPER: Asset = Asset {
    name: "nghe.bin",
    url: "https://huggingface.co/dongxiat/ggml-PhoWhisper-medium/resolve/053b49372bcb9c587ec360f49b09687685ebb7db/ggml-PhoWhisper-medium.bin",
    sha256: "24433822f81ab63826f35b4f6b6202c3724b0b43473700125c54029339ffee63",
    size: 1_533_763_076,
    unpack: Unpack::None,
};

// Ảnh thẻ: chạy bằng tract (Rust thuần) ngay trong app, không cần bộ máy ngoài.
// MODNet bản fp32 (bản uint8 nhỏ hơn nhưng tách hỏng mảng lớn khi đo trên ảnh chân dung thật).
const MODNET: Asset = Asset {
    name: "tach-nen.onnx",
    url: "https://huggingface.co/Xenova/modnet/resolve/fa2fa546052fba4c08921230a26cc69a333fca12/onnx/model.onnx",
    sha256: "07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9",
    size: 25_888_640,
    unpack: Unpack::None,
};
const YUNET: Asset = Asset {
    name: "tim-mat.onnx",
    url: "https://huggingface.co/opencv/face_detection_yunet/resolve/3cc26e7f1014a5ee5d74a42acee58bafc9d0a310/face_detection_yunet_2023mar.onnx",
    sha256: "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
    size: 232_589,
    unpack: Unpack::None,
};

/// Một gói: bộ máy + các tệp model.
#[derive(Debug, Clone)]
pub struct Pack {
    pub id: PackId,
    pub name: &'static str,
    pub purpose: &'static str,
    /// Bộ máy ngoài phải tải; `None` = model chạy ngay trong app.
    pub engine: Option<Engine>,
    pub models: Vec<Asset>,
    /// RAM tối thiểu nên có (GB) để chạy mượt.
    pub min_ram_gb: u32,
}

impl Pack {
    pub fn get(id: PackId) -> Pack {
        match id {
            PackId::Assistant => Pack {
                id,
                name: "Gói trợ lý",
                purpose: "Đọc ảnh chụp, bản scan, hoá đơn; tóm tắt, hỏi đáp, soạn, sửa và dịch văn bản. Chính xác nhất.",
                engine: Some(Engine::Llama),
                models: vec![QWEN4B, QWEN4B_EYES],
                min_ram_gb: 12,
            },
            PackId::AssistantLite => Pack {
                id,
                name: "Gói trợ lý nhẹ",
                purpose: "Cùng các việc như Gói trợ lý, nhẹ hơn một nửa cho máy 8 GB RAM; chữ khó đọc có thể sai nhiều hơn.",
                engine: Some(Engine::Llama),
                models: vec![QWEN2B, QWEN2B_EYES],
                min_ram_gb: 6,
            },
            PackId::Listener => Pack {
                id,
                name: "Gói nghe ghi âm",
                purpose: "Chép lời ghi âm, video cuộc họp tiếng Việt thành chữ, làm biên bản và phụ đề.",
                engine: Some(Engine::Whisper),
                models: vec![PHOWHISPER],
                min_ram_gb: 6,
            },
            PackId::Photo => Pack {
                id,
                name: "Gói ảnh thẻ",
                purpose: "Xoá nền ảnh chân dung, đổi nền trắng hoặc xanh, cắt đúng cỡ 3×4, 4×6 và xếp tờ in 10×15.",
                engine: None,
                models: vec![MODNET, YUNET],
                min_ram_gb: 4,
            },
        }
    }

    /// Tổng dung lượng tải (kể cả bộ máy).
    pub fn download_size(&self) -> u64 {
        self.models.iter().map(|m| m.size).sum::<u64>() + self.engine.and_then(Engine::asset).map_or(0, |a| a.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_asset_is_pinned_and_hashed() {
        for id in PackId::ALL {
            let pack = Pack::get(id);
            for asset in pack.models.iter().copied().chain(pack.engine.and_then(Engine::asset)) {
                assert_eq!(asset.sha256.len(), 64, "{} thiếu SHA-256", asset.name);
                assert!(asset.url.starts_with("https://"), "{}", asset.url);
                // WHY: URL theo nhánh `main` đổi nội dung theo thời gian thì SHA-256 ghim sẽ sai.
                assert!(!asset.url.contains("/resolve/main/"), "{} phải ghim commit", asset.url);
                assert!(asset.size > 0);
            }
        }
    }

    #[test]
    fn model_names_never_show_up_in_pack_names() {
        for id in PackId::ALL {
            let pack = Pack::get(id);
            for word in ["Qwen", "Whisper", "llama", "GGUF", "MODNet", "YuNet", "ONNX"] {
                assert!(!pack.name.contains(word) && !pack.purpose.contains(word), "{word} lộ trong {}", pack.name);
            }
        }
    }
}
