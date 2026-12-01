//! Dựng workbook XLSX mới từ dữ liệu (dùng cho Gộp dữ liệu và Gộp sheet).
//!
//! Chữ ghi dạng inlineStr (không cần bảng chuỗi dùng chung); kiểu ô cố định: 0 thường, 1 đậm
//! (tiêu đề), 2 ngày dd/mm/yyyy, 3 ngày đậm.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::{OfficeError, Result};
use crate::xml::{Document, Element, Node};

use super::model::{format_number, make_ref, Value};

/// Một sheet cần ghi.
#[derive(Debug, Clone, Default)]
pub struct NewSheet {
    pub name: String,
    /// Dòng theo thứ tự, mỗi dòng là các ô từ cột A. Có thể đặt dòng bắt đầu khác 1 qua `first_row`.
    pub rows: Vec<Vec<Value>>,
    /// Độ rộng cột (cột → ký tự). Cột không có thì tự ước theo nội dung.
    pub widths: Vec<(u32, f64)>,
    /// Vùng gộp ô (`A1:C1`).
    pub merges: Vec<String>,
    /// Các dòng (đánh số từ 1) in đậm.
    pub bold_rows: Vec<u32>,
    /// Cố định dòng tiêu đề (dòng 1) khi cuộn.
    pub freeze_header: bool,
}

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn xml(root: Element) -> Vec<u8> {
    Document {
        root,
        prolog: Vec::new(),
    }
    .to_bytes()
}

/// Tên sheet hợp lệ cho Excel: bỏ ký tự cấm `: \ / ? * [ ]`, không bắt đầu/kết thúc bằng nháy đơn,
/// tối đa 31 ký tự, không trùng (không phân biệt hoa/thường) với `taken`.
pub fn sheet_name(raw: &str, taken: &[String]) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']') {
                '-'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('\'').trim().to_string();
    let base = if cleaned.is_empty() {
        "Sheet".to_string()
    } else {
        cleaned
    };
    let fits = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    let mut candidate = fits(&base, 31);
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&candidate)) {
        let suffix = format!(" ({n})");
        candidate = format!("{}{suffix}", fits(&base, 31 - suffix.chars().count()));
        n += 1;
    }
    candidate
}

fn estimated_width(rows: &[Vec<Value>], col: usize) -> f64 {
    let longest = rows
        .iter()
        .filter_map(|r| r.get(col))
        .map(|v| match v {
            Value::Date(_) => 10,
            other => other.display(false).chars().count(),
        })
        .max()
        .unwrap_or(0);
    (longest as f64 + 2.0).clamp(8.0, 60.0)
}

fn sheet_xml(sheet: &NewSheet) -> Vec<u8> {
    let max_cols = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut root = Element::new("worksheet")
        .with_attr("xmlns", NS)
        .with_attr("xmlns:r", NS_R);
    let last = if max_cols == 0 || sheet.rows.is_empty() {
        "A1".to_string()
    } else {
        format!("A1:{}", make_ref(max_cols as u32, sheet.rows.len() as u32))
    };
    root = root.with_child(Element::new("dimension").with_attr("ref", last));
    let mut view = Element::new("sheetView").with_attr("workbookViewId", "0");
    if sheet.freeze_header && sheet.rows.len() > 1 {
        view = view.with_child(
            Element::new("pane")
                .with_attr("ySplit", "1")
                .with_attr("topLeftCell", "A2")
                .with_attr("activePane", "bottomLeft")
                .with_attr("state", "frozen"),
        );
    }
    root = root.with_child(Element::new("sheetViews").with_child(view));
    root = root.with_child(Element::new("sheetFormatPr").with_attr("defaultRowHeight", "15"));
    if max_cols > 0 {
        let mut cols = Element::new("cols");
        for c in 0..max_cols {
            let col = c as u32 + 1;
            let width = sheet
                .widths
                .iter()
                .find(|(n, _)| *n == col)
                .map(|(_, w)| *w)
                .unwrap_or_else(|| estimated_width(&sheet.rows, c));
            cols = cols.with_child(
                Element::new("col")
                    .with_attr("min", col.to_string())
                    .with_attr("max", col.to_string())
                    .with_attr("width", crate::excel::num(width))
                    .with_attr("customWidth", "1"),
            );
        }
        root = root.with_child(cols);
    }
    let mut data = Element::new("sheetData");
    for (i, values) in sheet.rows.iter().enumerate() {
        let r = i as u32 + 1;
        let bold = sheet.bold_rows.contains(&r);
        let mut row = Element::new("row").with_attr("r", r.to_string());
        for (j, value) in values.iter().enumerate() {
            let reference = make_ref(j as u32 + 1, r);
            let style = match (value, bold) {
                (Value::Date(_), true) => 3,
                (Value::Date(_), false) => 2,
                (_, true) => 1,
                _ => 0,
            };
            let mut cell = Element::new("c").with_attr("r", reference);
            if style != 0 {
                cell.set_attr("s", style.to_string());
            }
            match value {
                Value::Empty => {
                    if style == 0 {
                        continue;
                    }
                }
                Value::Number(n) | Value::Date(n) => {
                    cell.children.push(Node::Element(
                        Element::new("v").with_text(format_number(*n)),
                    ));
                }
                Value::Bool(b) => {
                    cell.set_attr("t", "b");
                    cell.children
                        .push(Node::Element(Element::new("v").with_text(if *b {
                            "1"
                        } else {
                            "0"
                        })));
                }
                Value::Error(e) => {
                    cell.set_attr("t", "e");
                    cell.children
                        .push(Node::Element(Element::new("v").with_text(e.clone())));
                }
                Value::Text(t) => {
                    cell.set_attr("t", "inlineStr");
                    cell.children.push(Node::Element(
                        Element::new("is").with_child(
                            Element::new("t")
                                .with_attr("xml:space", "preserve")
                                .with_text(t.clone()),
                        ),
                    ));
                }
            }
            row.children.push(Node::Element(cell));
        }
        data.children.push(Node::Element(row));
    }
    root = root.with_child(data);
    if !sheet.merges.is_empty() {
        let mut merges =
            Element::new("mergeCells").with_attr("count", sheet.merges.len().to_string());
        for m in &sheet.merges {
            merges = merges.with_child(Element::new("mergeCell").with_attr("ref", m.clone()));
        }
        root = root.with_child(merges);
    }
    root = root.with_child(
        Element::new("pageMargins")
            .with_attr("left", "0.7")
            .with_attr("right", "0.7")
            .with_attr("top", "0.75")
            .with_attr("bottom", "0.75")
            .with_attr("header", "0.3")
            .with_attr("footer", "0.3"),
    );
    xml(root)
}

