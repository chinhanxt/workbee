//! Việc văn phòng trên menu chuột phải cho file Word/Excel. Mỗi việc là một chuỗi `OfficeTask` của
//! crate `workbee-office`, chạy tuần tự trên cùng một file rồi ghi một file `-vp` cạnh file gốc.
//!
//! Thêm việc mới (ví dụ "Sang PDF"): thêm biến thể vào `OfficeAction`, một dòng vào `SPECS` và một nhánh
//! trong `OfficeAction::tasks`. Menu Explorer, Nautilus, Dolphin/Thunar/Scripts và Khay tự có mục mới.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use workbee_office::{
    EncodingOptions, ExcelFitMode, ExcelPrintOptions, Margins, OfficeTask, Outcome, PagePosition, SecurityOptions, VnEncoding,
    WordFormatOptions, WordPageNumberOptions,
};

use crate::error::{WorkbeeError, Result};
use crate::kind::{FileKind, TextFormat};
use crate::naming::{desired_output, write_output};

/// Loại tài liệu Office mà một việc nhắm tới.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfficeDoc {
    Word,
    Excel,
}

/// Việc văn phòng trên menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OfficeAction {
    /// Font, khổ A4, lề, giãn dòng theo NĐ30 + Heading NĐ30 + số trang giữa đầu trang (ẩn ở trang 1).
    Nd30,
    /// Trang in A4 vừa khổ ngang, căn giữa (Excel).
    PrintA4,
    /// Mọi ngày tháng về dd/mm/yyyy (Excel).
    Dates,
    Tcvn3ToUnicode,
    VniToUnicode,
    /// Xoá thông tin cá nhân (người tạo/sửa, công ty, tên người bình luận).
    CleanInfo,
    /// Gỡ macro VBA (chỉ hiện với file có macro).
    RemoveMacros,
    /// Sang PDF bằng Microsoft Office (Windows) hoặc LibreOffice; Excel thu mọi cột vừa một trang ngang.
    ToPdf,
}

/// Một dòng của bảng việc: id ổn định, nhãn menu, dùng cho Word/Excel, chỉ hiện khi file có macro.
struct Spec {
    action: OfficeAction,
    id: &'static str,
    label: &'static str,
    word: bool,
    excel: bool,
    macro_only: bool,
}

/// Bảng việc theo thứ tự hiện trên menu.
const SPECS: &[Spec] = &[
    Spec { action: OfficeAction::ToPdf, id: "pdf", label: "Sang PDF", word: true, excel: true, macro_only: false },
    Spec { action: OfficeAction::Nd30, id: "nd30", label: "Chuẩn hoá thể thức NĐ30", word: true, excel: false, macro_only: false },
    Spec { action: OfficeAction::PrintA4, id: "print-a4", label: "Trang in A4 vừa khổ", word: false, excel: true, macro_only: false },
    Spec { action: OfficeAction::Dates, id: "dates", label: "Ngày tháng dd/mm/yyyy", word: false, excel: true, macro_only: false },
    Spec { action: OfficeAction::Tcvn3ToUnicode, id: "tcvn3-unicode", label: "Đổi mã TCVN3 → Unicode", word: true, excel: true, macro_only: false },
    Spec { action: OfficeAction::VniToUnicode, id: "vni-unicode", label: "Đổi mã VNI → Unicode", word: true, excel: true, macro_only: false },
    Spec { action: OfficeAction::CleanInfo, id: "clean-info", label: "Xoá thông tin cá nhân", word: true, excel: true, macro_only: false },
    Spec { action: OfficeAction::RemoveMacros, id: "remove-macros", label: "Gỡ mã lệnh tự động", word: true, excel: true, macro_only: true },
];

/// Tiền tố id của việc văn phòng (`office:nd30`).
pub const OFFICE_ID_PREFIX: &str = "office:";

/// Hậu tố file kết quả, chung với cửa sổ Tiện ích văn phòng.
pub const SUFFIX_OFFICE: &str = workbee_office::output::SUFFIX_OFFICE;

