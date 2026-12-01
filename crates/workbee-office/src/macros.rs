//! Gỡ macro VBA khỏi file Office (DOCM/DOTM/XLSM/XLTM/XLAM), như "Office Macro Cleaner" của bản gốc.
//!
//! Bỏ `vbaProject.bin`, `vbaData.xml`, chữ ký VBA, quan hệ tới chúng và template đính kèm (`attachedTemplate`,
//! đường lây phổ biến của macro virus Word), rồi đổi ContentType part chính sang loại không macro.
//! Ribbon tuỳ chỉnh (`customUI`) chỉ bị bỏ khi nó gọi macro (onAction, onLoad...), vì khi đó nút bấm
//! chỉ còn báo lỗi. ActiveX được giữ: tài liệu tham chiếu tới nó, bỏ đi thì Word/Excel báo file hỏng.

use crate::error::Result;
use crate::package::Package;
use crate::task::Outcome;
use crate::xml::Node;

const CT_DOCM: &str = "application/vnd.ms-word.document.macroEnabled.main+xml";
const CT_DOTM: &str = "application/vnd.ms-word.template.macroEnabledTemplate.main+xml";
const CT_XLSM: &str = "application/vnd.ms-excel.sheet.macroEnabled.main+xml";
const CT_XLTM: &str = "application/vnd.ms-excel.template.macroEnabled.main+xml";
const CT_XLAM: &str = "application/vnd.ms-excel.addin.macroEnabled.main+xml";
const CT_DOCX: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const CT_DOTX: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";
const CT_XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
const CT_XLTX: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml";
const CT_VBA: &str = "application/vnd.ms-office.vbaProject";
const CT_PRINTER: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.printerSettings";

/// ContentType không macro và đuôi tương ứng cho một ContentType có macro.
fn macro_free(content_type: &str) -> Option<(&'static str, &'static str)> {
    Some(match content_type {
        CT_DOCM => (CT_DOCX, "docx"),
        CT_DOTM => (CT_DOTX, "dotx"),
        CT_XLSM | CT_XLAM => (CT_XLSX, "xlsx"),
        CT_XLTM => (CT_XLTX, "xltx"),
        _ => return None,
    })
}

fn file_of(part: &str) -> String {
    part.rsplit('/').next().unwrap_or(part).to_ascii_lowercase()
}

/// Part chứa mã VBA hoặc dữ liệu đi kèm VBA.
fn is_vba_part(part: &str) -> bool {
    let name = file_of(part);
    name == "vbaproject.bin" || name == "vbadata.xml" || name.starts_with("vbaprojectsignature")
}

/// Quan hệ chỉ phục vụ macro: dự án VBA, chữ ký VBA, template đính kèm, phím tắt và thanh công cụ gán macro.
fn is_macro_relationship(rel_type: &str) -> bool {
    let t = rel_type.to_ascii_lowercase();
    t.ends_with("/vbaproject")
        || t.ends_with("/wordvbadata")
        || t.contains("vbaprojectsignature")
        || t.ends_with("/attachedtemplate")
        || t.ends_with("/keymapcustomizations")
        || t.ends_with("/attachedtoolbars")
}

/// Gói có mã VBA không (dùng cho bộ quét macro).
pub fn has_macros(pkg: &Package) -> bool {
    pkg.part_names().any(is_vba_part)
}

/// customUI có gọi macro không: có thuộc tính callback (onAction, onLoad, getVisible...).
fn ribbon_calls_macros(xml: &[u8]) -> bool {
    let text = String::from_utf8_lossy(xml);
    [
        "onAction=",
        "onLoad=",
        "onChange=",
        "onShow=",
        "getVisible=",
        "getEnabled=",
        "getLabel=",
        "getPressed=",
        "getContent=",
        "getImage=",
    ]
    .iter()
    .any(|attr| text.contains(attr))
}

