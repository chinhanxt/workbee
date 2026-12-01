//! Công cụ Excel nâng cao chạy qua `tools::run_tool` đúng như giao diện gọi, trên file thật ghi ra đĩa.

use std::path::{Path, PathBuf};

use workbee_office::excel_tools::model::{Book, Value};
use workbee_office::excel_tools::writer::{build_workbook, NewSheet};
use workbee_office::package::Package;
use workbee_office::tools::{run_tool, ToolContext};
use workbee_office::xml::{Element, Node};
use serde_json::{json, Value as Json};

fn tool(name: &str, args: Json) -> Result<Json, String> {
    let mut progress = |_: usize, _: usize| {};
    let cancelled = || false;
    let mut ctx = ToolContext {
        log: None,
        item: None,
        progress: &mut progress,
        cancelled: &cancelled,
    };
    run_tool(name, args, &mut ctx).map_err(|e| e.to_string())
}

fn t(s: &str) -> Value {
    Value::Text(s.into())
}

fn people() -> NewSheet {
    NewSheet {
        name: "Nhân sự".into(),
        rows: vec![
            vec![t("STT"), t("Họ và tên"), t("Ngày sinh"), t("Lương")],
            vec![
                Value::Number(1.0),
                t("  nguyễn   văn AN "),
                Value::Date(32_874.0),
                Value::Number(5_000_000.0),
            ],
            vec![],
            vec![
                Value::Number(2.0),
                t("trần thị bích ngọc"),
                t("15/08/1995"),
                Value::Number(7_250_000.0),
            ],
        ],
        merges: vec!["F1:G1".into()],
        bold_rows: vec![1],
        ..NewSheet::default()
    }
}

fn write(dir: &Path, name: &str, sheets: &[NewSheet]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, build_workbook(sheets).unwrap()).unwrap();
    path
}

/// Thêm Name vùng in lặp tiêu đề cho sheet đầu.
fn add_print_titles(path: &Path) {
    let mut pkg = Package::open(path).unwrap();
    pkg.edit_xml("xl/workbook.xml", |doc| {
        doc.root.children.push(Node::Element(
            Element::new("definedNames").with_child(
                Element::new("definedName")
                    .with_attr("name", "_xlnm.Print_Area")
                    .with_attr("localSheetId", "0")
                    .with_text("'Nhân sự'!$A$1:$D$4"),
            ),
        ));
        Ok(())
    })
    .unwrap();
    pkg.save_to(path).unwrap();
}

#[test]
fn split_name_inserts_three_columns_and_shifts_merges_and_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "ns.xlsx", &[people()]);
    add_print_titles(&path);
    let r = tool(
        "xl_column",
        json!({"path": path, "column": "B", "op": "split_name", "output": "overwrite"}),
    )
    .unwrap();
    assert!(r["warnings"].as_array().unwrap().is_empty(), "{r}");
    let book = Book::open(&path).unwrap();
    let grid = book.grid(&book.sheets[0]).unwrap();
    assert_eq!(grid.get(1, 3), &t("Họ"));
    assert_eq!(grid.get(1, 5), &t("Tên"));
    assert_eq!(grid.get(2, 3), &t("nguyễn"));
    assert_eq!(grid.get(2, 4), &t("văn"));
    assert_eq!(grid.get(4, 5), &t("ngọc"));
    // Cột cũ dịch sang phải 3 cột.
    assert_eq!(grid.get(2, 6), &Value::Date(32_874.0));
    let sheet = book.pkg.xml(&book.sheets[0].part).unwrap();
    assert_eq!(
        sheet
            .root
            .child("mergeCells")
            .unwrap()
            .children_named("mergeCell")
            .next()
            .unwrap()
            .attr("ref"),
        Some("I1:J1")
    );
    let wb = book.pkg.xml("xl/workbook.xml").unwrap();
    assert_eq!(
        wb.root.child("definedNames").unwrap().text(),
        "'Nhân sự'!$A$1:$G$4"
    );
}

#[test]
fn proper_name_age_and_number_words() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "ns.xlsx", &[people()]);
    tool(
        "xl_column",
        json!({"path": path, "column": "B", "op": "proper_name", "output": "overwrite"}),
    )
    .unwrap();
    tool("xl_column", json!({"path": path, "column": "C", "op": "age", "options": {"at": "01/12/2026"}, "output": "overwrite"})).unwrap();
    tool("xl_column", json!({"path": path, "column": "E", "op": "number_words", "options": {"currency": true}, "output": "overwrite"})).unwrap();
    let book = Book::open(&path).unwrap();
    let grid = book.grid(&book.sheets[0]).unwrap();
    assert_eq!(grid.get(2, 2), &t("Nguyễn Văn An"));
    assert_eq!(grid.get(4, 2), &t("Trần Thị Bích Ngọc"));
    assert_eq!(grid.get(1, 4), &t("Tuổi"));
    assert_eq!(grid.get(2, 4), &Value::Number(36.0));
    assert_eq!(grid.get(4, 4), &Value::Number(31.0));
    assert_eq!(grid.get(2, 6), &t("Năm triệu đồng"));
}

