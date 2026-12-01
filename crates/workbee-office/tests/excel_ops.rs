//! Kiểm thử đầu-cuối các việc Excel trên một workbook thật (2 sheet, chuỗi dùng chung, style ngày).

use std::io::Write;
use std::path::{Path, PathBuf};

use workbee_office::package::Package;
use workbee_office::xml::Document;
use workbee_office::*;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/></Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>"#;

const WORKBOOK: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><workbookPr/><bookViews><workbookView activeTab="1"/></bookViews><sheets><sheet name="Lương" sheetId="1" r:id="rId1"/><sheet name="Thu chi" sheetId="2" r:id="rId2"/></sheets><definedNames><definedName name="An" hidden="1">'Lương'!$A$1</definedName><definedName name="Loi">#REF!$A$1</definedName><definedName name="_xlfn.XLOOKUP" hidden="1">#NAME?</definedName><definedName name="Tot">'Lương'!$B$2</definedName></definedNames></workbook>"#;

const WORKBOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy\-mm\-dd"/></numFmts><fonts count="1"><font><sz val="11"/><name val=".VnTime"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs><cellStyles count="2"><cellStyle name="Normal" xfId="0" builtinId="0"/><cellStyle name="Rác" xfId="1"/></cellStyles></styleSheet>"#;

const SHARED: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="4" uniqueCount="4"><si><t>Họ tên</t></si><si><t>05/01/2024</t></si><si><t>31/02/2024</t></si><si><r><t>xin </t></r><r><t>chào</t></r></si></sst>"#;

const SHEET1: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="A1:C3"/><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>3</v></c></row><row r="2"><c r="A2" t="s"><v>1</v></c><c r="B2" s="1"><v>45000</v></c><c r="C2" t="s"><v>2</v></c></row><row r="3"><c r="A3"/><c r="B3" t="inlineStr"><is><t>ghi chú</t></is></c></row></sheetData><pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/></worksheet>"#;

const SHEET2: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><headerFooter><oddHeader>&amp;LCông ty ABC&amp;CTrang &amp;P / &amp;N</oddHeader></headerFooter></worksheet>"#;

const APP: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Company>Công ty bí mật</Company></Properties>"#;

fn fixture(dir: &Path) -> PathBuf {
    let path = dir.join("bang tinh.xlsx");
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opt = zip::write::SimpleFileOptions::default();
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("docProps/app.xml", APP),
        ("xl/workbook.xml", WORKBOOK),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
        ("xl/styles.xml", STYLES),
        ("xl/sharedStrings.xml", SHARED),
        ("xl/worksheets/sheet1.xml", SHEET1),
        ("xl/worksheets/sheet2.xml", SHEET2),
    ] {
        zip.start_file(name, opt).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn run_one(task: OfficeTask, input: &Path) -> (PathBuf, String) {
    let request = OfficeRequest {
        task,
        targets: vec![input.to_path_buf()],
        output: OutputMode::NewFile,
    };
    let reports = run(&request, &mut |_, _| {}, &|| false).unwrap();
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert!(report.ok, "lỗi: {}", report.message);
    (report.output.clone().expect("phải ghi file"), report.message.clone())
}

fn part(path: &Path, name: &str) -> Document {
    Package::open(path).unwrap().xml(name).unwrap()
}

#[test]
fn page_numbers_on_all_sheets_then_remove() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let (out, msg) = run_one(
        OfficeTask::ExcelPageNumbers(ExcelPageNumberOptions::default()),
        &input,
    );
    assert!(msg.contains("2 sheet"), "{msg}");
    assert!(out.ends_with("bang tinh-vp.xlsx"));
    let s1 = part(&out, "xl/worksheets/sheet1.xml");
    let footer = s1.root.child("headerFooter").unwrap().child("oddFooter").unwrap().text();
    assert_eq!(footer, "&C&\"Times New Roman,Regular\"&11Trang &P / &N");
    assert_eq!(s1.root.child("pageMargins").unwrap().attr("footer"), Some("0.255906"));
    // Sheet 2: số trang cũ ở header bị bỏ, chữ công ty giữ lại.
    let s2 = part(&out, "xl/worksheets/sheet2.xml");
    let hf = s2.root.child("headerFooter").unwrap();
    assert_eq!(hf.child("oddHeader").unwrap().text(), "&LCông ty ABC");
    assert!(hf.child("oddFooter").unwrap().text().contains("&P"));

    let (removed, _) = run_one(
        OfficeTask::ExcelPageNumbers(ExcelPageNumberOptions {
            remove: true,
            ..Default::default()
        }),
        &out,
    );
    let s1 = part(&removed, "xl/worksheets/sheet1.xml");
    assert!(s1.root.child("headerFooter").is_none());
    let s2 = part(&removed, "xl/worksheets/sheet2.xml");
    assert_eq!(
        s2.root.child("headerFooter").unwrap().child("oddHeader").unwrap().text(),
        "&LCông ty ABC"
    );
}

