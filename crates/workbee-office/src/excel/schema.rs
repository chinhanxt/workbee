//! Thứ tự phần tử theo schema SpreadsheetML. Excel từ chối mở file khi con của một phần tử sai thứ tự,
//! nên mọi phần tử mới đều được chèn bằng `Element::insert_ordered` theo các bảng dưới đây.

/// Con của `worksheet` (CT_Worksheet).
pub const WORKSHEET: &[&str] = &[
    "sheetPr",
    "dimension",
    "sheetViews",
    "sheetFormatPr",
    "cols",
    "sheetData",
    "sheetCalcPr",
    "sheetProtection",
    "protectedRanges",
    "scenarios",
    "autoFilter",
    "sortState",
    "dataConsolidate",
    "customSheetViews",
    "mergeCells",
    "phoneticPr",
    "conditionalFormatting",
    "dataValidations",
    "hyperlinks",
    "printOptions",
    "pageMargins",
    "pageSetup",
    "headerFooter",
    "rowBreaks",
    "colBreaks",
    "customProperties",
    "cellWatches",
    "ignoredErrors",
    "smartTags",
    "drawing",
    "legacyDrawing",
    "legacyDrawingHF",
    "drawingHF",
    "picture",
    "oleObjects",
    "controls",
    "webPublishItems",
    "tableParts",
    "extLst",
];

/// Con của `sheetPr`.
pub const SHEET_PR: &[&str] = &["tabColor", "outlinePr", "pageSetUpPr"];

/// Con của `headerFooter`.
pub const HEADER_FOOTER: &[&str] = &[
    "oddHeader",
    "oddFooter",
    "evenHeader",
    "evenFooter",
    "firstHeader",
    "firstFooter",
];

/// Con của `workbook`.
pub const WORKBOOK: &[&str] = &[
    "fileVersion",
    "fileSharing",
    "workbookPr",
    "workbookProtection",
    "bookViews",
    "sheets",
    "functionGroups",
    "externalReferences",
    "definedNames",
    "calcPr",
    "oleSize",
    "customWorkbookViews",
    "pivotCaches",
    "smartTagPr",
    "smartTagTypes",
    "webPublishing",
    "fileRecoveryPr",
    "webPublishObjects",
    "extLst",
];

/// Con của `styleSheet`.
pub const STYLESHEET: &[&str] = &[
    "numFmts",
    "fonts",
    "fills",
    "borders",
    "cellStyleXfs",
    "cellXfs",
    "cellStyles",
    "dxfs",
    "tableStyles",
    "colors",
    "extLst",
];

/// Con của `xf`.
pub const XF: &[&str] = &["alignment", "protection", "extLst"];

/// Lề mặc định của Excel (inch): trái, phải, trên, dưới, header, footer.
pub const DEFAULT_MARGINS: [(&str, &str); 6] = [
    ("left", "0.7"),
    ("right", "0.7"),
    ("top", "0.75"),
    ("bottom", "0.75"),
    ("header", "0.3"),
    ("footer", "0.3"),
];
