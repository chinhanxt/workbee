//! Việc văn phòng trên menu: nhận dạng Word/Excel (có/không macro), danh sách việc, và chạy job thật.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use morphix_core::kind::TextFormat;
use morphix_core::{
    action_id, detect, menu_actions, run_job, static_menu_groups, CancelToken, FileKind, Job, OfficeAction,
    Operation, Quality,
};

const CT_DOCX_MAIN: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const CT_DOCM_MAIN: &str = "application/vnd.ms-word.document.macroEnabled.main+xml";
const CT_XLSX_MAIN: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
const CT_XLSM_MAIN: &str = "application/vnd.ms-excel.sheet.macroEnabled.main+xml";

/// Gói zip từ danh sách (tên, nội dung). `[Content_Types].xml` ghi trước như LibreOffice/openpyxl,
/// để `infer` không tự nhận ra và việc nhận dạng phải đi qua mục lục zip.
fn write_zip(path: &Path, parts: &[(&str, String)]) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    for (name, data) in parts {
        zip.start_file(*name, options).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn content_types(main_part: &str, main_ct: &str, macros: bool) -> String {
    let vba = if macros {
        r#"<Default Extension="bin" ContentType="application/vnd.ms-office.vbaProject"/>"#
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{vba}<Override PartName="/{main_part}" ContentType="{main_ct}"/></Types>"#
    )
}

fn root_rels(main_part: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="{main_part}"/></Relationships>"#
    )
}

fn word(dir: &Path, name: &str, text: &str, macros: bool) -> PathBuf {
    let path = dir.join(name);
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body><w:p><w:r><w:rPr><w:rFonts w:ascii=".VnTime" w:hAnsi=".VnTime"/></w:rPr><w:t>{text}</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#
    );
    let mut parts = vec![
        ("[Content_Types].xml", content_types("word/document.xml", if macros { CT_DOCM_MAIN } else { CT_DOCX_MAIN }, macros)),
        ("_rels/.rels", root_rels("word/document.xml")),
        ("word/document.xml", document),
    ];
    if macros {
        parts.push((
            "word/_rels/document.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdVba" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/></Relationships>"#.to_string(),
        ));
        parts.push(("word/vbaProject.bin", "VBA".to_string()));
    }
    write_zip(&path, &parts);
    path
}

fn excel(dir: &Path, name: &str, macros: bool) -> PathBuf {
    let path = dir.join(name);
    let workbook = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    let wb_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
    let sheet = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>15/08/2024</t></is></c><c r="B1"><v>5000000</v></c></row></sheetData></worksheet>"#;
    let mut parts = vec![
        (
            "[Content_Types].xml",
            content_types("xl/workbook.xml", if macros { CT_XLSM_MAIN } else { CT_XLSX_MAIN }, macros)
                .replace(
                    "</Types>",
                    r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
                ),
        ),
        ("_rels/.rels", root_rels("xl/workbook.xml")),
        ("xl/workbook.xml", workbook.to_string()),
        ("xl/_rels/workbook.xml.rels", wb_rels.to_string()),
        ("xl/worksheets/sheet1.xml", sheet.to_string()),
    ];
    if macros {
        parts.push(("xl/vbaProject.bin", "VBA".to_string()));
    }
    write_zip(&path, &parts);
    path
}

fn read_part(path: &Path, name: &str) -> String {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut out = String::new();
    archive.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

fn run(inputs: Vec<PathBuf>, action: OfficeAction) -> morphix_core::JobReport {
    let job = Job { inputs, operation: Operation::Office(action), quality: Quality::Balanced, out_dir: None };
    run_job(&job, &CancelToken::new(), &|_| {})
}

#[test]
fn detects_word_excel_and_macros_from_zip_contents() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(detect(&word(dir.path(), "a.docx", "x", false)).unwrap(), FileKind::Text(TextFormat::Docx));
    assert_eq!(detect(&word(dir.path(), "a.docm", "x", true)).unwrap(), FileKind::WordMacro);
    assert_eq!(detect(&excel(dir.path(), "a.xlsx", false)).unwrap(), FileKind::Spreadsheet { macros: false });
    assert_eq!(detect(&excel(dir.path(), "a.xlsm", true)).unwrap(), FileKind::Spreadsheet { macros: true });
    // Zip thường vẫn là file nén.
    let plain = dir.path().join("a.zip");
    write_zip(&plain, &[("readme.txt", "hi".into())]);
    assert_eq!(detect(&plain).unwrap(), FileKind::Archive(morphix_core::kind::ArchiveFormat::Zip));
}