fn styles_xml() -> Vec<u8> {
    let font = |bold: bool| {
        let mut f = Element::new("font");
        if bold {
            f = f.with_child(Element::new("b"));
        }
        f.with_child(Element::new("sz").with_attr("val", "12"))
            .with_child(Element::new("name").with_attr("val", "Times New Roman"))
            .with_child(Element::new("family").with_attr("val", "1"))
    };
    let xf = |numfmt: &str, font: &str| {
        let mut x = Element::new("xf")
            .with_attr("numFmtId", numfmt)
            .with_attr("fontId", font)
            .with_attr("fillId", "0")
            .with_attr("borderId", "0")
            .with_attr("xfId", "0");
        if numfmt != "0" {
            x.set_attr("applyNumberFormat", "1");
        }
        if font != "0" {
            x.set_attr("applyFont", "1");
        }
        x
    };
    let root = Element::new("styleSheet")
        .with_attr("xmlns", NS)
        .with_child(
            Element::new("numFmts").with_attr("count", "1").with_child(
                Element::new("numFmt")
                    .with_attr("numFmtId", "164")
                    .with_attr("formatCode", "dd/mm/yyyy"),
            ),
        )
        .with_child(
            Element::new("fonts")
                .with_attr("count", "2")
                .with_child(font(false))
                .with_child(font(true)),
        )
        .with_child(
            Element::new("fills")
                .with_attr("count", "2")
                .with_child(
                    Element::new("fill")
                        .with_child(Element::new("patternFill").with_attr("patternType", "none")),
                )
                .with_child(
                    Element::new("fill").with_child(
                        Element::new("patternFill").with_attr("patternType", "gray125"),
                    ),
                ),
        )
        .with_child(
            Element::new("borders").with_attr("count", "1").with_child(
                Element::new("border")
                    .with_child(Element::new("left"))
                    .with_child(Element::new("right"))
                    .with_child(Element::new("top"))
                    .with_child(Element::new("bottom"))
                    .with_child(Element::new("diagonal")),
            ),
        )
        .with_child(
            Element::new("cellStyleXfs")
                .with_attr("count", "1")
                .with_child(
                    Element::new("xf")
                        .with_attr("numFmtId", "0")
                        .with_attr("fontId", "0")
                        .with_attr("fillId", "0")
                        .with_attr("borderId", "0"),
                ),
        )
        .with_child(
            Element::new("cellXfs")
                .with_attr("count", "4")
                .with_child(xf("0", "0"))
                .with_child(xf("0", "1"))
                .with_child(xf("164", "0"))
                .with_child(xf("164", "1")),
        )
        .with_child(
            Element::new("cellStyles")
                .with_attr("count", "1")
                .with_child(
                    Element::new("cellStyle")
                        .with_attr("name", "Normal")
                        .with_attr("xfId", "0")
                        .with_attr("builtinId", "0"),
                ),
        );
    xml(root)
}

