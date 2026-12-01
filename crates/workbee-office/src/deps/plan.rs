//! Lập kế hoạch cài thành phần theo hệ điều hành và công cụ cài có trên máy. Toàn hàm thuần để test.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Thành phần bổ sung Workbee có thể tự cài.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepId {
    Libreoffice,
    Tesseract,
    TesseractVie,
    Ghostscript,
    Poppler,
    Ffmpeg,
}

impl DepId {
    pub const ALL: [DepId; 6] = [
        DepId::Libreoffice,
        DepId::Tesseract,
        DepId::TesseractVie,
        DepId::Ghostscript,
        DepId::Poppler,
        DepId::Ffmpeg,
    ];

    pub fn name(self) -> &'static str {
        match self {
            DepId::Libreoffice => "Bộ chuyển sang PDF",
            DepId::Tesseract => "Bộ đọc chữ trong ảnh",
            DepId::TesseractVie => "Gói tiếng Việt cho bộ đọc chữ",
            DepId::Ghostscript => "Bộ nén PDF mạnh",
            DepId::Poppler => "Bộ đọc PDF scan",
            DepId::Ffmpeg => "Bộ xử lý âm thanh, video",
        }
    }

    pub fn purpose(self) -> &'static str {
        match self {
            DepId::Libreoffice => "Chuyển Word, Excel, PowerPoint sang PDF khi máy không có Microsoft Office.",
            DepId::Tesseract => "Đọc chữ trong ảnh chụp và bản scan.",
            DepId::TesseractVie => "Giúp bộ đọc chữ đọc đúng tiếng Việt có dấu.",
            DepId::Ghostscript => "Nén PDF mạnh hơn và giúp đọc chữ trong PDF scan.",
            DepId::Poppler => "Dựng ảnh từng trang PDF scan để đọc chữ.",
            DepId::Ffmpeg => "Đổi định dạng, nén, cắt âm thanh và video.",
        }
    }

    pub fn size_hint(self) -> &'static str {
        match self {
            DepId::Libreoffice => "khoảng 350 MB",
            DepId::Tesseract => "khoảng 40 MB",
            DepId::TesseractVie => "khoảng 5 MB",
            DepId::Ghostscript => "khoảng 50 MB",
            DepId::Poppler => "khoảng 20 MB",
            DepId::Ffmpeg => "khoảng 80 MB",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Os {
    Linux,
    Windows,
    Macos,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "windows") {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Linux
        }
    }
}

/// Trình quản lý gói Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageManager {
    Apt,
    Dnf,
    Zypper,
    Pacman,
}

/// Công cụ cài có sẵn trên máy (dò một lần trước khi lập kế hoạch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallEnv {
    pub os: Os,
    pub package_manager: Option<PackageManager>,
    pub pkexec: bool,
    pub flatpak: bool,
    pub winget: bool,
    pub brew: Option<PathBuf>,
    /// `aarch64` hoặc `x86_64` (tên thư mục tải LibreOffice cho macOS).
    pub arch: &'static str,
}

/// Một bước cài.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Chạy một lệnh; `admin`: lệnh tự xin quyền (pkexec/UAC).
    Run {
        ids: Vec<DepId>,
        label: String,
        program: String,
        args: Vec<String>,
        admin: bool,
    },
    /// Tải dữ liệu tiếng Việt (+ eng, osd) cho Tesseract vào thư mục dữ liệu Workbee.
    Tessdata,
    /// macOS không có Homebrew: tải .dmg LibreOffice chính thức, chép app vào ~/Applications.
    MacLibreofficeDmg { arch: &'static str },
    /// Windows: bộ cài Ghostscript chính thức (GitHub ArtifexSoftware), chạy im lặng.
    WindowsGhostscript,
}