#[test]
fn print_setup_active_sheet_with_title_rows() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let options = ExcelPrintOptions {
        orientation: Some(Orientation::Landscape),
        fit: ExcelFitMode::FitColumns,
        use_title_rows: true,
        title_rows: "1:2".into(),
        all_sheets: false,
        ..Default::default()
    };
    let (out, _) = run_one(OfficeTask::ExcelPrintSetup(options), &input);
    // Sheet đang mở là "Thu chi" (activeTab = 1).
    let s2 = part(&out, "xl/worksheets/sheet2.xml");
    let setup = s2.root.child("pageSetup").unwrap();
    assert_eq!(setup.attr("orientation"), Some("landscape"));
    assert_eq!(setup.attr("fitToWidth"), Some("1"));
    assert_eq!(setup.attr("fitToHeight"), Some("0"));
    let s1 = part(&out, "xl/worksheets/sheet1.xml");
    assert!(s1.root.child("pageSetup").is_none());
    let wb = part(&out, "xl/workbook.xml");
    let title = wb
        .root
        .child("definedNames")
        .unwrap()
        .children_named("definedName")
        .find(|d| d.attr("name") == Some("_xlnm.Print_Titles"))
        .unwrap();
    assert_eq!(title.attr("localSheetId"), Some("1"));
    assert_eq!(title.text(), "'Thu chi'!$1:$2");

    let (reset, _) = run_one(OfficeTask::ExcelResetPrint { all_sheets: true }, &out);
    let s2 = part(&reset, "xl/worksheets/sheet2.xml");
    let setup = s2.root.child("pageSetup").unwrap();
    assert_eq!(setup.attr("orientation"), Some("portrait"));
    assert!(setup.attr("fitToWidth").is_none());
    let wb = part(&reset, "xl/workbook.xml");
    assert!(!wb
        .root
        .child("definedNames")
        .unwrap()
        .children_named("definedName")
        .any(|d| d.attr("name") == Some("_xlnm.Print_Titles")));
}

#[test]
fn invalid_title_rows_fail_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let request = OfficeRequest {
        task: OfficeTask::ExcelPrintSetup(ExcelPrintOptions {
            use_title_rows: true,
            title_rows: "A1".into(),
            ..Default::default()
        }),
        targets: vec![input.clone()],
        output: OutputMode::NewFile,
    };
    let reports = run(&request, &mut |_, _| {}, &|| false).unwrap();
    assert!(!reports[0].ok);
    assert!(!dir.path().join("bang tinh-vp.xlsx").exists());
}