impl OfficeAction {
    fn spec(self) -> &'static Spec {
        SPECS.iter().find(|s| s.action == self).expect("mọi việc đều có trong SPECS")
    }

    /// Mọi việc theo thứ tự menu.
    pub fn all() -> impl Iterator<Item = OfficeAction> {
        SPECS.iter().map(|s| s.action)
    }

    /// Id ổn định không tiền tố (`nd30`).
    pub fn id(self) -> &'static str {
        self.spec().id
    }

    pub fn label(self) -> &'static str {
        self.spec().label
    }

    /// Nhận id có hoặc không có tiền tố `office:`.
    pub fn from_id(id: &str) -> Option<OfficeAction> {
        let bare = id.strip_prefix(OFFICE_ID_PREFIX).unwrap_or(id);
        SPECS.iter().find(|s| s.id == bare).map(|s| s.action)
    }

    /// Việc có làm được với loại tài liệu này không (`macros`: file có VBA).
    pub fn applies_to(self, doc: OfficeDoc, macros: bool) -> bool {
        let spec = self.spec();
        let doc_ok = match doc {
            OfficeDoc::Word => spec.word,
            OfficeDoc::Excel => spec.excel,
        };
        doc_ok && (!spec.macro_only || macros)
    }

    /// Chuỗi việc thật cho loại tài liệu `doc`.
    pub fn tasks(self, doc: OfficeDoc) -> Vec<OfficeTask> {
        let to_unicode = |from| {
            OfficeTask::ConvertEncoding(EncodingOptions {
                from,
                to: VnEncoding::Unicode,
                ..EncodingOptions::default()
            })
        };
        match self {
            OfficeAction::Nd30 => vec![
                OfficeTask::WordFormat(WordFormatOptions::default()),
                OfficeTask::WordNd30Headings,
                // WHY: NĐ30 đánh số trang ở giữa đầu trang, từ trang 2 (trang 1 không hiện số).
                OfficeTask::WordPageNumbers(WordPageNumberOptions {
                    position: PagePosition::TopCenter,
                    different_first: true,
                    ..WordPageNumberOptions::default()
                }),
            ],
            OfficeAction::PrintA4 => vec![OfficeTask::ExcelPrintSetup(ExcelPrintOptions {
                // WHY chỉ thu nhỏ: mục menu không hỏi gì thêm; "vừa khít chiều ngang" phóng bảng hẹp tới
                // vài trăm phần trăm, còn dồn cột vào một trang ngang thì bảng rộng vẫn vừa, bảng hẹp giữ cỡ chữ.
                fit: ExcelFitMode::FitColumns,
                // Lề "Chuẩn A4" của cửa sổ văn phòng: in không bị cắt mép ở máy in văn phòng thường gặp.
                margins: Margins { top: 1.0, bottom: 1.0, left: 0.8, right: 0.8 },
                ..ExcelPrintOptions::default()
            })],
            OfficeAction::Dates => vec![OfficeTask::ExcelNormalizeDates],
            OfficeAction::Tcvn3ToUnicode => vec![to_unicode(VnEncoding::Tcvn3)],
            OfficeAction::VniToUnicode => vec![to_unicode(VnEncoding::Vni)],
            OfficeAction::CleanInfo => {
                let options = SecurityOptions { clean_metadata: true, ..SecurityOptions::default() };
                vec![match doc {
                    OfficeDoc::Word => OfficeTask::WordSecurity(options),
                    OfficeDoc::Excel => OfficeTask::ExcelSecurity(options),
                }]
            }
            OfficeAction::RemoveMacros => vec![OfficeTask::RemoveMacros],
            // WHY rỗng: sang PDF không sửa gói OOXML mà gọi bộ máy ngoài, xem `run_office`.
            OfficeAction::ToPdf => Vec::new(),
        }
    }
}

/// Loại tài liệu Office và có macro hay không, theo kết quả nhận dạng file.
pub fn office_doc(kind: &FileKind) -> Option<(OfficeDoc, bool)> {
    match kind {
        FileKind::Text(TextFormat::Docx) => Some((OfficeDoc::Word, false)),
        FileKind::WordMacro => Some((OfficeDoc::Word, true)),
        FileKind::Spreadsheet { macros } => Some((OfficeDoc::Excel, *macros)),
        _ => None,
    }
}

/// Việc văn phòng làm được với **mọi** file đã chọn; `None` nếu có file không phải Word/Excel.
pub fn office_actions_for(kinds: &[FileKind]) -> Option<Vec<OfficeAction>> {
    let docs: Vec<(OfficeDoc, bool)> = kinds.iter().map(office_doc).collect::<Option<_>>()?;
    if docs.is_empty() {
        return None;
    }
    Some(
        OfficeAction::all()
            .filter(|action| docs.iter().all(|(doc, macros)| action.applies_to(*doc, *macros)))
            .collect(),
    )
}

/// Đuôi file ghi ra: giữ đuôi gốc (viết thường), hoặc đuôi mới khi gỡ macro (.docm → .docx).
fn output_extension(input: &Path, changed: Option<&'static str>) -> String {
    changed.map(str::to_string).unwrap_or_else(|| {
        input
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "docx".into())
    })
}

