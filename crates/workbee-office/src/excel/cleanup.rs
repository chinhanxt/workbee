//! Dọn workbook: Name ẩn, Name lỗi #REF!, style tự tạo thừa
//! (thay `XoaNameAn`, `XoaLoi`, `Xoastyle` của add-in VnTools).

use std::collections::{BTreeSet, HashMap};

use crate::error::Result;
use crate::package::Package;
use crate::task::{ExcelCleanupOptions, Outcome};
use crate::xml::{Element, Node};

use super::sheets::{drop_if_empty, truthy, workbook_part};
use super::styles::{set_count, styles_part};

/// Name do Excel tự quản lý (`_xlnm.Print_Area`, `_xlfn.` của hàm mới...): không bao giờ xoá,
/// xoá `_xlfn.*` làm hỏng công thức dùng hàm mới.
fn is_internal_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("_xl") || lower == "_filterdatabase"
}

pub fn cleanup(pkg: &mut Package, o: &ExcelCleanupOptions) -> Result<Outcome> {
    let mut hidden = 0usize;
    let mut broken = 0usize;
    if o.hidden_names || o.broken_names {
        let wb = workbook_part(pkg)?;
        pkg.edit_xml(&wb, |doc| {
            if let Some(names) = doc.root.child_mut("definedNames") {
                names.children.retain(|node| {
                    let Node::Element(d) = node else {
                        return true;
                    };
                    if d.local() != "definedName" {
                        return true;
                    }
                    let name = d.attr("name").unwrap_or_default();
                    if o.broken_names && d.text().contains("#REF!") && !name.eq_ignore_ascii_case("_xlnm.Print_Area") {
                        broken += 1;
                        return false;
                    }
                    if o.hidden_names && d.attr("hidden").is_some_and(truthy) && !is_internal_name(name) {
                        hidden += 1;
                        return false;
                    }
                    true
                });
            }
            drop_if_empty(&mut doc.root, "definedNames");
            Ok(())
        })?;
    }
    let mut styles_removed = 0usize;
    if o.unused_styles {
        if let Some(part) = styles_part(pkg)? {
            pkg.edit_xml(&part, |doc| {
                styles_removed = remove_unused_styles(&mut doc.root);
                Ok(())
            })?;
        }
    }
    if hidden + broken + styles_removed == 0 {
        return Ok(Outcome::unchanged("File đã sạch: không có tên vùng ẩn, tên vùng bị lỗi hay kiểu định dạng thừa."));
    }
    Ok(Outcome::modified(format!(
        "Đã xoá {hidden} tên vùng ẩn, {broken} tên vùng bị lỗi và {styles_removed} kiểu định dạng thừa."
    )))
}