/// Ghi workbook mới ra bytes XLSX.
pub fn build_workbook(sheets: &[NewSheet]) -> Result<Vec<u8>> {
    if sheets.is_empty() {
        return Err(OfficeError::Invalid("Không có dữ liệu nào để ghi.".into()));
    }
    let mut types = Element::new("Types")
        .with_attr(
            "xmlns",
            "http://schemas.openxmlformats.org/package/2006/content-types",
        )
        .with_child(
            Element::new("Default")
                .with_attr("Extension", "rels")
                .with_attr(
                    "ContentType",
                    "application/vnd.openxmlformats-package.relationships+xml",
                ),
        )
        .with_child(
            Element::new("Default")
                .with_attr("Extension", "xml")
                .with_attr("ContentType", "application/xml"),
        )
        .with_child(
            Element::new("Override")
                .with_attr("PartName", "/xl/workbook.xml")
                .with_attr(
                    "ContentType",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
                ),
        )
        .with_child(
            Element::new("Override")
                .with_attr("PartName", "/xl/styles.xml")
                .with_attr(
                    "ContentType",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml",
                ),
        );
    let mut wb_rels = Element::new("Relationships").with_attr(
        "xmlns",
        "http://schemas.openxmlformats.org/package/2006/relationships",
    );
    let mut wb_sheets = Element::new("sheets");
    let mut taken: Vec<String> = Vec::new();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, sheet) in sheets.iter().enumerate() {
        let n = i + 1;
        let name = sheet_name(&sheet.name, &taken);
        taken.push(name.clone());
        types = types.with_child(
            Element::new("Override")
                .with_attr("PartName", format!("/xl/worksheets/sheet{n}.xml"))
                .with_attr(
                    "ContentType",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml",
                ),
        );
        wb_rels = wb_rels.with_child(
            Element::new("Relationship")
                .with_attr("Id", format!("rId{n}"))
                .with_attr(
                    "Type",
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet",
                )
                .with_attr("Target", format!("worksheets/sheet{n}.xml")),
        );
        wb_sheets = wb_sheets.with_child(
            Element::new("sheet")
                .with_attr("name", name)
                .with_attr("sheetId", n.to_string())
                .with_attr("r:id", format!("rId{n}")),
        );
        files.push((format!("xl/worksheets/sheet{n}.xml"), sheet_xml(sheet)));
    }
    wb_rels = wb_rels.with_child(
        Element::new("Relationship")
            .with_attr("Id", format!("rId{}", sheets.len() + 1))
            .with_attr(
                "Type",
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles",
            )
            .with_attr("Target", "styles.xml"),
    );
    let workbook = Element::new("workbook")
        .with_attr("xmlns", NS)
        .with_attr("xmlns:r", NS_R)
        .with_child(
            Element::new("bookViews")
                .with_child(Element::new("workbookView").with_attr("activeTab", "0")),
        )
        .with_child(wb_sheets);
    let root_rels = Element::new("Relationships")
        .with_attr(
            "xmlns",
            "http://schemas.openxmlformats.org/package/2006/relationships",
        )
        .with_child(
            Element::new("Relationship")
                .with_attr("Id", "rId1")
                .with_attr("Type", crate::package::REL_OFFICE_DOC)
                .with_attr("Target", "xl/workbook.xml"),
        );

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut put = |name: &str, data: &[u8]| -> Result<()> {
        zip.start_file(name, options)
            .map_err(|e| OfficeError::Invalid(format!("Không ghi được ZIP: {e}")))?;
        zip.write_all(data)
            .map_err(|e| OfficeError::Invalid(format!("Không ghi được ZIP: {e}")))
    };
    put("[Content_Types].xml", &xml(types))?;
    put("_rels/.rels", &xml(root_rels))?;
    put("xl/workbook.xml", &xml(workbook))?;
    put("xl/_rels/workbook.xml.rels", &xml(wb_rels))?;
    put("xl/styles.xml", &styles_xml())?;
    for (name, data) in &files {
        put(name, data)?;
    }
    let cursor = zip
        .finish()
        .map_err(|e| OfficeError::Invalid(format!("Không ghi được ZIP: {e}")))?;
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::excel_tools::model::Book;
    use crate::package::Package;

    #[test]
    fn sheet_names_are_valid_and_unique() {
        let taken = vec!["Data".to_string()];
        assert_eq!(sheet_name("data", &taken), "data (2)");
        assert_eq!(sheet_name("a/b:c", &[]), "a-b-c");
        assert_eq!(sheet_name(&"x".repeat(40), &[]).chars().count(), 31);
        assert_eq!(sheet_name("", &[]), "Sheet");
    }

    #[test]
    fn built_workbook_reads_back_with_types() {
        let sheet = NewSheet {
            name: "Tổng hợp".into(),
            rows: vec![
                vec![
                    Value::Text("Họ tên".into()),
                    Value::Text("Ngày".into()),
                    Value::Text("Số".into()),
                ],
                vec![
                    Value::Text("An".into()),
                    Value::Date(45_626.0),
                    Value::Number(1.5),
                ],
            ],
            bold_rows: vec![1],
            freeze_header: true,
            ..NewSheet::default()
        };
        let bytes = build_workbook(&[sheet]).unwrap();
        let pkg = Package::from_bytes(&bytes, std::path::Path::new("t.xlsx")).unwrap();
        let book = Book::from_package(pkg).unwrap();
        let grid = book.grid(&book.sheets[0]).unwrap();
        assert_eq!(book.sheets[0].name, "Tổng hợp");
        assert_eq!(grid.get(2, 2), &Value::Date(45_626.0));
        assert_eq!(grid.get(2, 3), &Value::Number(1.5));
        assert_eq!(grid.get(1, 1), &Value::Text("Họ tên".into()));
    }
}
