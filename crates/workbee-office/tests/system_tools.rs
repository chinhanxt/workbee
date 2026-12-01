//! Kiểm thử các việc hệ thống trên máy giả (thư mục tạm + registry trong bộ nhớ).

use std::io::{Cursor, Write};
use std::path::Path;

use workbee_office::package::Package;
use workbee_office::system::registry::{MemoryRegistry, RegValue, Registry};
use workbee_office::system::{
    capabilities_for, run_with, Host, OfficeApp, Os, SystemAction, EXCEL_ADDIN_NAME,
    WORD_ADDIN_NAME,
};
use workbee_office::task::{Outcome, WordFormatOptions};
use workbee_office::{OfficeError, Result};

fn no_template(_: &mut Package, _: &WordFormatOptions) -> Result<Outcome> {
    Err(OfficeError::Invalid("không dùng".into()))
}

fn run(host: &Host, action: SystemAction) -> workbee_office::system::SystemReport {
    run_with(host, &action, &no_template).expect("việc hệ thống chạy được")
}

#[test]
fn installs_fonts_per_user_on_each_platform() {
    let tmp = tempfile::tempdir().unwrap();
    let reg = MemoryRegistry::new();
    let linux = Host::sandbox(Os::Linux, tmp.path(), &reg);
    let first = run(&linux, SystemAction::InstallFonts);
    assert_eq!(first.items.len(), 8);
    assert!(first.items.iter().all(|i| i.status == "Đã cài"));
    let dir = tmp.path().join("home/.local/share/fonts/workbee-tieu-hoc");
    assert!(dir.join("HP001_4_hang_normal.ttf").is_file());
    let again = run(&linux, SystemAction::InstallFonts);
    assert!(again.items.iter().all(|i| i.status == "Đã có sẵn"));

    let win_root = tempfile::tempdir().unwrap();
    let win = Host::sandbox(Os::Windows, win_root.path(), &reg);
    run(&win, SystemAction::InstallFonts);
    let font = win_root
        .path()
        .join("home")
        .join("AppData")
        .join("Local")
        .join("Microsoft")
        .join("Windows")
        .join("Fonts")
        .join("HLHOCTRO.TTF");
    assert!(font.is_file());
    assert_eq!(
        reg.get(
            r"Software\Microsoft\Windows NT\CurrentVersion\Fonts",
            "HLHOCTRO (TrueType)"
        ),
        Some(RegValue::Text(font.to_string_lossy().into_owned()))
    );
}

#[test]
fn installs_dictionary_once_in_registry_and_for_libreoffice() {
    let tmp = tempfile::tempdir().unwrap();
    let reg = MemoryRegistry::new();
    let key = r"Software\Microsoft\Shared Tools\Proofing Tools\1.0\Custom Dictionaries";
    reg.set_string(key, "1", r"C:\x\CUSTOM.DIC").unwrap();
    let win = Host::sandbox(Os::Windows, tmp.path(), &reg);
    run(&win, SystemAction::InstallDictionary);
    run(&win, SystemAction::InstallDictionary);
    let values = reg.values(key);
    assert_eq!(values.len(), 2, "đăng ký đúng một lần: {values:?}");
    assert_eq!(values[1].0, "2");
    let dic = std::fs::read(
        tmp.path()
            .join("home/AppData/Roaming/Microsoft/UProof/Vietnam.dic"),
    )
    .unwrap();
    assert_eq!(&dic[..2], &[0xFF, 0xFE]);

    let linux = Host::sandbox(Os::Linux, tmp.path(), &reg);
    run(&linux, SystemAction::InstallDictionary);
    let text = std::fs::read_to_string(
        tmp.path()
            .join("home/.config/libreoffice/4/user/wordbook/vietnamese.dic"),
    )
    .unwrap();
    assert!(text.starts_with("OOoUserDict1\nlang: vi-VN\ntype: positive\n---\n"));
    assert!(text.lines().any(|l| l == "ác"));
}

