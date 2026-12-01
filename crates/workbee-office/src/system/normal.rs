//! Đặt mặc định cho văn bản mới của Word bằng cách sửa Normal.dotm (bản gốc: TLW__UPDATENORMALTEMPLATEEX).

use std::io::{Cursor, Write};
use std::path::Path;

use super::{Host, SystemItem, SystemReport, TemplateApplier};
use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{Outcome, WordFormatOptions};

pub fn set_normal_template(
    host: &Host,
    options: &WordFormatOptions,
    apply: &TemplateApplier,
) -> Result<SystemReport> {
    let path = host.normal_template().ok_or(OfficeError::Unsupported(
        "Windows hoặc macOS có Microsoft Word",
    ))?;
    if host.word_running() {
        return Err(OfficeError::Invalid(
            "Word đang mở. Hãy đóng hết cửa sổ Word rồi bấm lại (Word ghi đè mẫu mặc định khi thoát).".into(),
        ));
    }
    let existed = path.exists();
    let mut pkg = if existed {
        Package::open(&path)?
    } else {
        Package::from_bytes(&minimal_normal_dotm()?, &path)?
    };
    let outcome = apply(&mut pkg, options)?;
    let detail = match outcome {
        Outcome::Modified { message, .. } | Outcome::Unchanged { message } => message,
    };
    let mut items = Vec::new();
    if existed {
        let backup = path.with_extension("dotm.bak");
        std::fs::copy(&path, &backup).map_err(|e| OfficeError::io(&path, e))?;
        items.push(SystemItem::new(
            "Bản cũ của mẫu mặc định",
            "Đã sao lưu",
            Some(backup),
        ));
    } else if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| OfficeError::io(parent, e))?;
    }
    pkg.save_to(&path)?;
    items.insert(
        0,
        SystemItem::new(
            "Mẫu mặc định của Word",
            if existed {
                "Đã cập nhật"
            } else {
                "Đã tạo mới"
            },
            Some(path.clone()),
        ),
    );
    Ok(SystemReport {
        message: format!(
            "Văn bản Word mới sẽ dùng {} {} pt. {detail}",
            options.font, options.font_size
        ),
        items,
    })
}

/// Normal.dotm tối thiểu, hợp lệ, khi máy chưa có (Word chưa chạy lần nào): một section A4 trống,
/// style Normal và mặc định tài liệu. Word mở được và giữ nguyên các thiết lập này.
pub fn minimal_normal_dotm() -> Result<Vec<u8>> {
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let parts: [(&str, String); 6] = [
        (
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.ms-word.template.macroEnabledTemplate.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#
                .to_string(),
        ),
        (
            "_rels/.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#
                .to_string(),
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#
                .to_string(),
        ),
        (
            "word/document.xml",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W}" xmlns:r="{R}"><w:body><w:p/><w:sectPr><w:pgSz w:w="11906" w:h="16838" w:code="9"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1701" w:header="709" w:footer="709" w:gutter="0"/></w:sectPr></w:body></w:document>"#
            ),
        ),
        (
            "word/styles.xml",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:eastAsia="Times New Roman" w:cs="Times New Roman"/><w:sz w:val="28"/><w:szCs w:val="28"/><w:lang w:val="vi-VN" w:eastAsia="en-US" w:bidi="ar-SA"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style></w:styles>"#
            ),
        ),
        (
            "word/settings.xml",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{W}"><w:defaultTabStop w:val="720"/><w:characterSpacingControl w:val="doNotCompress"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#
            ),
        ),
    ];
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in parts {
        zip.start_file(name, options)
            .map_err(|e| OfficeError::Invalid(format!("Không tạo được mẫu mặc định của Word: {e}")))?;
        zip.write_all(body.as_bytes())
            .map_err(|e| OfficeError::io(Path::new(name), e))?;
    }
    Ok(zip
        .finish()
        .map_err(|e| OfficeError::Invalid(format!("Không tạo được mẫu mặc định của Word: {e}")))?
        .into_inner())
}