#[test]
fn normalize_dates_converts_formats_and_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let (out, msg) = run_one(OfficeTask::ExcelNormalizeDates, &input);
    assert!(msg.contains("2 kiểu") && msg.contains("1 ô"), "{msg}");
    let styles = part(&out, "xl/styles.xml");
    let fmt = styles
        .root
        .child("numFmts")
        .unwrap()
        .children_named("numFmt")
        .find(|f| f.attr("formatCode") == Some("dd/mm/yyyy"))
        .unwrap();
    assert_eq!(fmt.attr("numFmtId"), Some("165"));
    let xfs: Vec<_> = styles
        .root
        .child("cellXfs")
        .unwrap()
        .children_named("xf")
        .map(|x| x.attr("numFmtId").unwrap().to_string())
        .collect();
    // xf 1 (14) và xf 2 (164) đổi sang 165; xf 3 là bản sao của xf 0 cho ô chữ đã đổi.
    assert_eq!(xfs, ["0", "165", "165", "165"]);
    let s1 = part(&out, "xl/worksheets/sheet1.xml");
    let row2 = s1.root.child("sheetData").unwrap().children_named("row").nth(1).unwrap();
    let a2 = row2.child("c").unwrap();
    assert_eq!(a2.attr("t"), None);
    assert_eq!(a2.attr("s"), Some("3"));
    assert_eq!(a2.child("v").unwrap().text(), "45296");
    // 31/02/2024 không có thật: giữ nguyên chữ.
    let c2 = row2.children_named("c").nth(2).unwrap();
    assert_eq!(c2.attr("t"), Some("s"));
    // Ô trống A3 trong cột ngày nhận định dạng ngày.
    let row3 = s1.root.child("sheetData").unwrap().children_named("row").nth(2).unwrap();
    assert_eq!(row3.child("c").unwrap().attr("s"), Some("3"));
    let sst = part(&out, "xl/sharedStrings.xml");
    assert_eq!(sst.root.attr("count"), Some("3"));
}

#[test]
fn security_read_only_with_password_then_unlock() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let (out, _) = run_one(
        OfficeTask::ExcelSecurity(SecurityOptions {
            author: "Phòng Kế toán".into(),
            title: "Bảng lương".into(),
            clean_metadata: true,
            protect: ProtectMode::ReadOnly,
            password: "123".into(),
        }),
        &input,
    );
    let s1 = part(&out, "xl/worksheets/sheet1.xml");
    let p = s1.root.child("sheetProtection").unwrap();
    assert_eq!(p.attr("algorithmName"), Some("SHA-512"));
    assert_eq!(p.attr("spinCount"), Some("100000"));
    assert_eq!(p.attr("sheet"), Some("1"));
    let names: Vec<_> = s1.root.elements().map(|e| e.local().to_string()).collect();
    assert_eq!(names, ["dimension", "sheetData", "sheetProtection", "pageMargins"]);
    let wb = part(&out, "xl/workbook.xml");
    let wp = wb.root.child("workbookProtection").unwrap();
    assert_eq!(wp.attr("lockStructure"), Some("1"));
    assert!(wp.attr("workbookHashValue").is_some());
    let order: Vec<_> = wb.root.elements().map(|e| e.local().to_string()).collect();
    assert_eq!(order[..3], ["workbookPr", "workbookProtection", "bookViews"]);
    let app = part(&out, "docProps/app.xml");
    assert!(app.root.child("Company").is_none());
    let core = part(&out, "docProps/core.xml");
    assert_eq!(core.root.child("creator").unwrap().text(), "Phòng Kế toán");

    let (open, _) = run_one(
        OfficeTask::ExcelSecurity(SecurityOptions {
            protect: ProtectMode::Unlock,
            ..Default::default()
        }),
        &out,
    );
    assert!(part(&open, "xl/worksheets/sheet1.xml").root.child("sheetProtection").is_none());
    assert!(part(&open, "xl/workbook.xml").root.child("workbookProtection").is_none());
}