#[test]
fn remove_empty_rows_and_refuse_with_cross_sheet_formulas() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "ns.xlsx", &[people()]);
    let r = tool(
        "xl_column",
        json!({"path": path, "op": "remove_empty_rows", "output": "overwrite"}),
    )
    .unwrap();
    assert!(r["message"].as_str().unwrap().contains("1 dòng"), "{r}");
    let book = Book::open(&path).unwrap();
    let grid = book.grid(&book.sheets[0]).unwrap();
    assert_eq!(grid.max_row, 3);
    assert_eq!(grid.get(3, 1), &Value::Number(2.0));

    // Sheet khác có công thức trỏ tới sheet này: từ chối, không đoán.
    let other = NewSheet {
        name: "Tổng".into(),
        rows: vec![vec![t("x")]],
        ..NewSheet::default()
    };
    let path2 = write(dir.path(), "ns2.xlsx", &[people(), other]);
    let mut pkg = Package::open(&path2).unwrap();
    pkg.edit_xml("xl/worksheets/sheet2.xml", |doc| {
        let data = doc.root.child_mut("sheetData").unwrap();
        let row = data.child_mut("row").unwrap();
        row.children.push(Node::Element(
            Element::new("c")
                .with_attr("r", "B1")
                .with_child(Element::new("f").with_text("SUM('Nhân sự'!D2:D9)")),
        ));
        Ok(())
    })
    .unwrap();
    pkg.save_to(&path2).unwrap();
    let err = tool(
        "xl_column",
        json!({"path": path2, "op": "remove_empty_rows"}),
    )
    .unwrap_err();
    assert!(err.contains("Tổng"), "{err}");
    // Chèn cột thì ghi sang cột trống bên phải và báo rõ.
    let r = tool(
        "xl_column",
        json!({"path": path2, "column": "B", "op": "split_name"}),
    )
    .unwrap();
    assert!(
        r["warnings"][0].as_str().unwrap().contains("cột trống"),
        "{r}"
    );
}

#[test]
fn duplicates_are_painted_and_listed() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = NewSheet {
        name: "DS".into(),
        rows: vec![
            vec![t("CCCD")],
            vec![t("0790 9000 1234")],
            vec![t("001199000111")],
            vec![t("079090001234")],
        ],
        ..NewSheet::default()
    };
    let path = write(dir.path(), "dup.xlsx", &[sheet]);
    let r = tool(
        "xl_column",
        json!({"path": path, "column": "A", "op": "duplicates", "output": "overwrite"}),
    )
    .unwrap();
    assert_eq!(r["duplicates"][0]["rows"], json!([2, 4]));
    let pkg = Package::open(&path).unwrap();
    let styles = pkg.xml("xl/styles.xml").unwrap();
    let fills = styles.root.child("fills").unwrap();
    assert_eq!(fills.attr("count"), Some("3"));
}

#[test]
fn stack_combine_split_and_unhide() {
    let dir = tempfile::tempdir().unwrap();
    let a = write(dir.path(), "a.xlsx", &[people()]);
    let mut other = people();
    other.rows[0].swap(2, 3);
    for row in other.rows.iter_mut().skip(1) {
        if row.len() == 4 {
            row.swap(2, 3);
        }
    }
    let b = write(
        dir.path(),
        "b.xlsx",
        &[
            other,
            NewSheet {
                name: "Phụ lục".into(),
                rows: vec![vec![t("pl")]],
                ..NewSheet::default()
            },
        ],
    );

    let out = dir.path().join("gop.xlsx");
    let r = tool("xl_stack", json!({"paths": [a, b], "out": out})).unwrap();
    assert_eq!(r["rows"], json!(4));
    let book = Book::open(&out).unwrap();
    let grid = book.grid(&book.sheets[0]).unwrap();
    assert_eq!(grid.get(1, 5), &t("Nguồn"));
    // File b đảo cột Ngày sinh/Lương nhưng vẫn khớp theo tiêu đề.
    assert_eq!(grid.get(4, 3), &Value::Date(32_874.0));
    assert_eq!(grid.get(4, 5), &t("b.xlsx"));

    let out2 = dir.path().join("sheets.xlsx");
    let r = tool("xl_combine_sheets", json!({"paths": [a, b], "out": out2})).unwrap();
    assert_eq!(r["sheets"], json!(["a-Nhân sự", "b-Nhân sự", "b-Phụ lục"]));

    let split_dir = dir.path().join("tach");
    let r = tool("xl_split_sheets", json!({"path": b, "outDir": split_dir})).unwrap();
    let outputs = r["outputs"].as_array().unwrap();
    assert_eq!(outputs.len(), 2);
    for o in outputs {
        let book = Book::open(Path::new(o["path"].as_str().unwrap())).unwrap();
        assert_eq!(book.sheets.len(), 1);
        assert_eq!(book.sheets[0].name, o["sheet"].as_str().unwrap());
    }

    let mut pkg = Package::open(&b).unwrap();
    pkg.edit_xml("xl/workbook.xml", |doc| {
        let sheets = doc.root.child_mut("sheets").unwrap();
        sheets
            .elements_mut()
            .nth(1)
            .unwrap()
            .set_attr("state", "veryHidden");
        Ok(())
    })
    .unwrap();
    pkg.save_to(&b).unwrap();
    let r = tool("xl_unhide", json!({"paths": [b], "output": "overwrite"})).unwrap();
    assert_eq!(r["files"][0]["sheets"], json!(["Phụ lục"]));
    let wb = Package::open(&b).unwrap().xml("xl/workbook.xml").unwrap();
    assert!(wb
        .root
        .child("sheets")
        .unwrap()
        .children_named("sheet")
        .all(|s| s.attr("state").is_none()));
}

#[test]
fn unknown_tool_and_bad_args_report_clearly() {
    assert!(tool("xl_khong_co", json!({}))
        .unwrap_err()
        .contains("Không có công cụ"));
    assert!(tool("xl_column", json!({"op": "split_name"}))
        .unwrap_err()
        .contains("xl_column"));
}