/// Chạy một việc văn phòng trên một file: các bước tuần tự trong bộ nhớ, ghi một file `-vp` mới
/// (không bao giờ ghi đè). Không bước nào sửa được gì thì báo lý do và không tạo file.
pub fn run_office(input: &Path, kind: &FileKind, action: OfficeAction, out_dir: Option<&Path>) -> Result<PathBuf> {
    let Some((doc, macros)) = office_doc(kind) else {
        return Err(WorkbeeError::Unsupported { path: input.to_path_buf() });
    };
    if !action.applies_to(doc, macros) {
        return Err(WorkbeeError::InvalidInput(format!(
            "{}: việc \"{}\" không dùng được với file này",
            input.display(),
            action.label()
        )));
    }
    let office_error = |error: workbee_office::OfficeError| match error {
        workbee_office::OfficeError::Io { path, source } => WorkbeeError::Io { path, source },
        other => WorkbeeError::Corrupt { path: input.to_path_buf(), reason: other.to_string() },
    };
    if action == OfficeAction::ToPdf {
        return to_pdf(input);
    }
    let mut pkg = workbee_office::package::Package::open(input).map_err(office_error)?;
    let mut changed = false;
    let mut new_extension = None;
    let mut notes = Vec::new();
    for task in action.tasks(doc) {
        match workbee_office::apply(&task, &mut pkg, input).map_err(|e| match e {
            workbee_office::OfficeError::Invalid(reason) => WorkbeeError::InvalidInput(format!("{}: {reason}", input.display())),
            other => office_error(other),
        })? {
            Outcome::Modified { message, new_extension: ext } => {
                changed = true;
                if ext.is_some() {
                    new_extension = ext;
                }
                tracing::info!(file = %input.display(), %message, "việc văn phòng");
            }
            Outcome::Unchanged { message } => notes.push(message),
        }
    }
    if !changed {
        return Err(WorkbeeError::InvalidInput(format!(
            "{}: không có gì để sửa ({})",
            input.display(),
            notes.join(" ")
        )));
    }
    let bytes = pkg.to_bytes().map_err(office_error)?;
    let desired = desired_output(input, SUFFIX_OFFICE, &output_extension(input, new_extension), out_dir);
    write_output(&desired, |out: &mut File| {
        out.write_all(&bytes).map_err(|source| WorkbeeError::Io { path: desired.clone(), source })
    })
}

/// Sang PDF một file Word/Excel; PDF nằm cạnh file gốc (trùng tên thì thêm số), như cửa sổ văn phòng.
fn to_pdf(input: &Path) -> Result<PathBuf> {
    let args = workbee_office::pdf::convert::ConvertArgs {
        paths: vec![input.to_path_buf()],
        excel_fit_width: true,
        engine: workbee_office::pdf::convert::EngineChoice::Auto,
    };
    let mut progress = |_: usize, _: usize| {};
    let cancelled = || false;
    let mut ctx = workbee_office::tools::ToolContext { log: None, item: None, progress: &mut progress, cancelled: &cancelled };
    let report = workbee_office::pdf::convert::convert(args, &mut ctx)
        .map_err(|error| WorkbeeError::InvalidInput(format!("{}: {error}", input.display())))?
        .into_iter()
        .next()
        .ok_or_else(|| WorkbeeError::InvalidInput(format!("{}: không chuyển được sang PDF", input.display())))?;
    match (report.ok, report.output) {
        (true, Some(output)) => Ok(output),
        _ => Err(WorkbeeError::InvalidInput(format!("{}: {}", input.display(), report.message))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_are_unique() {
        let ids: Vec<&str> = OfficeAction::all().map(OfficeAction::id).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
        for action in OfficeAction::all() {
            assert_eq!(OfficeAction::from_id(action.id()), Some(action));
            assert_eq!(OfficeAction::from_id(&format!("office:{}", action.id())), Some(action));
        }
        assert_eq!(OfficeAction::from_id("office:khong-co"), None);
    }

    #[test]
    fn actions_follow_document_type_and_macros() {
        let word = office_actions_for(&[FileKind::Text(TextFormat::Docx)]).unwrap();
        assert!(word.contains(&OfficeAction::Nd30));
        assert!(!word.contains(&OfficeAction::PrintA4));
        assert!(!word.contains(&OfficeAction::RemoveMacros));
        let excel_macro = office_actions_for(&[FileKind::Spreadsheet { macros: true }]).unwrap();
        assert!(excel_macro.contains(&OfficeAction::PrintA4));
        assert!(excel_macro.contains(&OfficeAction::RemoveMacros));
        // Word lẫn Excel: chỉ các việc chung cho cả hai.
        let mixed = office_actions_for(&[FileKind::Text(TextFormat::Docx), FileKind::Spreadsheet { macros: false }]).unwrap();
        assert_eq!(
            mixed,
            [OfficeAction::ToPdf, OfficeAction::Tcvn3ToUnicode, OfficeAction::VniToUnicode, OfficeAction::CleanInfo]
        );
        assert!(office_actions_for(&[FileKind::Pdf]).is_none());
        assert!(office_actions_for(&[]).is_none());
    }

    #[test]
    fn nd30_chains_format_headings_and_page_numbers() {
        let tasks = OfficeAction::Nd30.tasks(OfficeDoc::Word);
        assert_eq!(tasks.len(), 3);
        assert!(matches!(&tasks[2], OfficeTask::WordPageNumbers(o) if o.different_first && o.position == PagePosition::TopCenter));
        assert!(matches!(OfficeAction::CleanInfo.tasks(OfficeDoc::Excel)[0], OfficeTask::ExcelSecurity(_)));
    }
}