#[test]
fn cleanup_removes_hidden_broken_names_and_unused_styles() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let (out, msg) = run_one(OfficeTask::ExcelCleanup(ExcelCleanupOptions::default()), &input);
    assert_eq!(msg, "Đã xoá 1 tên vùng ẩn, 1 tên vùng bị lỗi và 1 kiểu định dạng thừa.");
    let wb = part(&out, "xl/workbook.xml");
    let names: Vec<_> = wb
        .root
        .child("definedNames")
        .unwrap()
        .children_named("definedName")
        .map(|d| d.attr("name").unwrap().to_string())
        .collect();
    assert_eq!(names, ["_xlfn.XLOOKUP", "Tot"]);
}

#[test]
fn change_case_keeps_formulas_and_sheet_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let (out, _) = run_one(
        OfficeTask::ChangeCase(CaseOptions { mode: CaseMode::Upper }),
        &input,
    );
    let sst = part(&out, "xl/sharedStrings.xml");
    let texts: Vec<_> = sst.root.children_named("si").map(|s| s.text()).collect();
    assert_eq!(texts, ["HỌ TÊN", "05/01/2024", "31/02/2024", "XIN CHÀO"]);
    // Ranh giới run giữ nguyên khi độ dài không đổi.
    let runs: Vec<_> = sst.root.children_named("si").nth(3).unwrap().children_named("r").map(|r| r.text()).collect();
    assert_eq!(runs, ["XIN ", "CHÀO"]);
    let s1 = part(&out, "xl/worksheets/sheet1.xml");
    assert_eq!(s1.root.descendants("is")[0].text(), "GHI CHÚ");
    let wb = part(&out, "xl/workbook.xml");
    let first = wb.root.child("sheets").unwrap().child("sheet").unwrap();
    assert_eq!(first.attr("name"), Some("Lương"));
}

#[test]
fn tcvn3_upper_font_text_becomes_real_uppercase() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tcvn3.xlsx");
    let tcvn = |s: &str| vn::convert(s, VnEncoding::Unicode, VnEncoding::Tcvn3);
    let shared = format!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="3" uniqueCount="2"><si><t>{}</t></si><si><t>{}</t></si></sst>"#,
        tcvn("cộng hoà"),
        tcvn("xã hội")
    );
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="13"/><name val=".VnTime"/></font><font><b/><sz val="13"/><name val=".VnTimeH"/></font></fonts><fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs></styleSheet>"#;
    let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" s="1" t="s"><v>0</v></c><c r="B1" s="1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="s"><v>0</v></c></row></sheetData></worksheet>"#;
    let workbook = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opt = zip::write::SimpleFileOptions::default();
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("xl/workbook.xml", workbook),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
        ("xl/styles.xml", styles),
        ("xl/sharedStrings.xml", shared.as_str()),
        ("xl/worksheets/sheet1.xml", sheet),
    ] {
        zip.start_file(name, opt).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();

    let (out, _) = run_one(
        OfficeTask::ConvertEncoding(EncodingOptions {
            from: VnEncoding::Tcvn3,
            to: VnEncoding::Unicode,
            ..Default::default()
        }),
        &path,
    );
    let sst = part(&out, "xl/sharedStrings.xml");
    let texts: Vec<_> = sst.root.children_named("si").map(|s| s.text()).collect();
    // Chuỗi 0 dùng chung cho ô font thường (A2) nên giữ chữ thường; ô A1 font chữ hoa nhận bản sao.
    assert_eq!(texts, ["cộng hoà", "XÃ HỘI", "CỘNG HOÀ"]);
    assert_eq!(sst.root.attr("uniqueCount"), Some("3"));
    let s1 = part(&out, "xl/worksheets/sheet1.xml");
    let cells = s1.root.descendants("c");
    assert_eq!(cells[0].child("v").unwrap().text(), "2");
    assert_eq!(cells[2].child("v").unwrap().text(), "0");
    let styles = part(&out, "xl/styles.xml");
    let fonts: Vec<_> = styles
        .root
        .descendants("name")
        .iter()
        .map(|n| n.attr("val").unwrap().to_string())
        .collect();
    assert_eq!(fonts, ["Times New Roman", "Times New Roman"]);
}