pub fn remove_macros(pkg: &mut Package) -> Result<Outcome> {
    let main = pkg.main_part()?;
    let content_type = pkg.content_type(&main)?.unwrap_or_default();
    let conversion = macro_free(&content_type);
    if !has_macros(pkg) && conversion.is_none() {
        return Ok(Outcome::unchanged("Không có mã lệnh tự động."));
    }

    // 1. Bỏ quan hệ macro ở mọi file .rels, nhớ part chúng trỏ tới.
    let mut dropped_targets: Vec<String> = Vec::new();
    let rels_parts: Vec<String> = pkg
        .part_names()
        .filter(|p| p.ends_with(".rels"))
        .map(str::to_string)
        .collect();
    for rels in rels_parts {
        let owner = owner_of_rels(&rels);
        let targets: Vec<(String, String)> = pkg
            .relationships(&owner)?
            .into_iter()
            .filter(|r| !r.external)
            .map(|r| (r.id, r.target))
            .collect();
        let mut doc = pkg.xml(&rels)?;
        let before = doc.root.children.len();
        doc.root.children.retain(|n| match n {
            Node::Element(e) if e.local() == "Relationship" => {
                let ribbon = e
                    .attr("Type")
                    .is_some_and(|t| t.to_ascii_lowercase().ends_with("/ui/extensibility"));
                let macro_rel = e.attr("Type").is_some_and(is_macro_relationship);
                let target = targets
                    .iter()
                    .find(|(id, _)| Some(id.as_str()) == e.attr("Id"))
                    .map(|(_, t)| t.clone());
                // Ribbon tuỳ chỉnh chỉ bị bỏ khi nó gọi macro.
                let drop = macro_rel
                    || (ribbon
                        && target
                            .as_deref()
                            .and_then(|t| pkg.get(t))
                            .is_some_and(ribbon_calls_macros));
                if drop {
                    dropped_targets.extend(target);
                }
                !drop
            }
            _ => true,
        });
        if doc.root.children.len() != before {
            pkg.set_xml(&rels, &doc);
        }
    }
    // Part VBA không có quan hệ trỏ tới (gói lỗi) vẫn phải bỏ.
    dropped_targets.extend(
        pkg.part_names()
            .filter(|p| is_vba_part(p))
            .map(str::to_string),
    );

    // 2. Xoá các part đó và, theo dây chuyền, các part chỉ chúng trỏ tới (ảnh ribbon, attachedToolbars...).
    let mut removed: Vec<String> = Vec::new();
    while let Some(part) = dropped_targets.pop() {
        if !pkg.has(&part) || still_referenced(pkg, &part)? {
            continue;
        }
        let children: Vec<String> = pkg
            .relationships(&part)?
            .into_iter()
            .filter(|r| !r.external)
            .map(|r| r.target)
            .collect();
        pkg.remove(&part);
        pkg.remove(&Package::rels_path(&part));
        pkg.remove_override(&part)?;
        removed.push(part);
        dropped_targets.extend(children);
    }

    // 3. Thẻ template đính kèm trong settings của Word.
    let settings = main
        .rsplit_once('/')
        .map_or("settings.xml".to_string(), |(d, _)| {
            format!("{d}/settings.xml")
        });
    if pkg.has(&settings) {
        pkg.edit_xml(&settings, |doc| {
            doc.root.remove_children(&["attachedTemplate"]);
            Ok(())
        })?;
    }

    // 4. Default "bin" của file macro trỏ vbaProject: bỏ nếu mọi .bin còn lại đã có Override riêng.
    let bins_without_override: Vec<String> = {
        let ct = pkg.xml("[Content_Types].xml")?;
        pkg.part_names()
            .filter(|p| p.to_ascii_lowercase().ends_with(".bin"))
            .filter(|p| {
                let name = format!("/{p}");
                !ct.root.children_named("Override").any(|o| {
                    o.attr("PartName")
                        .is_some_and(|n| n.eq_ignore_ascii_case(&name))
                })
            })
            .map(str::to_string)
            .collect()
    };
    pkg.edit_xml("[Content_Types].xml", |doc| {
        doc.root.children.retain_mut(|n| match n {
            Node::Element(e)
                if e.local() == "Default"
                    && e.attr("Extension")
                        .is_some_and(|x| x.eq_ignore_ascii_case("bin"))
                    && e.attr("ContentType") == Some(CT_VBA) =>
            {
                if bins_without_override.is_empty() {
                    false
                } else {
                    // Chỉ Excel có .bin không Override (printerSettings) trong file thường.
                    e.set_attr("ContentType", CT_PRINTER);
                    true
                }
            }
            _ => true,
        });
        Ok(())
    })?;

    let new_extension = match conversion {
        Some((new_type, ext)) => {
            pkg.set_content_type(&main, new_type)?;
            Some(ext)
        }
        None => None,
    };
    removed.sort();
    let message = match (removed.is_empty(), new_extension) {
        (true, Some(ext)) => format!("Không có mã lệnh tự động; đã đổi sang định dạng .{ext}."),
        (false, Some(ext)) => format!("Đã gỡ mã lệnh tự động ({} phần), lưu dạng .{ext}.", removed.len()),
        (_, None) => format!("Đã gỡ mã lệnh tự động ({} phần).", removed.len()),
    };
    Ok(Outcome::Modified {
        message,
        new_extension,
    })
}

/// Part sở hữu một file .rels (`word/_rels/document.xml.rels` → `word/document.xml`, `_rels/.rels` → gói).
fn owner_of_rels(rels: &str) -> String {
    let (dir, file) = rels.rsplit_once('/').unwrap_or(("", rels));
    let base = dir.strip_suffix("_rels").unwrap_or(dir);
    let name = file.strip_suffix(".rels").unwrap_or(file);
    format!("{base}{name}")
}

/// Còn quan hệ nào (trong mọi .rels) trỏ tới `part` không.
fn still_referenced(pkg: &Package, part: &str) -> Result<bool> {
    let rels_parts: Vec<String> = pkg
        .part_names()
        .filter(|p| p.ends_with(".rels"))
        .map(str::to_string)
        .collect();
    for rels in rels_parts {
        if pkg
            .relationships(&owner_of_rels(&rels))?
            .iter()
            .any(|r| !r.external && r.target == part)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::owner_of_rels;

    #[test]
    fn rels_owner_paths() {
        assert_eq!(owner_of_rels("_rels/.rels"), "");
        assert_eq!(
            owner_of_rels("word/_rels/document.xml.rels"),
            "word/document.xml"
        );
        assert_eq!(
            owner_of_rels("xl/worksheets/_rels/sheet1.xml.rels"),
            "xl/worksheets/sheet1.xml"
        );
    }
}