#[test]
fn menu_offers_office_actions_next_to_text_conversions() {
    let ids = |kinds: &[FileKind]| -> Vec<String> { menu_actions(kinds).iter().map(|a| action_id(a.kind)).collect() };
    let docx = ids(&[FileKind::Text(TextFormat::Docx)]);
    assert!(docx.contains(&"text:md".to_string()), "{docx:?}");
    assert!(docx.contains(&"office:nd30".to_string()));
    assert!(docx.contains(&"office:tcvn3-unicode".to_string()));
    assert!(!docx.contains(&"office:remove-macros".to_string()));
    let docm = ids(&[FileKind::WordMacro]);
    assert!(docm.contains(&"text:md".to_string()) && docm.contains(&"office:remove-macros".to_string()));
    let xlsx = ids(&[FileKind::Spreadsheet { macros: false }]);
    assert!(xlsx.contains(&"office:print-a4".to_string()) && xlsx.contains(&"office:dates".to_string()));
    assert!(!xlsx.contains(&"office:nd30".to_string()));
    // Nén thành file nén vẫn có, như mọi loại file.
    assert!(xlsx.contains(&"archive:zip".to_string()));
    let labels: Vec<String> = menu_actions(&[FileKind::Text(TextFormat::Docx)])
        .iter()
        .map(morphix_core::menu_label)
        .collect();
    assert!(labels.contains(&"Chuẩn hoá thể thức NĐ30".to_string()));
}

#[test]
fn static_menu_has_word_and_excel_groups() {
    let groups = static_menu_groups();
    let word = groups.iter().find(|g| g.key == "word").unwrap();
    assert_eq!(word.extensions, ["docx", "docm"]);
    let word_ids: Vec<String> = word.actions.iter().map(|a| action_id(a.kind)).collect();
    assert_eq!(
        word_ids,
        ["office:pdf", "office:nd30", "office:tcvn3-unicode", "office:vni-unicode", "office:clean-info", "office:remove-macros"]
    );
    // Nhóm Văn bản lọc theo cả .txt nên không được mang việc văn phòng.
    let text = groups.iter().find(|g| g.key == "text").unwrap();
    assert!(text.actions.iter().all(|a| !action_id(a.kind).starts_with("office:")));
    let excel = groups.iter().find(|g| g.key == "excel").unwrap();
    let excel_ids: Vec<String> = excel.actions.iter().map(|a| action_id(a.kind)).collect();
    assert_eq!(
        excel_ids,
        [
            "office:pdf", "office:print-a4", "office:dates", "office:tcvn3-unicode", "office:vni-unicode",
            "office:clean-info", "office:remove-macros"
        ]
    );
}

#[test]
fn nd30_job_writes_a_new_vp_file_with_page_numbers_and_keeps_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let input = word(dir.path(), "cong van.docx", "Kính gửi", false);
    let before = std::fs::read(&input).unwrap();
    let report = run(vec![input.clone()], OfficeAction::Nd30);
    let output = report.items[0].result.as_ref().expect("chạy được").clone();
    assert_eq!(output, dir.path().join("cong van-vp.docx"));
    assert_eq!(std::fs::read(&input).unwrap(), before, "file gốc không bị đụng");
    let styles = read_part(&output, "word/styles.xml");
    assert!(styles.contains("Times New Roman"));
    assert!(styles.contains("Heading1") || styles.contains("heading 1"));
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&output).unwrap()).unwrap();
    let header_names: Vec<String> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().unwrap_or_default().to_string())
        .filter(|n| n.starts_with("word/header"))
        .collect();
    assert!(!header_names.is_empty());
    let header = read_part(&output, &header_names[0]);
    assert!(header.contains("PAGE"));
    // Chạy lần nữa: không đè file -vp đã có.
    let again = run(vec![input], OfficeAction::Nd30);
    assert_eq!(again.items[0].result.as_ref().unwrap(), &dir.path().join("cong van-vp (1).docx"));
}

#[test]
fn tcvn3_job_converts_text_and_font() {
    let dir = tempfile::tempdir().unwrap();
    let input = word(dir.path(), "cu.docx", "Céng hoµ x· héi", false);
    let report = run(vec![input], OfficeAction::Tcvn3ToUnicode);
    let output = report.items[0].result.as_ref().unwrap();
    let document = read_part(output, "word/document.xml");
    assert!(document.contains("Cộng hoà xã hội"), "{document}");
    assert!(!document.contains(".VnTime"));
}

#[test]
fn remove_macros_changes_extension_and_wrong_files_report_clearly() {
    let dir = tempfile::tempdir().unwrap();
    let docm = word(dir.path(), "co macro.docm", "x", true);
    let report = run(vec![docm], OfficeAction::RemoveMacros);
    let output = report.items[0].result.as_ref().unwrap();
    assert_eq!(output, &dir.path().join("co macro-vp.docx"));
    let mut archive = zip::ZipArchive::new(std::fs::File::open(output).unwrap()).unwrap();
    assert!(archive.by_name("word/vbaProject.bin").is_err());
    // Việc Excel trên file Word: lỗi rõ, không tạo file.
    let docx = word(dir.path(), "thuong.docx", "x", false);
    let report = run(vec![docx], OfficeAction::PrintA4);
    let error = report.items[0].result.as_ref().unwrap_err().to_string();
    assert!(error.contains("Trang in A4 vừa khổ"), "{error}");
    assert!(!dir.path().join("thuong-vp.docx").exists());
}

#[test]
fn excel_dates_job_runs() {
    let dir = tempfile::tempdir().unwrap();
    let input = excel(dir.path(), "luong.xlsx", false);
    let report = run(vec![input], OfficeAction::Dates);
    let output = report.items[0].result.as_ref().expect("chạy được");
    let sheet = read_part(output, "xl/worksheets/sheet1.xml");
    // Ô chữ "15/08/2024" thành số ngày thật (45519).
    assert!(sheet.contains("45519"), "{sheet}");
}
