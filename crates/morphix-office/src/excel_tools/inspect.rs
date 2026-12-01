//! `xl_inspect`: xem nhanh cấu trúc file Excel (sheet, cột, tiêu đề, giá trị mẫu) để chọn cột.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::Result;

use super::model::{col_letters, Book};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectArgs {
    pub path: PathBuf,
    /// Dòng tiêu đề (0 = không có tiêu đề).
    #[serde(default = "super::one")]
    pub header_row: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ColumnInfo {
    pub letter: String,
    pub header: String,
    /// Tối đa 3 giá trị đầu tiên dưới tiêu đề, dạng chữ hiển thị.
    pub sample: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SheetSummary {
    pub name: String,
    /// `visible`, `hidden` hoặc `veryHidden`.
    pub state: String,
    pub hidden: bool,
    /// Dòng cuối có dữ liệu.
    pub rows: u32,
    pub columns: Vec<ColumnInfo>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InspectResult {
    pub sheets: Vec<SheetSummary>,
}

pub fn inspect(args: InspectArgs) -> Result<InspectResult> {
    let book = Book::open(&args.path)?;
    let wb = book.pkg.xml(&crate::excel::workbook_part(&book.pkg)?)?;
    let states: Vec<(String, String)> = wb
        .root
        .child("sheets")
        .map(|s| {
            s.children_named("sheet")
                .map(|e| {
                    (
                        e.attr("name").unwrap_or_default().to_string(),
                        e.attr("state").unwrap_or("visible").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let mut sheets = Vec::new();
    for info in &book.sheets {
        let grid = book.grid(info)?;
        let state = states
            .iter()
            .find(|(n, _)| *n == info.name)
            .map_or("visible".to_string(), |(_, s)| s.clone());
        let first_data = args.header_row + 1;
        let columns = (1..=grid.max_col)
            .map(|col| ColumnInfo {
                letter: col_letters(col),
                header: if args.header_row > 0 {
                    grid.get(args.header_row, col).display(book.date1904)
                } else {
                    String::new()
                },
                sample: (first_data..=grid.max_row)
                    .map(|r| grid.get(r, col))
                    .filter(|v| !v.is_empty())
                    .take(3)
                    .map(|v| v.display(book.date1904))
                    .collect(),
            })
            .collect();
        sheets.push(SheetSummary {
            name: info.name.clone(),
            hidden: state != "visible",
            state,
            rows: grid.max_row,
            columns,
        });
    }
    Ok(InspectResult { sheets })
}
