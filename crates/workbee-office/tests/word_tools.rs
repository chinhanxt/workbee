//! Test tích hợp các việc Word trên file DOCX thật (dựng trong test).
//!
//! Đặt `WORKBEE_WORD_SAMPLE=/đường/dẫn.docx` để chạy thêm trên một file ngoài (ví dụ tạo bằng
//! python-docx), và `WORKBEE_WORD_OUT=/thư/mục` để chép mọi file kết quả ra đó (kiểm bằng
//! LibreOffice).

use std::io::Write;
use std::path::{Path, PathBuf};

use workbee_office::package::Package;
use workbee_office::task::*;
use workbee_office::{process_file, vn};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

fn para(style: Option<&str>, text: &str) -> String {
    let ppr = style.map_or(String::new(), |s| {
        format!(r#"<w:pPr><w:pStyle w:val="{s}"/></w:pPr>"#)
    });
    format!(r#"<w:p>{ppr}<w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn page_break() -> &'static str {
    r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#
}

/// DOCX 5 trang (ngắt trang tường minh), Heading 1/2, ngắt dòng mềm, nháy thẳng, dấu cách thừa,
/// một trang chia giữa đoạn bằng `w:lastRenderedPageBreak`.
fn build_docx(path: &Path, body_extra: &str) {
    let mut body = String::new();
    body.push_str(&para(Some("Heading1"), "Chương 1. Mở đầu"));
    body.push_str(r#"<w:p><w:r><w:t xml:space="preserve">Có  hai   dấu cách và "ngoặc" thẳng.</w:t><w:br/><w:t>Dòng sau Shift+Enter.</w:t></w:r></w:p>"#);
    body.push_str(&para(Some("Heading2"), "1.1 Mục con"));
    body.push_str(page_break());
    for page in 2..=4 {
        body.push_str(&para(Some("Heading1"), &format!("Chương {page}")));
        body.push_str(&para(None, &format!("Nội dung trang {page}.")));
        body.push_str(page_break());
    }
    body.push_str(r#"<w:p><w:r><w:t>Trang 5 phần đầu.</w:t></w:r><w:r><w:lastRenderedPageBreak/><w:t>Trang 6 phần sau.</w:t></w:r></w:p>"#);
    body.push_str(body_extra);
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1701" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:rFonts w:asciiTheme="majorHAnsi"/><w:color w:val="2F5496" w:themeColor="accent1"/><w:sz w:val="32"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="1"/></w:pPr></w:style></w:styles>"#
    );
    let files: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#.into()),
        ("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.into()),
        ("word/_rels/document.xml.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#.into()),
        ("word/document.xml", document),
        ("word/styles.xml", styles),
    ];
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opt = zip::write::SimpleFileOptions::default();
    for (name, data) in files {
        zip.start_file(name, opt).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

struct Run {
    dir: tempfile::TempDir,
    input: PathBuf,
    /// Tiền tố tên file xuất ra `WORKBEE_WORD_OUT`, để các bộ test không ghi đè nhau.
    tag: &'static str,
}

impl Run {
    fn new(extra: &str) -> Run {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("mau.docx");
        build_docx(&input, extra);
        Run {
            dir,
            input,
            tag: "dung",
        }
    }

    fn from(path: &Path) -> Run {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("mau.docx");
        std::fs::copy(path, &input).unwrap();
        Run {
            dir,
            input,
            tag: "ngoai",
        }
    }

    /// Chạy việc trên `input`, trả gói kết quả và thông điệp.
    fn apply(&self, name: &str, task: OfficeTask, input: &Path) -> (Package, PathBuf, String) {
        let (out, message) = process_file(&task, input, OutputMode::NewFile)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let out = out.unwrap_or_else(|| panic!("{name}: không ghi file ({message})"));
        let named = self.dir.path().join(format!("{name}.docx"));
        std::fs::rename(&out, &named).unwrap();
        if let Ok(dir) = std::env::var("WORKBEE_WORD_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            let target = Path::new(&dir).join(format!("{}-{name}.docx", self.tag));
            std::fs::copy(&named, target).unwrap();
        }
        // File ghi ra phải đọc lại được và mọi part XML phải phân tích được.
        let pkg = Package::open(&named).unwrap();
        for part in pkg
            .part_names()
            .filter(|p| p.ends_with(".xml") || p.ends_with(".rels"))
        {
            pkg.xml(part)
                .unwrap_or_else(|e| panic!("{name}: {part} hỏng: {e}"));
        }
        (pkg, named, message)
    }
}

fn xml(pkg: &Package, part: &str) -> String {
    String::from_utf8(pkg.get(part).unwrap().to_vec()).unwrap()
}

fn all_xml(pkg: &Package) -> String {
    pkg.part_names()
        .filter(|p| p.starts_with("word/") && p.ends_with(".xml"))
        .map(|p| xml(pkg, p))
        .collect::<Vec<_>>()
        .join("\n")
}

fn suite(run: &Run, rendered_mid_paragraph: bool) {
    let input = run.input.clone();

    let (pkg, _, msg) = run.apply(
        "format",
        OfficeTask::WordFormat(WordFormatOptions::default()),
        &input,
    );
    let styles = xml(&pkg, "word/styles.xml");
    assert!(styles.contains(r#"w:ascii="Times New Roman""#), "{msg}");
    assert!(styles.contains(r#"<w:sz w:val="28"/>"#));
    let doc = xml(&pkg, "word/document.xml");
    assert!(doc.contains(r#"w:left="1701""#) && doc.contains(r#"w:code="9""#));
    assert!(doc.contains(r#"w:line="276""#), "giãn dòng 1.15");

    let numbers = WordPageNumberOptions {
        position: PagePosition::BottomCenter,
        format: WordPageFormat::TrangNOfTotal,
        ..Default::default()
    };
    let (pkg, numbered, _) = run.apply(
        "so-trang",
        OfficeTask::WordPageNumbers(numbers.clone()),
        &input,
    );
    let all = all_xml(&pkg);
    assert!(all.contains("PAGE") && all.contains("NUMPAGES") && all.contains(">Trang <"));
    assert!(xml(&pkg, "word/document.xml").contains("w:footerReference"));

    let (pkg, _, msg) = run.apply("xoa-so-trang", OfficeTask::WordRemovePageNumbers, &numbered);
    assert!(!all_xml(&pkg).contains(" PAGE "), "{msg}");

    let skip = WordPageNumberOptions {
        skip_pages: 2,
        ..numbers.clone()
    };
    let (pkg, _, msg) = run.apply("so-trang-bo-2", OfficeTask::WordPageNumbers(skip), &input);
    let doc = xml(&pkg, "word/document.xml");
    assert_eq!(doc.matches("<w:sectPr").count(), 2, "{msg}");
    assert!(doc.contains(r#"w:start="1""#));

    let rotate = WordRotatePagesOptions {
        pages: "3".into(),
        orientation: Orientation::Landscape,
        margins: Margins::default(),
    };
    let (pkg, rotated, msg) = run.apply(
        "xoay-trang-3",
        OfficeTask::WordRotatePages(rotate.clone()),
        &input,
    );
    let doc = xml(&pkg, "word/document.xml");
    assert_eq!(doc.matches("<w:sectPr").count(), 3, "{msg}");
    assert_eq!(doc.matches(r#"w:orient="landscape""#).count(), 1);

    if rendered_mid_paragraph {
        let mid = WordRotatePagesOptions {
            pages: "6".into(),
            ..rotate.clone()
        };
        let (pkg, _, msg) = run.apply("xoay-trang-6", OfficeTask::WordRotatePages(mid), &input);
        let doc = xml(&pkg, "word/document.xml");
        assert_eq!(doc.matches(r#"w:orient="landscape""#).count(), 1, "{msg}");
        assert!(
            doc.contains("Trang 5 phần đầu.</w:t></w:r><w:pPr>")
                || doc.contains("<w:t>Trang 6 phần sau.")
        );
    }

    let (pkg, _, msg) = run.apply("dem-section", OfficeTask::WordRemoveSections, &rotated);
    assert_eq!(
        xml(&pkg, "word/document.xml").matches("<w:sectPr").count(),
        1,
        "{msg}"
    );
    let (_, message) = process_file(
        &OfficeTask::WordCountSections,
        &rotated,
        OutputMode::NewFile,
    )
    .unwrap();
    assert_eq!(message, "Có 3 section.");

    let (pkg, _, _) = run.apply(
        "ngang-toan-bo",
        OfficeTask::WordOrientation(WordOrientationOptions {
            orientation: Orientation::Landscape,
            margins: Margins::default(),
        }),
        &rotated,
    );
    assert_eq!(
        xml(&pkg, "word/document.xml")
            .matches(r#"w:orient="landscape""#)
            .count(),
        3
    );
    let (pkg, _, _) = run.apply("ve-doc", OfficeTask::WordResetOrientation, &rotated);
    let doc = xml(&pkg, "word/document.xml");
    assert!(!doc.contains("landscape") && doc.matches("<w:sectPr").count() == 1);

    let toc = WordHeaderTocOptions {
        header: "CÔNG TY ABC".into(),
        footer: "Lưu hành nội bộ".into(),
        ..Default::default()
    };
    let (pkg, with_toc, msg) = run.apply("muc-luc", OfficeTask::WordHeaderToc(toc), &input);
    let all = all_xml(&pkg);
    assert!(
        all.contains("MỤC LỤC") && all.contains(r#"TOC \o "1-3" \h \z \u"#),
        "{msg}"
    );
    assert!(all.contains("CÔNG TY ABC") && all.contains("Lưu hành nội bộ"));
    assert!(xml(&pkg, "word/settings.xml").contains("updateFields"));
    assert!(msg.contains("đề mục"));
    let (pkg, _, msg) = run.apply("cap-nhat-muc-luc", OfficeTask::WordUpdateToc, &with_toc);
    assert!(
        xml(&pkg, "word/document.xml").contains(r#"w:dirty="true""#),
        "{msg}"
    );

    let (pkg, _, _) = run.apply("nd30", OfficeTask::WordNd30Headings, &input);
    let styles = xml(&pkg, "word/styles.xml");
    assert!(styles.contains("<w:caps/>") && styles.contains(r#"w:line="360""#));
    let parsed = pkg.xml("word/styles.xml").unwrap();
    for level in 1..=4 {
        let id = format!("Heading{level}");
        let style = parsed
            .root
            .children_named("style")
            .find(|s| s.attr("w:styleId") == Some(id.as_str()))
            .unwrap_or_else(|| panic!("thiếu {id}"));
        let color = style.child("rPr").unwrap().child("color").unwrap();
        assert_eq!(color.attr("w:val"), Some("000000"));
        assert!(color.attr("w:themeColor").is_none());
        let fonts = style.child("rPr").unwrap().child("rFonts").unwrap();
        assert_eq!(fonts.attr("w:ascii"), Some("Times New Roman"));
        assert!(fonts.attr("w:asciiTheme").is_none());
    }

    let (pkg, _, msg) = run.apply(
        "sua-loi",
        OfficeTask::WordFix(WordFixOptions {
            line_breaks: true,
            whitespace: true,
            split_tables: true,
        }),
        &input,
    );
    let doc = xml(&pkg, "word/document.xml");
    assert!(!doc.contains("<w:br/>") && !doc.contains("  "), "{msg}");

    let (pkg, _, msg) = run.apply(
        "ngoac",
        OfficeTask::WordQuotes(QuoteOptions {
            style: QuoteStyle::Curly,
        }),
        &input,
    );
    let doc = xml(&pkg, "word/document.xml");
    assert!(
        doc.contains("“ngoặc") && doc.contains("”") && !doc.contains("\"ngoặc"),
        "{msg}"
    );

    let (pkg, locked, _) = run.apply(
        "khoa",
        OfficeTask::WordSecurity(SecurityOptions {
            author: "Phòng Hành chính".into(),
            title: "Báo cáo".into(),
            clean_metadata: true,
            protect: ProtectMode::ReadOnly,
            password: "123".into(),
        }),
        &input,
    );
    let settings = xml(&pkg, "word/settings.xml");
    assert!(settings.contains(r#"w:edit="readOnly""#) && settings.contains("w:hash="));
    assert!(xml(&pkg, "docProps/core.xml").contains("Phòng Hành chính"));
    let wrong = process_file(
        &OfficeTask::WordSecurity(SecurityOptions {
            protect: ProtectMode::Unlock,
            password: "sai".into(),
            ..Default::default()
        }),
        &locked,
        OutputMode::NewFile,
    );
    assert!(wrong.is_err());
    let (pkg, _, _) = run.apply(
        "mo-khoa",
        OfficeTask::WordSecurity(SecurityOptions {
            protect: ProtectMode::Unlock,
            password: "123".into(),
            ..Default::default()
        }),
        &locked,
    );
    assert!(!xml(&pkg, "word/settings.xml").contains("documentProtection"));
    let (pkg, _, _) = run.apply(
        "khoa-header",
        OfficeTask::WordSecurity(SecurityOptions {
            protect: ProtectMode::HeaderFooterOnly,
            ..Default::default()
        }),
        &input,
    );
    assert!(xml(&pkg, "word/document.xml").contains(r#"w:edGrp="everyone""#));

    let (pkg, _, _) = run.apply(
        "chu-hoa",
        OfficeTask::ChangeCase(CaseOptions {
            mode: CaseMode::Upper,
        }),
        &input,
    );
    let doc = pkg.xml("word/document.xml").unwrap();
    let texts: String = doc.root.descendants("t").iter().map(|t| t.text()).collect();
    assert!(texts.contains("CHƯƠNG 1"));
    assert!(!texts.chars().any(char::is_lowercase), "{texts}");
}

#[test]
fn word_tools_on_built_document() {
    let run = Run::new("");
    suite(&run, true);
}

#[test]
fn word_tools_on_external_sample() {
    let Ok(path) = std::env::var("WORKBEE_WORD_SAMPLE") else {
        return;
    };
    let run = Run::from(Path::new(&path));
    suite(&run, false);
}

#[test]
fn tcvn3_document_converts_to_unicode_with_upper_font_and_soft_hyphen() {
    let text = "Trường học Việt Nam";
    let tcvn = vn::convert(text, VnEncoding::Unicode, VnEncoding::Tcvn3);
    // Word lưu ký tự U+00AD (chữ "ư" TCVN3) thành <w:softHyphen/>.
    let (before, after) = tcvn.split_once('\u{ad}').expect("có chữ ư");
    let extra = format!(
        r#"<w:p><w:r><w:rPr><w:rFonts w:ascii=".VnTime" w:hAnsi=".VnTime"/></w:rPr><w:t xml:space="preserve">{before}</w:t><w:softHyphen/><w:t xml:space="preserve">{after}</w:t></w:r></w:p><w:p><w:r><w:rPr><w:rFonts w:ascii=".VnTimeH" w:hAnsi=".VnTimeH"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
        vn::convert("cộng hoà", VnEncoding::Unicode, VnEncoding::Tcvn3)
    );
    let run = Run::new(&extra);
    let (pkg, _, msg) = run.apply(
        "doi-ma",
        OfficeTask::ConvertEncoding(EncodingOptions::default()),
        &run.input.clone(),
    );
    let doc = xml(&pkg, "word/document.xml");
    assert!(doc.contains("Trường học Việt Nam"), "{msg}\n{doc}");
    assert!(
        doc.contains("CỘNG HOÀ"),
        "font .VnTimeH phải thành chữ hoa thật"
    );
    assert!(!doc.contains(".VnTime"), "font phải đổi sang Unicode");
    // Chữ Unicode sẵn có (font theme) không bị đổi nhầm.
    assert!(doc.contains("Chương 1. Mở đầu"));
}
