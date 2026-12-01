//! Gộp / tách workbook và hiện sheet ẩn:
//! `xl_stack` (gộp dữ liệu nhiều file cùng cấu trúc), `xl_combine_sheets` (mỗi sheet thành một sheet
//! của file mới), `xl_split_sheets` (mỗi sheet ra một file), `xl_unhide`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::excel::{truthy, workbook_part};
use crate::package::Package;
use crate::task::OutputMode;
use crate::tools::ToolContext;
use crate::xml::{Element, Node};

use super::model::{formula_mentions_sheet, Book, Grid, Value};
use super::writer::{build_workbook, sheet_name, NewSheet};

fn yes() -> bool {
    true
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Đường ra mặc định: cạnh file đầu tiên.
fn default_out(paths: &[PathBuf], name: &str) -> PathBuf {
    let dir = paths
        .first()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_default();
    super::free_path(&dir.join(name))
}

fn write_new(path: &Path, sheets: &[NewSheet]) -> Result<PathBuf> {
    let bytes = build_workbook(sheets)?;
    let target = if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
    {
        path.to_path_buf()
    } else {
        path.with_extension("xlsx")
    };
    crate::output::atomic_write(&target, &bytes)?;
    Ok(target)
}

fn normalize_header(h: &str) -> String {
    crate::vn::clean_spaces(h).to_lowercase()
}

// ------------------------------------------------------------------ xl_stack

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackArgs {
    pub paths: Vec<PathBuf>,
    /// Tên sheet lấy dữ liệu; trống hoặc `first` = sheet đầu của mỗi file.
    #[serde(default)]
    pub sheet: String,
    #[serde(default = "super::one")]
    pub header_row: u32,
    /// Thêm cột "Nguồn" ghi tên file.
    #[serde(default = "yes")]
    pub add_source_column: bool,
    /// File kết quả; trống = `Gop-du-lieu.xlsx` cạnh file đầu.
    #[serde(default)]
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StackResult {
    pub output: PathBuf,
    pub files: usize,
    pub rows: usize,
    pub columns: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn stack(args: StackArgs, ctx: &mut ToolContext<'_>) -> Result<StackResult> {
    if args.paths.len() < 2 {
        return Err(OfficeError::Invalid(
            "Chọn ít nhất hai file Excel để gộp.".into(),
        ));
    }
    let mut headers: Vec<String> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<Value>> = Vec::new();
    let mut sources: Vec<String> = Vec::new();
    let mut warnings = Vec::new();
    let mut files = 0usize;
    let total = args.paths.len();
    for (i, path) in args.paths.iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        (ctx.progress)(i, total);
        let name = file_name(path);
        let book = match Book::open(path) {
            Ok(b) => b,
            Err(e) => {
                warnings.push(format!("{name}: bỏ qua ({e})"));
                continue;
            }
        };
        let sheet = match book.sheet(&args.sheet) {
            Ok(s) => s,
            Err(e) => {
                warnings.push(format!("{name}: bỏ qua ({e})"));
                continue;
            }
        };
        let grid = book.grid(&sheet)?;
        // Cột của file này → vị trí trong bảng gộp.
        let mut mapping: Vec<usize> = Vec::new();
        if args.header_row > 0 {
            let mut missing: Vec<String> = keys.clone();
            for col in 1..=grid.max_col {
                let shown = grid.get(args.header_row, col).display(book.date1904);
                let key = normalize_header(&shown);
                let label = if shown.trim().is_empty() {
                    format!("Cột {}", super::model::col_letters(col))
                } else {
                    shown.trim().to_string()
                };
                let key = if key.is_empty() {
                    format!("#{col}")
                } else {
                    key
                };
                match keys.iter().position(|k| *k == key) {
                    Some(pos) => {
                        missing.retain(|k| *k != key);
                        mapping.push(pos);
                    }
                    None => {
                        if files > 0 {
                            warnings.push(format!("{name}: có cột lạ \"{label}\" (thêm vào cuối)"));
                        }
                        keys.push(key);
                        headers.push(label);
                        mapping.push(keys.len() - 1);
                    }
                }
            }
            if files > 0 && !missing.is_empty() {
                let names: Vec<String> = missing
                    .iter()
                    .filter_map(|k| keys.iter().position(|x| x == k).map(|p| headers[p].clone()))
                    .collect();
                warnings.push(format!("{name}: thiếu cột {}", names.join(", ")));
            }
        } else {
            for col in 1..=grid.max_col {
                if col as usize > headers.len() {
                    headers.push(format!("Cột {}", super::model::col_letters(col)));
                    keys.push(format!("#{col}"));
                }
                mapping.push(col as usize - 1);
            }
        }
        for r in (args.header_row + 1)..=grid.max_row {
            let Some(cells) = grid.cells.get(&r) else {
                continue;
            };
            let mut row = vec![Value::Empty; headers.len()];
            for (&col, value) in cells {
                if let Some(&pos) = mapping.get(col as usize - 1) {
                    if pos >= row.len() {
                        row.resize(pos + 1, Value::Empty);
                    }
                    row[pos] = value.clone();
                }
            }
            rows.push(row);
            sources.push(name.clone());
        }
        files += 1;
    }
    (ctx.progress)(total, total);
    if files == 0 {
        return Err(OfficeError::Invalid(format!(
            "Không đọc được file nào: {}",
            warnings.join("; ")
        )));
    }
    let width = headers.len();
    let mut out_rows = Vec::with_capacity(rows.len() + 1);
    let mut header_row: Vec<Value> = headers.iter().cloned().map(Value::Text).collect();
    if args.add_source_column {
        header_row.push(Value::Text("Nguồn".into()));
    }
    out_rows.push(header_row);
    let count = rows.len();
    for (mut row, source) in rows.into_iter().zip(sources) {
        row.resize(width, Value::Empty);
        if args.add_source_column {
            row.push(Value::Text(source));
        }
        out_rows.push(row);
    }
    let out = args
        .out
        .clone()
        .unwrap_or_else(|| default_out(&args.paths, "Gop-du-lieu.xlsx"));
    let output = write_new(
        &out,
        &[NewSheet {
            name: "Tổng hợp".into(),
            rows: out_rows,
            bold_rows: vec![1],
            freeze_header: true,
            ..NewSheet::default()
        }],
    )?;
    Ok(StackResult {
        output,
        files,
        rows: count,
        columns: headers,
        warnings,
    })
}

// ------------------------------------------------------------------ xl_combine_sheets

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CombineArgs {
    pub paths: Vec<PathBuf>,
    #[serde(default)]
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CombineResult {
    pub output: PathBuf,
    pub sheets: Vec<String>,
    pub warnings: Vec<String>,
}

/// Độ rộng cột của sheet nguồn.
fn source_widths(root: &Element) -> Vec<(u32, f64)> {
    let mut out = Vec::new();
    if let Some(cols) = root.child("cols") {
        for c in cols.children_named("col") {
            let lo: u32 = c.attr("min").and_then(|v| v.parse().ok()).unwrap_or(0);
            let hi: u32 = c.attr("max").and_then(|v| v.parse().ok()).unwrap_or(0);
            let Some(w) = c.attr("width").and_then(|v| v.parse::<f64>().ok()) else {
                continue;
            };
            // WHY giới hạn: `<col min=1 max=16384>` (cả sheet) không cần nhân ra hàng nghìn cột.
            for col in lo..=hi.min(lo + 255) {
                out.push((col, w));
            }
        }
    }
    out
}

fn grid_rows(grid: &Grid) -> Vec<Vec<Value>> {
    (1..=grid.max_row)
        .map(|r| (1..=grid.max_col).map(|c| grid.get(r, c).clone()).collect())
        .collect()
}

pub fn combine_sheets(args: CombineArgs, ctx: &mut ToolContext<'_>) -> Result<CombineResult> {
    if args.paths.is_empty() {
        return Err(OfficeError::Invalid("Chưa chọn file Excel nào.".into()));
    }
    let mut out_sheets: Vec<NewSheet> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut warnings = Vec::new();
    let total = args.paths.len();
    for (i, path) in args.paths.iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        (ctx.progress)(i, total);
        let book = match Book::open(path) {
            Ok(b) => b,
            Err(e) => {
                warnings.push(format!("{}: bỏ qua ({e})", file_name(path)));
                continue;
            }
        };
        for info in &book.sheets {
            let doc = book.pkg.xml(&info.part)?;
            let grid = book.grid_of(&doc.root);
            let merges: Vec<String> = doc
                .root
                .child("mergeCells")
                .map(|m| {
                    m.children_named("mergeCell")
                        .filter_map(|c| c.attr("ref").map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let first_row = grid.cells.keys().next().copied().unwrap_or(1);
            let name = sheet_name(&format!("{}-{}", stem(path), info.name), &names);
            names.push(name.clone());
            out_sheets.push(NewSheet {
                name: name.clone(),
                rows: grid_rows(&grid),
                widths: source_widths(&doc.root),
                merges,
                bold_rows: vec![first_row],
                freeze_header: false,
            });
        }
    }
    (ctx.progress)(total, total);
    if out_sheets.is_empty() {
        return Err(OfficeError::Invalid(format!(
            "Không có sheet nào để gộp. {}",
            warnings.join("; ")
        )));
    }
    let out = args
        .out
        .clone()
        .unwrap_or_else(|| default_out(&args.paths, "Gop-sheet.xlsx"));
    let output = write_new(&out, &out_sheets)?;
    Ok(CombineResult {
        output,
        sheets: names,
        warnings,
    })
}

// ------------------------------------------------------------------ xl_split_sheets

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitArgs {
    pub path: PathBuf,
    /// Thư mục ghi; trống = cạnh file gốc.
    #[serde(default)]
    pub out_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SplitItem {
    pub sheet: String,
    pub path: PathBuf,
    /// Số công thức trỏ sang sheet khác đã đổi thành giá trị.
    pub formulas_converted: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SplitResult {
    pub outputs: Vec<SplitItem>,
    pub warnings: Vec<String>,
}

/// Tên file an toàn trên mọi hệ điều hành.
fn safe_file_part(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').to_string();
    if cleaned.is_empty() {
        "sheet".into()
    } else {
        cleaned
    }
}

pub fn split_sheets(args: SplitArgs, ctx: &mut ToolContext<'_>) -> Result<SplitResult> {
    let original = Package::open(&args.path)?;
    let wb_part = workbook_part(&original)?;
    let wb = original.xml(&wb_part)?;
    let book = Book::from_package(original.clone())?;
    if book.sheets.len() < 2 {
        return Err(OfficeError::Invalid(
            "File chỉ có một sheet, không cần tách.".into(),
        ));
    }
    // Mọi sheet (cả chartsheet) theo thứ tự: (tên, r:id).
    let all: Vec<(String, String)> = wb
        .root
        .child("sheets")
        .map(|s| {
            s.children_named("sheet")
                .map(|e| {
                    (
                        e.attr("name").unwrap_or_default().to_string(),
                        e.attr_local("id").unwrap_or_default().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let out_dir = args
        .out_dir
        .clone()
        .or_else(|| args.path.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    std::fs::create_dir_all(&out_dir).map_err(|e| OfficeError::io(&out_dir, e))?;
    let ext = args
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("xlsx")
        .to_string();
    let mut outputs = Vec::new();
    let mut warnings = Vec::new();
    let total = book.sheets.len();
    for (i, keep) in book.sheets.iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        (ctx.progress)(i, total);
        let mut pkg = original.clone();
        let removed: Vec<&(String, String)> = all.iter().filter(|(n, _)| *n != keep.name).collect();
        let removed_names: Vec<String> = removed.iter().map(|(n, _)| n.clone()).collect();
        let rels = pkg.relationships(&wb_part)?;
        for (_, rid) in &removed {
            if let Some(rel) = rels.iter().find(|r| r.id == *rid) {
                pkg.remove(&rel.target);
                pkg.remove(&Package::rels_path(&rel.target));
                pkg.remove_override(&rel.target)?;
                pkg.remove_relationship(&wb_part, rid)?;
            }
        }
        let mut wbdoc = pkg.xml(&wb_part)?;
        if let Some(sheets) = wbdoc.root.child_mut("sheets") {
            sheets.children.retain(|n| match n {
                Node::Element(e) if e.local() == "sheet" => {
                    e.attr("name") == Some(keep.name.as_str())
                }
                _ => true,
            });
            for s in sheets.elements_mut() {
                s.remove_attr("state");
            }
        }
        if let Some(names) = wbdoc.root.child_mut("definedNames") {
            names.children.retain_mut(|n| match n {
                Node::Element(e) if e.local() == "definedName" => {
                    match e.attr("localSheetId").and_then(|v| v.parse::<usize>().ok()) {
                        Some(id) if id == keep.index => {
                            e.set_attr("localSheetId", "0");
                            true
                        }
                        Some(_) => false,
                        None => {
                            let f = e.text();
                            !removed_names.iter().any(|n| formula_mentions_sheet(&f, n))
                        }
                    }
                }
                _ => true,
            });
            if names.elements().count() == 0 {
                wbdoc.root.remove_children(&["definedNames"]);
            }
        }
        if let Some(views) = wbdoc.root.child_mut("bookViews") {
            for v in views.elements_mut() {
                v.set_attr("activeTab", "0");
                v.remove_attr("firstSheet");
            }
        }
        pkg.set_xml(&wb_part, &wbdoc);
        super::columns::drop_calc_chain(&mut pkg, &wb_part)?;
        // Sheet giữ lại: được chọn; công thức trỏ sang sheet đã bỏ → giá trị.
        let mut sheet_doc = pkg.xml(&keep.part)?;
        let converted = freeze_cross_sheet_formulas(&mut sheet_doc.root, &removed_names);
        if let Some(views) = sheet_doc.root.child_mut("sheetViews") {
            for v in views.elements_mut() {
                v.set_attr("tabSelected", "1");
            }
        }
        pkg.set_xml(&keep.part, &sheet_doc);
        if pkg.has("docProps/app.xml") {
            pkg.edit_xml("docProps/app.xml", |doc| {
                // WHY: danh sách sheet trong app.xml chỉ để hiển thị; để sai lệch thì Excel báo lỗi, bỏ đi thì không.
                doc.root.remove_children(&["HeadingPairs", "TitlesOfParts"]);
                Ok(())
            })?;
        }
        let target = super::free_path(&out_dir.join(format!(
            "{} - {}.{ext}",
            stem(&args.path),
            safe_file_part(&keep.name)
        )));
        pkg.save_to(&target)?;
        if converted > 0 {
            warnings.push(format!(
                "{}: {converted} công thức trỏ sang sheet khác đã đổi thành giá trị.",
                keep.name
            ));
        }
        outputs.push(SplitItem {
            sheet: keep.name.clone(),
            path: target,
            formulas_converted: converted,
        });
    }
    (ctx.progress)(total, total);
    Ok(SplitResult { outputs, warnings })
}

/// Bỏ công thức (giữ giá trị đã tính) ở các ô có công thức nhắc tới sheet đã bỏ, kể cả công thức
/// dùng chung theo nhóm `si`. Trả số ô đã đổi.
fn freeze_cross_sheet_formulas(root: &mut Element, removed: &[String]) -> usize {
    let Some(data) = root.child_mut("sheetData") else {
        return 0;
    };
    let mentions =
        |f: &str| removed.iter().any(|n| formula_mentions_sheet(f, n)) || f.contains("#REF!");
    let mut shared: HashSet<String> = HashSet::new();
    for row in data.children_named("row") {
        for c in row.children_named("c") {
            if let Some(f) = c.child("f") {
                if f.attr("t") == Some("shared") && f.attr("ref").is_some() && mentions(&f.text()) {
                    if let Some(si) = f.attr("si") {
                        shared.insert(si.to_string());
                    }
                }
            }
        }
    }
    let mut count = 0usize;
    for row in data.elements_mut().filter(|e| e.local() == "row") {
        for c in row.elements_mut().filter(|e| e.local() == "c") {
            let drop = c.child("f").is_some_and(|f| {
                mentions(&f.text())
                    || (f.attr("t") == Some("shared")
                        && f.attr("si").is_some_and(|s| shared.contains(s)))
            });
            if drop {
                c.remove_children(&["f"]);
                count += 1;
            }
        }
    }
    count
}

// ------------------------------------------------------------------ xl_unhide

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnhideArgs {
    pub paths: Vec<PathBuf>,
    /// Hiện cả hàng và cột ẩn.
    #[serde(default = "yes")]
    pub rows_cols: bool,
    #[serde(default)]
    pub output: OutputMode,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UnhideItem {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    pub ok: bool,
    pub message: String,
    pub sheets: Vec<String>,
    pub rows: usize,
    pub columns: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UnhideResult {
    pub files: Vec<UnhideItem>,
}

pub fn unhide(args: UnhideArgs, ctx: &mut ToolContext<'_>) -> Result<UnhideResult> {
    let total = args.paths.len();
    let mut files = Vec::new();
    for (i, path) in args.paths.iter().enumerate() {
        if (ctx.cancelled)() {
            break;
        }
        (ctx.progress)(i, total);
        let item = match unhide_one(path, args.rows_cols, args.output) {
            Ok(item) => item,
            Err(e) => UnhideItem {
                input: path.clone(),
                output: None,
                ok: false,
                message: e.to_string(),
                sheets: Vec::new(),
                rows: 0,
                columns: 0,
            },
        };
        files.push(item);
    }
    (ctx.progress)(total, total);
    Ok(UnhideResult { files })
}

fn unhide_one(path: &Path, rows_cols: bool, output: OutputMode) -> Result<UnhideItem> {
    let mut pkg = Package::open(path)?;
    let wb_part = workbook_part(&pkg)?;
    let mut wb = pkg.xml(&wb_part)?;
    let mut shown = Vec::new();
    if let Some(sheets) = wb.root.child_mut("sheets") {
        for s in sheets.elements_mut().filter(|e| e.local() == "sheet") {
            if s.attr("state").is_some_and(|v| v != "visible") {
                s.remove_attr("state");
                shown.push(s.attr("name").unwrap_or_default().to_string());
            }
        }
    }
    // Cửa sổ workbook bị ẩn (Window > Hide) cũng làm "không thấy gì".
    if let Some(views) = wb.root.child_mut("bookViews") {
        for v in views.elements_mut() {
            if v.attr("visibility").is_some_and(|x| x != "visible") {
                v.remove_attr("visibility");
                shown.push("(cửa sổ workbook)".into());
            }
        }
    }
    let mut rows = 0usize;
    let mut cols = 0usize;
    if rows_cols {
        for info in crate::excel::list_sheets(&pkg)? {
            let mut doc = pkg.xml(&info.part)?;
            let mut touched = false;
            if let Some(data) = doc.root.child_mut("sheetData") {
                for r in data.elements_mut().filter(|e| e.local() == "row") {
                    if r.attr("hidden").is_some_and(truthy) {
                        r.remove_attr("hidden");
                        rows += 1;
                        touched = true;
                    }
                }
            }
            if let Some(c) = doc.root.child_mut("cols") {
                for col in c.elements_mut().filter(|e| e.local() == "col") {
                    if col.attr("hidden").is_some_and(truthy) {
                        col.remove_attr("hidden");
                        // Cột ẩn thường có width 0: trả về độ rộng mặc định.
                        if col
                            .attr("width")
                            .and_then(|w| w.parse::<f64>().ok())
                            .is_some_and(|w| w < 1.0)
                        {
                            col.remove_attr("width");
                            col.remove_attr("customWidth");
                        }
                        cols += 1;
                        touched = true;
                    }
                }
            }
            if touched {
                pkg.set_xml(&info.part, &doc);
            }
        }
    }
    if shown.is_empty() && rows == 0 && cols == 0 {
        return Ok(UnhideItem {
            input: path.to_path_buf(),
            output: None,
            ok: true,
            message: "Không có sheet, hàng hay cột nào bị ẩn.".into(),
            sheets: shown,
            rows,
            columns: cols,
        });
    }
    pkg.set_xml(&wb_part, &wb);
    let out = super::save(&pkg, path, output)?;
    let mut message = String::new();
    if !shown.is_empty() {
        message.push_str(&format!(
            "Hiện {} sheet: {}. ",
            shown.len(),
            shown.join(", ")
        ));
    }
    if rows + cols > 0 {
        message.push_str(&format!("Hiện {rows} hàng, {cols} nhóm cột ẩn."));
    }
    Ok(UnhideItem {
        input: path.to_path_buf(),
        output: Some(out),
        ok: true,
        message: message.trim().to_string(),
        sheets: shown,
        rows,
        columns: cols,
    })
}