impl Step {
    pub fn ids(&self) -> Vec<DepId> {
        match self {
            Step::Run { ids, .. } => ids.clone(),
            Step::Tessdata => vec![DepId::TesseractVie],
            Step::MacLibreofficeDmg { .. } => vec![DepId::Libreoffice],
            Step::WindowsGhostscript => vec![DepId::Ghostscript],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Thành phần không tự cài được trên máy này, kèm lý do.
    pub unsupported: Vec<(DepId, String)>,
}

/// Tên gói theo trình quản lý gói Linux.
pub fn linux_packages(pm: PackageManager, id: DepId) -> &'static [&'static str] {
    use DepId::*;
    use PackageManager::*;
    match (pm, id) {
        (Apt, Libreoffice) | (Dnf, Libreoffice) | (Zypper, Libreoffice) => {
            &["libreoffice-writer", "libreoffice-calc", "libreoffice-impress"]
        }
        (Pacman, Libreoffice) => &["libreoffice-fresh"],
        (Apt, Tesseract) | (Zypper, Tesseract) => &["tesseract-ocr"],
        (Dnf, Tesseract) | (Pacman, Tesseract) => &["tesseract"],
        (_, Ghostscript) => &["ghostscript"],
        (Apt, Poppler) | (Dnf, Poppler) => &["poppler-utils"],
        (Zypper, Poppler) => &["poppler-tools"],
        (Pacman, Poppler) => &["poppler"],
        // WHY ffmpeg-free: Fedora gốc chỉ có bản này; bản đủ codec nằm ở RPM Fusion.
        (Dnf, Ffmpeg) => &["ffmpeg-free"],
        (_, Ffmpeg) => &["ffmpeg"],
        // Dữ liệu tiếng Việt luôn tải thẳng vào thư mục Workbee, không cần quyền quản trị.
        (_, TesseractVie) => &[],
    }
}

/// Lệnh cài một lô gói Linux, chạy dưới quyền root (qua pkexec).
pub fn linux_install_script(pm: PackageManager, packages: &[&str]) -> String {
    let list = packages.join(" ");
    match pm {
        PackageManager::Apt => format!(
            "apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends {list}"
        ),
        PackageManager::Dnf => format!("dnf install -y {list}"),
        PackageManager::Zypper => format!("zypper --non-interactive install {list}"),
        PackageManager::Pacman => format!("pacman -S --noconfirm --needed {list}"),
    }
}

/// ID gói winget (đã kiểm trên microsoft/winget-pkgs). Ghostscript không có trên winget.
pub fn winget_id(id: DepId) -> Option<&'static str> {
    match id {
        DepId::Libreoffice => Some("TheDocumentFoundation.LibreOffice"),
        DepId::Tesseract => Some("UB-Mannheim.TesseractOCR"),
        DepId::Poppler => Some("oschwartz10612.Poppler"),
        DepId::Ffmpeg => Some("Gyan.FFmpeg"),
        DepId::Ghostscript | DepId::TesseractVie => None,
    }
}