fn index_attr(e: &Element, key: &str) -> usize {
    e.attr(key).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Xoá style tự tạo (không có `builtinId`) mà không ô nào dùng, rồi dọn các `cellStyleXfs` mồ côi
/// và đánh lại chỉ số `xfId`. Trả số style đã xoá.
pub fn remove_unused_styles(styles: &mut Element) -> usize {
    let used_by_cells: BTreeSet<usize> = styles
        .child("cellXfs")
        .map(|x| x.children_named("xf").map(|xf| index_attr(xf, "xfId")).collect())
        .unwrap_or_default();
    let mut removed = 0usize;
    if let Some(cell_styles) = styles.child_mut("cellStyles") {
        cell_styles.children.retain(|node| {
            let Node::Element(s) = node else {
                return true;
            };
            if s.local() != "cellStyle" || s.attr("builtinId").is_some() {
                return true;
            }
            let xf_id = index_attr(s, "xfId");
            if xf_id == 0 || used_by_cells.contains(&xf_id) {
                return true;
            }
            removed += 1;
            false
        });
        set_count(cell_styles);
    }
    if removed == 0 {
        return 0;
    }
    // cellStyleXfs còn được tham chiếu bởi style còn lại hoặc bởi ô.
    let mut referenced: BTreeSet<usize> = used_by_cells;
    referenced.insert(0);
    if let Some(cell_styles) = styles.child("cellStyles") {
        referenced.extend(cell_styles.children_named("cellStyle").map(|s| index_attr(s, "xfId")));
    }
    let mut remap: HashMap<usize, usize> = HashMap::new();
    if let Some(style_xfs) = styles.child_mut("cellStyleXfs") {
        let mut old = 0usize;
        let mut new = 0usize;
        style_xfs.children.retain(|node| {
            let Node::Element(xf) = node else {
                return true;
            };
            if xf.local() != "xf" {
                return true;
            }
            let keep = referenced.contains(&old);
            if keep {
                remap.insert(old, new);
                new += 1;
            }
            old += 1;
            keep
        });
        set_count(style_xfs);
    }
    let fix = |e: &mut Element| {
        if let Some(target) = e.attr("xfId").and_then(|v| v.parse::<usize>().ok()) {
            e.set_attr("xfId", remap.get(&target).copied().unwrap_or(0).to_string());
        }
    };
    if let Some(xfs) = styles.child_mut("cellXfs") {
        xfs.elements_mut().filter(|e| e.local() == "xf").for_each(&fix);
    }
    if let Some(cell_styles) = styles.child_mut("cellStyles") {
        cell_styles
            .elements_mut()
            .filter(|e| e.local() == "cellStyle")
            .for_each(&fix);
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xf(xf_id: Option<&str>) -> Element {
        let e = Element::new("xf").with_attr("numFmtId", "0");
        match xf_id {
            Some(id) => e.with_attr("xfId", id),
            None => e,
        }
    }

    #[test]
    fn removes_unused_custom_styles_and_reindexes() {
        let mut styles = Element::new("styleSheet")
            .with_child(
                Element::new("cellStyleXfs")
                    .with_attr("count", "4")
                    .with_child(xf(None))
                    .with_child(xf(None))
                    .with_child(xf(None))
                    .with_child(xf(None)),
            )
            .with_child(
                Element::new("cellXfs")
                    .with_attr("count", "2")
                    .with_child(xf(Some("0")))
                    .with_child(xf(Some("3"))),
            )
            .with_child(
                Element::new("cellStyles")
                    .with_attr("count", "4")
                    .with_child(Element::new("cellStyle").with_attr("name", "Normal").with_attr("xfId", "0").with_attr("builtinId", "0"))
                    .with_child(Element::new("cellStyle").with_attr("name", "Rác 1").with_attr("xfId", "1"))
                    .with_child(Element::new("cellStyle").with_attr("name", "Rác 2").with_attr("xfId", "2"))
                    .with_child(Element::new("cellStyle").with_attr("name", "Dùng").with_attr("xfId", "3")),
            );
        assert_eq!(remove_unused_styles(&mut styles), 2);
        let names: Vec<_> = styles
            .child("cellStyles")
            .unwrap()
            .children_named("cellStyle")
            .map(|s| (s.attr("name").unwrap().to_string(), s.attr("xfId").unwrap().to_string()))
            .collect();
        assert_eq!(names, [("Normal".to_string(), "0".to_string()), ("Dùng".to_string(), "1".to_string())]);
        assert_eq!(styles.child("cellStyleXfs").unwrap().attr("count"), Some("2"));
        let cell_xf: Vec<_> = styles
            .child("cellXfs")
            .unwrap()
            .children_named("xf")
            .map(|x| x.attr("xfId").unwrap().to_string())
            .collect();
        assert_eq!(cell_xf, ["0", "1"]);
    }

    #[test]
    fn internal_names_are_kept() {
        assert!(is_internal_name("_xlfn.XLOOKUP"));
        assert!(is_internal_name("_xlnm._FilterDatabase"));
        assert!(!is_internal_name("DuLieuAn"));
    }
}