#[test]
fn addins_install_list_and_remove_on_windows() {
    let tmp = tempfile::tempdir().unwrap();
    let reg = MemoryRegistry::new();
    reg.create_key(r"Software\Microsoft\Office\16.0\Excel");
    reg.create_key(r"Software\Microsoft\Office\16.0\Word\Resiliency\DisabledItems");
    let options = r"Software\Microsoft\Office\16.0\Excel\Options";
    reg.set_string(options, "OPEN", r#"/R "C:\addins\a.xlam""#)
        .unwrap();
    reg.set_string(options, "OPEN1", r#""C:\addins\virus.xla""#)
        .unwrap();
    reg.set_string(options, "OPEN2", r"C:\addins\c.xll")
        .unwrap();
    reg.set_dword(
        r"Software\Microsoft\Office\Word\Addins\Grammarly.Addin",
        "LoadBehavior",
        3,
    )
    .unwrap();
    let host = Host::sandbox(Os::Windows, tmp.path(), &reg);

    run(&host, SystemAction::InstallAddins);
    let word_startup = tmp
        .path()
        .join("home/AppData/Roaming/Microsoft/Word/STARTUP");
    assert!(word_startup.join(WORD_ADDIN_NAME).is_file());
    assert!(tmp
        .path()
        .join("home/AppData/Roaming/Microsoft/Excel/XLSTART")
        .join(EXCEL_ADDIN_NAME)
        .is_file());
    assert!(!reg.key_exists(r"Software\Microsoft\Office\16.0\Word\Resiliency\DisabledItems"));

    let excel = run(
        &host,
        SystemAction::ListAddins {
            app: OfficeApp::Excel,
        },
    );
    let names: Vec<_> = excel.items.iter().map(|i| i.name.as_str()).collect();
    assert!(names.contains(&EXCEL_ADDIN_NAME));
    assert!(names.contains(&"virus.xla"));
    let word = run(
        &host,
        SystemAction::ListAddins {
            app: OfficeApp::Word,
        },
    );
    assert!(word
        .items
        .iter()
        .any(|i| i.name == "Grammarly.Addin" && i.status == "Đang bật (do phần mềm khác cài)"));

    run(
        &host,
        SystemAction::RemoveAddin {
            app: OfficeApp::Excel,
            name: "virus.xla".into(),
        },
    );
    assert_eq!(
        reg.get(options, "OPEN1"),
        Some(RegValue::Text(r"C:\addins\c.xll".into())),
        "OPEN được đánh số lại liền mạch"
    );
    assert_eq!(reg.get(options, "OPEN2"), None);
    run(
        &host,
        SystemAction::RemoveAddin {
            app: OfficeApp::Word,
            name: WORD_ADDIN_NAME.into(),
        },
    );
    assert!(!word_startup.join(WORD_ADDIN_NAME).exists());
    let missing = run_with(
        &host,
        &SystemAction::RemoveAddin {
            app: OfficeApp::Word,
            name: "khong-co.dotm".into(),
        },
        &no_template,
    );
    assert!(missing.is_err());
}

#[test]
fn enable_macros_and_tweaks_write_registry_like_the_original() {
    let tmp = tempfile::tempdir().unwrap();
    let reg = MemoryRegistry::new();
    reg.create_key(r"Software\Microsoft\Office\15.0\Common");
    let host = Host::sandbox(Os::Windows, tmp.path(), &reg);
    run(&host, SystemAction::EnableMacros);
    for v in ["16.0", "15.0"] {
        for app in ["Word", "Excel", "PowerPoint"] {
            let key = format!(r"Software\Microsoft\Office\{v}\{app}\Security");
            assert_eq!(reg.get(&key, "VBAWarnings"), Some(RegValue::Dword(1)));
            assert_eq!(reg.get(&key, "AccessVBOM"), Some(RegValue::Dword(1)));
        }
    }
    run(
        &host,
        SystemAction::OfficeTweaks {
            disable_protected_view: true,
            disable_start_screen: true,
            disable_spell_check: false,
        },
    );
    assert_eq!(
        reg.get(
            r"Software\Microsoft\Office\16.0\Excel\Security\ProtectedView",
            "DisableInternetFilesInPV"
        ),
        Some(RegValue::Dword(1))
    );
    assert_eq!(
        reg.get(
            r"Software\Policies\Microsoft\Office\16.0\Common\General",
            "DisableBootToOfficeStart"
        ),
        Some(RegValue::Dword(1))
    );
}

#[test]
fn windows_only_actions_are_refused_elsewhere() {
    let tmp = tempfile::tempdir().unwrap();
    let reg = MemoryRegistry::new();
    let linux = Host::sandbox(Os::Linux, tmp.path(), &reg);
    assert!(run_with(&linux, &SystemAction::EnableMacros, &no_template).is_err());
    assert!(run_with(&linux, &SystemAction::InstallAddins, &no_template).is_err());
    let caps = capabilities_for(&linux);
    assert_eq!(caps.os, "linux");
    assert!(!caps.office_detected);
    assert!(caps.supported.contains(&"install_fonts".to_string()));
    let mac = Host::sandbox(Os::MacOs, tmp.path(), &reg);
    run(&mac, SystemAction::InstallAddins);
    assert!(tmp
        .path()
        .join("home/Library/Group Containers/UBF8T346G9.Office/User Content/Startup/Excel")
        .join(EXCEL_ADDIN_NAME)
        .is_file());
    std::fs::write(tmp.path().join("office-installed"), b"").unwrap();
    assert!(capabilities_for(&mac).office_detected);
}

#[test]
fn normal_template_is_created_then_backed_up_and_updated() {
    let tmp = tempfile::tempdir().unwrap();
    let reg = MemoryRegistry::new();
    let host = Host::sandbox(Os::Windows, tmp.path(), &reg);
    let mark = |pkg: &mut Package, o: &WordFormatOptions| -> Result<Outcome> {
        let font = o.font.clone();
        pkg.edit_xml("word/styles.xml", |doc| {
            doc.root.set_attr("data-test-font", font);
            Ok(())
        })?;
        Ok(Outcome::modified("ok"))
    };
    let options = WordFormatOptions {
        font: "Arial".into(),
        ..WordFormatOptions::default()
    };
    let action = SystemAction::SetNormalTemplate(options);
    let first = run_with(&host, &action, &mark).unwrap();
    assert_eq!(first.items[0].status, "Đã tạo mới");
    let path = tmp
        .path()
        .join("home/AppData/Roaming/Microsoft/Templates/Normal.dotm");
    let pkg = Package::open(&path).unwrap();
    assert_eq!(pkg.main_part().unwrap(), "word/document.xml");
    assert_eq!(
        pkg.xml("word/styles.xml")
            .unwrap()
            .root
            .attr("data-test-font"),
        Some("Arial")
    );
    let second = run_with(&host, &action, &mark).unwrap();
    assert_eq!(second.items[0].status, "Đã cập nhật");
    assert!(path.with_extension("dotm.bak").is_file());
    let linux = Host::sandbox(Os::Linux, tmp.path(), &reg);
    assert!(run_with(&linux, &action, &mark).is_err());
}

/// DOCM giả có macro, template đính kèm và ribbon gọi macro.
fn macro_docm() -> Vec<u8> {
    let parts: &[(&str, &str)] = &[
        (
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="bin" ContentType="application/vnd.ms-office.vbaProject"/><Override PartName="/word/document.xml" ContentType="application/vnd.ms-word.document.macroEnabled.main+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/word/vbaData.xml" ContentType="application/vnd.ms-word.vbaData+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.microsoft.com/office/2006/relationships/ui/extensibility" Target="customUI/customUI.xml"/></Relationships>"#,
        ),
        (
            "customUI/customUI.xml",
            r#"<customUI xmlns="http://schemas.microsoft.com/office/2006/01/customui"><ribbon><tabs><tab id="t"><group id="g"><button id="b" onAction="Virus"/></group></tab></tabs></ribbon></customUI>"#,
        ),
        (
            "word/document.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Xin chào</w:t></w:r></w:p></w:body></w:document>"#,
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/><Relationship Id="rId2" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/></Relationships>"#,
        ),
        (
            "word/settings.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:attachedTemplate r:id="rId1"/></w:settings>"#,
        ),
        (
            "word/_rels/settings.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/attachedTemplate" Target="file:///C:/virus.dotm" TargetMode="External"/></Relationships>"#,
        ),
        ("word/vbaProject.bin", "VBA"),
        (
            "word/_rels/vbaProject.bin.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2006/relationships/wordVbaData" Target="vbaData.xml"/></Relationships>"#,
        ),
        (
            "word/vbaData.xml",
            r#"<wne:vbaSuppData xmlns:wne="http://schemas.microsoft.com/office/word/2006/wordml"/>"#,
        ),
    ];
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default();
    for (name, body) in parts {
        zip.start_file(*name, opt).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn remove_macros_strips_vba_template_and_macro_ribbon() {
    let mut pkg = Package::from_bytes(&macro_docm(), Path::new("a.docm")).unwrap();
    assert!(workbee_office::macros::has_macros(&pkg));
    let outcome = workbee_office::macros::remove_macros(&mut pkg).unwrap();
    match outcome {
        Outcome::Modified { new_extension, .. } => assert_eq!(new_extension, Some("docx")),
        other => panic!("{other:?}"),
    }
    for gone in [
        "word/vbaProject.bin",
        "word/vbaData.xml",
        "word/_rels/vbaProject.bin.rels",
        "customUI/customUI.xml",
    ] {
        assert!(!pkg.has(gone), "{gone} vẫn còn");
    }
    assert_eq!(
        pkg.content_type("word/document.xml").unwrap().as_deref(),
        Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml")
    );
    let ct = String::from_utf8(pkg.get("[Content_Types].xml").unwrap().to_vec()).unwrap();
    assert!(!ct.contains("vbaProject") && !ct.contains("vbaData"));
    assert!(pkg.relationships("word/document.xml").unwrap().len() == 1);
    assert!(pkg.relationships("word/settings.xml").unwrap().is_empty());
    assert!(pkg.relationships("").unwrap().len() == 1);
    let settings = pkg.xml("word/settings.xml").unwrap();
    assert!(settings.root.child("attachedTemplate").is_none());
    // lần hai: không còn gì
    assert!(matches!(
        workbee_office::macros::remove_macros(&mut pkg).unwrap(),
        Outcome::Unchanged { .. }
    ));
}

#[test]
fn cleaner_quarantines_startup_files_and_converts_folder_files() {
    let tmp = tempfile::tempdir().unwrap();
    let reg = MemoryRegistry::new();
    let host = Host::sandbox(Os::Windows, tmp.path(), &reg);
    run(&host, SystemAction::InstallAddins);
    let xlstart = tmp
        .path()
        .join("home/AppData/Roaming/Microsoft/Excel/XLSTART");
    std::fs::write(xlstart.join("Book1.xlsm"), macro_docm()).unwrap();
    std::fs::write(xlstart.join("PERSONAL.XLSB"), macro_docm()).unwrap();
    std::fs::write(xlstart.join("notes.txt"), b"plain").unwrap();

    let docs = tmp.path().join("docs");
    std::fs::create_dir_all(docs.join("sub/BACKUP")).unwrap();
    std::fs::write(docs.join("sub/bao cao.docm"), macro_docm()).unwrap();
    std::fs::write(docs.join("sub/BACKUP/old.docm"), macro_docm()).unwrap();
    std::fs::write(docs.join("trung.docm"), macro_docm()).unwrap();
    std::fs::write(docs.join("trung.docx"), b"da co").unwrap();

    let report = run(
        &host,
        SystemAction::CleanMacroViruses {
            folders: vec![docs.clone()],
        },
    );
    assert!(!xlstart.join("Book1.xlsm").exists(), "{report:?}");
    assert!(xlstart.join("PERSONAL.XLSB").exists());
    assert!(
        xlstart.join(EXCEL_ADDIN_NAME).exists(),
        "add-in đi kèm được giữ"
    );
    assert!(xlstart.join("notes.txt").exists());
    let quarantined: Vec<_> = walk(&tmp.path().join("workbee-data/quarantine"));
    assert!(quarantined.iter().any(|p| p.ends_with("Excel/Book1.xlsm")));

    assert!(!docs.join("sub/bao cao.docm").exists());
    let cleaned = Package::open(&docs.join("sub/bao cao.docx")).unwrap();
    assert!(!workbee_office::macros::has_macros(&cleaned));
    assert!(walk(&docs.join("sub/BACKUP")).iter().any(|p| p
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with(".docm.BAK")));
    assert!(
        docs.join("sub/BACKUP/old.docm").exists(),
        "không quét thư mục BACKUP"
    );
    assert!(
        docs.join("trung.docm").exists(),
        "không ghi đè file đích có sẵn"
    );
    assert_eq!(std::fs::read(docs.join("trung.docx")).unwrap(), b"da co");
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}