pub fn winget_args(package: &str) -> Vec<String> {
    [
        "install",
        "-e",
        "--id",
        package,
        "--silent",
        "--accept-package-agreements",
        "--accept-source-agreements",
        "--disable-interactivity",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Công thức Homebrew; LibreOffice là cask.
pub fn brew_formula(id: DepId) -> Option<&'static str> {
    match id {
        DepId::Tesseract => Some("tesseract"),
        DepId::Ghostscript => Some("ghostscript"),
        DepId::Poppler => Some("poppler"),
        DepId::Ffmpeg => Some("ffmpeg"),
        DepId::Libreoffice | DepId::TesseractVie => None,
    }
}

/// Kế hoạch cài các thành phần `ids` (giữ thứ tự, bỏ trùng).
pub fn plan(env: &InstallEnv, ids: &[DepId]) -> Plan {
    let mut wanted: Vec<DepId> = Vec::new();
    for id in ids {
        if !wanted.contains(id) {
            wanted.push(*id);
        }
    }
    let mut out = Plan::default();
    if wanted.contains(&DepId::TesseractVie) {
        out.steps.push(Step::Tessdata);
    }
    let rest: Vec<DepId> = wanted
        .iter()
        .copied()
        .filter(|id| *id != DepId::TesseractVie)
        .collect();
    match env.os {
        Os::Linux => plan_linux(env, &rest, &mut out),
        Os::Windows => plan_windows(env, &rest, &mut out),
        Os::Macos => plan_macos(env, &rest, &mut out),
    }
    out
}

fn plan_linux(env: &InstallEnv, ids: &[DepId], out: &mut Plan) {
    if ids.is_empty() {
        return;
    }
    match (env.package_manager, env.pkexec) {
        (Some(pm), true) => {
            let packages: Vec<&str> = ids
                .iter()
                .flat_map(|id| linux_packages(pm, *id).iter().copied())
                .collect();
            out.steps.push(Step::Run {
                ids: ids.to_vec(),
                label: format!("Cài {}", names(ids)),
                program: "pkexec".into(),
                args: vec!["sh".into(), "-c".into(), linux_install_script(pm, &packages)],
                admin: true,
            });
        }
        _ => {
            for id in ids {
                if *id == DepId::Libreoffice && env.flatpak {
                    // WHY Flatpak --user: không cần quyền quản trị; engine đã biết gọi LibreOffice qua Flatpak.
                    out.steps.push(Step::Run {
                        ids: vec![DepId::Libreoffice],
                        label: format!("Cài {}", names(&[DepId::Libreoffice])),
                        program: "sh".into(),
                        args: vec![
                            "-c".into(),
                            "flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo && flatpak install --user -y --noninteractive flathub org.libreoffice.LibreOffice".into(),
                        ],
                        admin: false,
                    });
                } else {
                    let reason = if env.package_manager.is_none() {
                        "Workbee chưa nhận ra kho phần mềm của máy này. Hãy mở kho phần mềm của máy và cài từ đó."
                    } else {
                        "Máy không có hộp thoại xin quyền cài đặt. Hãy mở kho phần mềm của máy và cài từ đó."
                    };
                    out.unsupported.push((*id, reason.into()));
                }
            }
        }
    }
}

fn plan_windows(env: &InstallEnv, ids: &[DepId], out: &mut Plan) {
    for id in ids {
        if *id == DepId::Ghostscript {
            out.steps.push(Step::WindowsGhostscript);
            continue;
        }
        match (winget_id(*id), env.winget) {
            (Some(package), true) => out.steps.push(Step::Run {
                ids: vec![*id],
                label: format!("Cài {}", names(&[*id])),
                program: "winget".into(),
                args: winget_args(package),
                admin: matches!(id, DepId::Libreoffice | DepId::Tesseract),
            }),
            _ => out.unsupported.push((
                *id,
                "Máy chưa có trình cài ứng dụng của Windows. Bấm nút bên cạnh để cài từ Microsoft Store rồi bấm lại.".into(),
            )),
        }
    }
}

fn plan_macos(env: &InstallEnv, ids: &[DepId], out: &mut Plan) {
    let formulae: Vec<DepId> = ids
        .iter()
        .copied()
        .filter(|id| brew_formula(*id).is_some())
        .collect();
    match &env.brew {
        Some(brew) => {
            if !formulae.is_empty() {
                let mut args = vec!["install".to_string()];
                args.extend(formulae.iter().filter_map(|id| brew_formula(*id)).map(str::to_string));
                out.steps.push(Step::Run {
                    ids: formulae.clone(),
                    label: format!("Cài {}", names(&formulae)),
                    program: brew.display().to_string(),
                    args,
                    admin: false,
                });
            }
            if ids.contains(&DepId::Libreoffice) {
                out.steps.push(Step::Run {
                    ids: vec![DepId::Libreoffice],
                    label: format!("Cài {}", names(&[DepId::Libreoffice])),
                    program: brew.display().to_string(),
                    args: vec!["install".into(), "--cask".into(), "libreoffice".into()],
                    admin: false,
                });
            }
        }
        None => {
            if ids.contains(&DepId::Libreoffice) {
                out.steps.push(Step::MacLibreofficeDmg { arch: env.arch });
            }
            for id in formulae {
                out.unsupported.push((
                    id,
                    "Cần trình cài ứng dụng cho Mac để cài. Bấm nút bên cạnh để tải và cài một lần rồi bấm lại.".into(),
                ));
            }
        }
    }
}

fn names(ids: &[DepId]) -> String {
    ids.iter().map(|id| lower_first(id.name())).collect::<Vec<_>>().join(", ")
}

/// Tên thành phần viết thường chữ đầu để đặt giữa câu ("Cài bộ chuyển sang PDF").
pub fn lower_first(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Bản LibreOffice ổn định mới nhất từ trang liệt kê `download.documentfoundation.org/libreoffice/stable/`.
pub fn latest_libreoffice_version(listing: &str) -> Option<String> {
    let mut best: Option<(Vec<u32>, String)> = None;
    for part in listing.split("href=\"").skip(1) {
        let Some(end) = part.find('"') else { continue };
        let name = part[..end].trim_end_matches('/');
        let numbers: Option<Vec<u32>> = name.split('.').map(|n| n.parse().ok()).collect();
        let Some(numbers) = numbers else { continue };
        if numbers.len() < 2 {
            continue;
        }
        if best.as_ref().is_none_or(|(b, _)| numbers > *b) {
            best = Some((numbers, name.to_string()));
        }
    }
    best.map(|(_, name)| name)
}

/// URL .dmg LibreOffice cho macOS theo phiên bản và kiến trúc.
pub fn libreoffice_dmg_url(version: &str, arch: &str) -> String {
    format!(
        "https://download.documentfoundation.org/libreoffice/stable/{version}/mac/{arch}/LibreOffice_{version}_MacOS_{arch}.dmg"
    )
}

/// URL tải bộ cài Ghostscript 64-bit từ JSON bản phát hành mới nhất của GitHub.
pub fn ghostscript_asset_url(release_json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(release_json).ok()?;
    value["assets"].as_array()?.iter().find_map(|asset| {
        let name = asset["name"].as_str()?;
        name.ends_with("w64.exe")
            .then(|| asset["browser_download_url"].as_str().map(str::to_string))
            .flatten()
    })
}

/// URL dữ liệu Tesseract bản nhanh (tessdata_fast) theo mã ngôn ngữ.
pub fn tessdata_url(lang: &str) -> String {
    format!("https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/main/{lang}.traineddata")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(os: Os) -> InstallEnv {
        InstallEnv {
            os,
            package_manager: Some(PackageManager::Apt),
            pkexec: true,
            flatpak: false,
            winget: true,
            brew: Some(PathBuf::from("/opt/homebrew/bin/brew")),
            arch: "aarch64",
        }
    }

    #[test]
    fn linux_installs_everything_in_one_pkexec_call() {
        let plan = plan(
            &env(Os::Linux),
            &[DepId::Tesseract, DepId::TesseractVie, DepId::Poppler, DepId::Libreoffice],
        );
        assert!(plan.unsupported.is_empty());
        assert_eq!(plan.steps[0], Step::Tessdata);
        let Step::Run { program, args, admin, ids, .. } = &plan.steps[1] else {
            panic!("thiếu bước cài gói");
        };
        assert_eq!(program, "pkexec");
        assert!(*admin);
        assert_eq!(ids, &[DepId::Tesseract, DepId::Poppler, DepId::Libreoffice]);
        assert_eq!(
            args[2],
            "apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends tesseract-ocr poppler-utils libreoffice-writer libreoffice-calc libreoffice-impress"
        );
        assert_eq!(plan.steps.len(), 2);
    }

    #[test]
    fn package_names_follow_the_distribution() {
        assert_eq!(linux_install_script(PackageManager::Pacman, linux_packages(PackageManager::Pacman, DepId::Poppler)), "pacman -S --noconfirm --needed poppler");
        assert_eq!(linux_packages(PackageManager::Dnf, DepId::Ffmpeg), ["ffmpeg-free"]);
        assert_eq!(linux_packages(PackageManager::Zypper, DepId::Poppler), ["poppler-tools"]);
    }

    #[test]
    fn linux_without_pkexec_falls_back_to_flatpak_for_libreoffice_only() {
        let mut e = env(Os::Linux);
        e.pkexec = false;
        e.flatpak = true;
        let plan = plan(&e, &[DepId::Libreoffice, DepId::Ghostscript]);
        assert!(matches!(&plan.steps[0], Step::Run { args, admin: false, .. } if args[1].contains("flatpak install --user")));
        assert_eq!(plan.unsupported.len(), 1);
        assert_eq!(plan.unsupported[0].0, DepId::Ghostscript);
    }

    #[test]
    fn windows_uses_winget_and_the_official_ghostscript_installer() {
        let plan = plan(&env(Os::Windows), &[DepId::Libreoffice, DepId::Ghostscript, DepId::Poppler]);
        assert!(matches!(&plan.steps[0], Step::Run { program, args, .. } if program == "winget" && args.contains(&"TheDocumentFoundation.LibreOffice".to_string())));
        assert_eq!(plan.steps[1], Step::WindowsGhostscript);
        assert!(matches!(&plan.steps[2], Step::Run { args, admin: false, .. } if args.contains(&"oschwartz10612.Poppler".to_string())));
        let mut no_winget = env(Os::Windows);
        no_winget.winget = false;
        assert_eq!(plan_ids_unsupported(&no_winget, &[DepId::Tesseract]), vec![DepId::Tesseract]);
    }

    fn plan_ids_unsupported(env: &InstallEnv, ids: &[DepId]) -> Vec<DepId> {
        plan(env, ids).unsupported.into_iter().map(|(id, _)| id).collect()
    }

    #[test]
    fn macos_with_brew_uses_one_formula_call_and_a_cask() {
        let plan = plan(&env(Os::Macos), &[DepId::Tesseract, DepId::Poppler, DepId::Libreoffice]);
        assert!(matches!(&plan.steps[0], Step::Run { args, .. } if args == &["install", "tesseract", "poppler"]));
        assert!(matches!(&plan.steps[1], Step::Run { args, .. } if args == &["install", "--cask", "libreoffice"]));
    }

    #[test]
    fn macos_without_brew_downloads_libreoffice_and_reports_the_rest() {
        let mut e = env(Os::Macos);
        e.brew = None;
        let plan = plan(&e, &[DepId::Libreoffice, DepId::Ghostscript]);
        assert_eq!(plan.steps, vec![Step::MacLibreofficeDmg { arch: "aarch64" }]);
        assert_eq!(plan.unsupported[0].0, DepId::Ghostscript);
    }

    #[test]
    fn parses_the_newest_libreoffice_version() {
        let listing = r#"<a href="../">..</a> <a href="25.8.7/">25.8.7/</a> <a href="26.2.7/">26.2.7/</a> <a href="26.8.3/">26.8.3/</a> <a href="26.8.10/">x</a>"#;
        assert_eq!(latest_libreoffice_version(listing).as_deref(), Some("26.8.10"));
        assert_eq!(
            libreoffice_dmg_url("26.8.3", "aarch64"),
            "https://download.documentfoundation.org/libreoffice/stable/26.8.3/mac/aarch64/LibreOffice_26.8.3_MacOS_aarch64.dmg"
        );
    }

    #[test]
    fn finds_the_64_bit_ghostscript_installer() {
        let json = r#"{"tag_name":"gs10080","assets":[{"name":"gs10080w32.exe","browser_download_url":"https://x/w32"},{"name":"gs10080w64.exe","browser_download_url":"https://x/w64"}]}"#;
        assert_eq!(ghostscript_asset_url(json).as_deref(), Some("https://x/w64"));
        assert_eq!(ghostscript_asset_url("{}"), None);
    }
}
