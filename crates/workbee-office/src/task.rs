//! Hợp đồng giữa giao diện và lõi: mọi việc xử lý file văn phòng cùng tham số.
//!
//! Giao diện gửi JSON dạng `{"kind": "word_format", ...tham số}`; tên trường camelCase.
//! Mặc định của từng tham số lấy theo bản Tiện ích văn phòng v3.1.

use serde::{Deserialize, Serialize};

/// Một việc xử lý file. Mỗi biến thể áp dụng cho từng file trong danh sách đích.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OfficeTask {
    // ------------------------------------------------------------ Word
    /// Font, cỡ chữ, khổ giấy, lề, giãn dòng, cách đoạn, thụt lề.
    WordFormat(WordFormatOptions),
    /// Đánh số trang.
    WordPageNumbers(WordPageNumberOptions),
    /// Xoá mọi số trang (trường PAGE/NUMPAGES ở header/footer).
    WordRemovePageNumbers,
    /// Xoá mọi Section Break, gộp thành một section (giữ thiết lập trang của section cuối).
    WordRemoveSections,
    /// Chỉ báo số section của file, không sửa.
    WordCountSections,
    /// Đổi hướng toàn bộ tài liệu (mọi section) và đặt lề.
    WordOrientation(WordOrientationOptions),
    /// Xoay một số trang theo danh sách (tạo Section Break quanh các trang đó).
    WordRotatePages(WordRotatePagesOptions),
    /// Về khổ dọc cho mọi trang và xoá Section Break.
    WordResetOrientation,
    /// Đặt chữ đầu trang/chân trang và (tuỳ chọn) chèn mục lục.
    WordHeaderToc(WordHeaderTocOptions),
    /// Đánh dấu cập nhật mục lục/trường khi mở file (Word tự tính lại số trang).
    WordUpdateToc,
    /// Định nghĩa Heading 1–4 theo Nghị định 30/2020/NĐ-CP.
    WordNd30Headings,
    /// Sửa lỗi định dạng nhanh.
    WordFix(WordFixOptions),
    /// Đổi toàn bộ ngoặc kép.
    WordQuotes(QuoteOptions),
    /// Thông tin tác giả/tiêu đề, xoá thông tin cá nhân, khoá/mở khoá.
    WordSecurity(SecurityOptions),

    // ------------------------------------------------------------ Excel
    /// Thêm hoặc xoá số trang ở header/footer các sheet.
    ExcelPageNumbers(ExcelPageNumberOptions),
    /// Thiết lập trang in (hướng, khổ, thu phóng, lề, căn giữa, lặp tiêu đề).
    ExcelPrintSetup(ExcelPrintOptions),
    /// Đưa thiết lập trang in về mặc định của Excel.
    ExcelResetPrint { all_sheets: bool },
    /// Đổi mọi định dạng ngày trong file sang dd/mm/yyyy.
    ExcelNormalizeDates,
    /// Thông tin tác giả/tiêu đề, xoá thông tin cá nhân, khoá/mở khoá.
    ExcelSecurity(SecurityOptions),
    /// Dọn file Excel: xoá Name ẩn/lỗi, style thừa.
    ExcelCleanup(ExcelCleanupOptions),

    // ------------------------------------------------------------ Chung (Word, Excel, TXT)
    /// Đổi bảng mã tiếng Việt cho toàn bộ chữ trong file (kèm đổi font tương ứng).
    ConvertEncoding(EncodingOptions),
    /// Đổi chữ hoa/thường cho toàn bộ chữ trong file.
    ChangeCase(CaseOptions),
    /// Gỡ macro VBA (DOCM/XLSM/DOTM → DOCX/XLSX/DOTX). Dùng để dọn macro virus.
    RemoveMacros,
}

impl OfficeTask {
    /// Việc này dùng cho loại file nào.
    pub fn family(&self) -> FileFamily {
        use OfficeTask::*;
        match self {
            WordFormat(_) | WordPageNumbers(_) | WordRemovePageNumbers | WordRemoveSections
            | WordCountSections | WordOrientation(_) | WordRotatePages(_)
            | WordResetOrientation | WordHeaderToc(_) | WordUpdateToc | WordNd30Headings
            | WordFix(_) | WordQuotes(_) | WordSecurity(_) => FileFamily::Word,
            ExcelPageNumbers(_) | ExcelPrintSetup(_) | ExcelResetPrint { .. }
            | ExcelNormalizeDates | ExcelSecurity(_) | ExcelCleanup(_) => FileFamily::Excel,
            ConvertEncoding(_) | ChangeCase(_) => FileFamily::WordExcelText,
            RemoveMacros => FileFamily::WordExcel,
        }
    }

    /// Việc chỉ đọc, không ghi file.
    pub fn is_read_only(&self) -> bool {
        matches!(self, OfficeTask::WordCountSections)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileFamily {
    Word,
    Excel,
    WordExcel,
    WordExcelText,
}

/// Lề trang theo cm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Margins {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
}

impl Default for Margins {
    /// Lề văn bản hành chính theo NĐ30: trên/dưới 2 cm, trái 3 cm, phải 2 cm.
    fn default() -> Self {
        Margins {
            top: 2.0,
            bottom: 2.0,
            left: 3.0,
            right: 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    /// Không đổi khổ giấy.
    Keep,
    #[default]
    A4,
    A3,
    A5,
    Letter,
    Legal,
    B4,
    B5,
}

impl Paper {
    /// Kích thước dọc (rộng, cao) theo twip (1/1440 inch). `Keep` trả `None`.
    pub fn twips(self) -> Option<(u32, u32)> {
        Some(match self {
            Paper::Keep => return None,
            Paper::A4 => (11906, 16838),
            Paper::A3 => (16838, 23811),
            Paper::A5 => (8391, 11906),
            Paper::Letter => (12240, 15840),
            Paper::Legal => (12240, 20160),
            Paper::B4 => (14572, 20639),
            Paper::B5 => (10319, 14572),
        })
    }

    /// Mã `w:code` của Word (cũng là `paperSize` của Excel).
    pub fn code(self) -> Option<u32> {
        Some(match self {
            Paper::Keep => return None,
            Paper::Letter => 1,
            Paper::Legal => 5,
            Paper::A3 => 8,
            Paper::A4 => 9,
            Paper::A5 => 11,
            Paper::B4 => 12,
            Paper::B5 => 13,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IndentKind {
    #[default]
    None,
    FirstLine,
    Hanging,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WordFormatOptions {
    pub font: String,
    /// Cỡ chữ (pt), cho phép nửa điểm.
    pub font_size: f64,
    pub paper: Paper,
    /// `None`: giữ lề cũ.
    pub margins: Option<Margins>,
    /// Giãn dòng theo bội số dòng (1, 1.15, 1.5...).
    pub line_spacing: f64,
    /// Cách đoạn trước (pt).
    pub space_before: f64,
    /// Cách đoạn sau (pt).
    pub space_after: f64,
    pub indent: IndentKind,
    /// Độ thụt (cm).
    pub indent_cm: f64,
    /// Ghi đè cả định dạng trực tiếp của từng đoạn/chữ (font, cỡ, giãn dòng) chứ không chỉ style mặc định.
    pub apply_to_all_text: bool,
    /// Tắt gạch chân chính tả/ngữ pháp khi mở file.
    pub hide_spelling_errors: bool,
}

impl Default for WordFormatOptions {
    fn default() -> Self {
        WordFormatOptions {
            font: "Times New Roman".into(),
            font_size: 14.0,
            paper: Paper::A4,
            margins: Some(Margins::default()),
            line_spacing: 1.15,
            space_before: 0.0,
            space_after: 6.0,
            indent: IndentKind::None,
            indent_cm: 1.27,
            apply_to_all_text: true,
            hide_spelling_errors: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PagePosition {
    TopLeft,
    #[default]
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl PagePosition {
    pub fn is_header(self) -> bool {
        matches!(
            self,
            PagePosition::TopLeft | PagePosition::TopCenter | PagePosition::TopRight
        )
    }
}

/// Kiểu số trang của Word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WordPageFormat {
    /// 1, 2, 3...
    #[default]
    Arabic,
    /// Trang 1, Trang 2...
    TrangN,
    /// 1/n, 2/n...
    NOfTotal,
    /// Trang 1/n...
    TrangNOfTotal,
    /// i, ii, iii...
    RomanLower,
    /// I, II, III...
    RomanUpper,
    /// a, b, c...
    LetterLower,
    /// A, B, C...
    LetterUpper,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WordPageNumberOptions {
    pub position: PagePosition,
    pub format: WordPageFormat,
    pub start_number: u32,
    /// Không đánh số `skip_pages` trang đầu (0 = đánh mọi trang).
    pub skip_pages: u32,
    pub font: String,
    pub font_size: f64,
    /// Khoảng cách header/footer tới mép giấy (cm).
    pub distance_cm: f64,
    /// Trang đầu khác biệt (không hiện số ở trang 1).
    pub different_first: bool,
    /// Trang chẵn/lẻ khác nhau (lẻ bên phải, chẵn bên trái).
    pub different_odd_even: bool,
    /// Liên kết với section trước.
    pub link_previous: bool,
}

impl Default for WordPageNumberOptions {
    fn default() -> Self {
        WordPageNumberOptions {
            position: PagePosition::TopCenter,
            format: WordPageFormat::Arabic,
            start_number: 1,
            skip_pages: 0,
            font: "Times New Roman".into(),
            font_size: 13.0,
            distance_cm: 1.25,
            different_first: false,
            different_odd_even: false,
            link_previous: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WordOrientationOptions {
    pub orientation: Orientation,
    pub margins: Margins,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WordRotatePagesOptions {
    /// Chuỗi trang người dùng nhập: `3`, `3,5,8`, `7-10`, `3,5,7-10`.
    pub pages: String,
    pub orientation: Orientation,
    pub margins: Margins,
}

impl Default for WordRotatePagesOptions {
    fn default() -> Self {
        WordRotatePagesOptions {
            pages: String::new(),
            orientation: Orientation::Landscape,
            margins: Margins::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WordHeaderTocOptions {
    /// Chữ đầu trang; rỗng = không đổi.
    pub header: String,
    /// Chữ chân trang; rỗng = không đổi.
    pub footer: String,
    pub insert_toc: bool,
    /// Số cấp Heading đưa vào mục lục (1–5).
    pub toc_levels: u8,
    /// Ngắt trang sau mục lục.
    pub page_break_after: bool,
    /// Chèn mục lục ở đầu trang số này (1 = đầu tài liệu).
    pub toc_page: u32,
}

impl Default for WordHeaderTocOptions {
    fn default() -> Self {
        WordHeaderTocOptions {
            header: String::new(),
            footer: String::new(),
            insert_toc: true,
            toc_levels: 3,
            page_break_after: true,
            toc_page: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WordFixOptions {
    /// Ngắt dòng mềm (Shift+Enter) thành xuống đoạn.
    pub line_breaks: bool,
    /// Nhiều khoảng trắng liền nhau thành một.
    pub whitespace: bool,
    /// Sửa bảng bị tách đôi / trang trống do đoạn rỗng giữa hai bảng hoặc ngắt trang thừa.
    pub split_tables: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QuoteStyle {
    /// Dấu móc “...” (văn bản hành chính).
    #[default]
    Curly,
    /// Dấu nháy thẳng "..." (văn bản Đảng).
    Straight,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct QuoteOptions {
    pub style: QuoteStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProtectMode {
    /// Không đổi trạng thái khoá.
    #[default]
    Keep,
    /// Mở khoá hoàn toàn.
    Unlock,
    /// Chỉ khoá header/footer (Word) — với Excel: khoá cấu trúc workbook.
    HeaderFooterOnly,
    /// Khoá tuyệt đối: chỉ xem.
    ReadOnly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SecurityOptions {
    /// Tác giả mới; rỗng = không đổi.
    pub author: String,
    /// Tiêu đề mới; rỗng = không đổi.
    pub title: String,
    /// Xoá thông tin cá nhân (người sửa cuối, công ty, người quản lý, tên người bình luận...).
    pub clean_metadata: bool,
    pub protect: ProtectMode,
    pub password: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExcelPageFormat {
    /// Trang 1 / n
    #[default]
    TrangNOfTotal,
    /// Trang 1
    TrangN,
    /// 1 / n
    NOfTotal,
    /// 1, 2, 3...
    Arabic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExcelPageNumberOptions {
    /// `true`: xoá số trang thay vì thêm.
    pub remove: bool,
    pub position: PagePosition,
    pub format: ExcelPageFormat,
    pub font: String,
    pub font_size: f64,
    /// Khoảng cách header/footer tới mép (cm).
    pub distance_cm: f64,
    pub all_sheets: bool,
    pub different_first: bool,
}

impl Default for ExcelPageNumberOptions {
    fn default() -> Self {
        ExcelPageNumberOptions {
            remove: false,
            position: PagePosition::BottomCenter,
            format: ExcelPageFormat::TrangNOfTotal,
            font: "Times New Roman".into(),
            font_size: 11.0,
            distance_cm: 0.65,
            all_sheets: true,
            different_first: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExcelFitMode {
    /// Vừa khít chiều ngang trang (tự tính tỉ lệ theo vùng có dữ liệu thật).
    #[default]
    AutoFillWidth,
    /// Dồn mọi cột vào 1 trang ngang (chỉ thu nhỏ).
    FitColumns,
    /// Dồn mọi dòng vào 1 trang dọc.
    FitRows,
    /// Dồn cả sheet vào 1 trang.
    FitSheet,
    /// 100%, không thu phóng.
    Actual,
    /// Giữ nguyên.
    Keep,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExcelPrintOptions {
    /// `None`: giữ hướng giấy.
    pub orientation: Option<Orientation>,
    pub paper: Paper,
    pub fit: ExcelFitMode,
    /// Lề theo cm.
    pub margins: Margins,
    /// Đưa lề header/footer về 0.
    pub header_footer_zero: bool,
    pub center_horizontally: bool,
    pub center_vertically: bool,
    /// Lặp dòng tiêu đề: `1:1`, `2:5`; rỗng = xoá lặp tiêu đề.
    pub title_rows: String,
    pub use_title_rows: bool,
    pub all_sheets: bool,
}

impl Default for ExcelPrintOptions {
    fn default() -> Self {
        ExcelPrintOptions {
            orientation: None,
            paper: Paper::A4,
            fit: ExcelFitMode::AutoFillWidth,
            margins: Margins {
                top: 0.0,
                bottom: 0.0,
                left: 0.0,
                right: 0.0,
            },
            header_footer_zero: false,
            center_horizontally: true,
            center_vertically: false,
            title_rows: "1:1".into(),
            use_title_rows: false,
            all_sheets: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExcelCleanupOptions {
    /// Xoá Name ẩn.
    pub hidden_names: bool,
    /// Xoá Name lỗi (#REF!).
    pub broken_names: bool,
    /// Xoá style tự tạo không dùng.
    pub unused_styles: bool,
}

impl Default for ExcelCleanupOptions {
    fn default() -> Self {
        ExcelCleanupOptions {
            hidden_names: true,
            broken_names: true,
            unused_styles: true,
        }
    }
}

/// Bảng mã tiếng Việt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "snake_case")]
pub enum VnEncoding {
    Unicode,
    /// VNI Windows (font VNI-Times...).
    Vni,
    /// TCVN3 / ABC (font .VnTime...).
    Tcvn3,
    /// VIQR (gõ dấu bằng ký tự: a' a` a? a~ a.).
    Viqr,
    /// Unicode tổ hợp (dấu rời, NFD).
    UnicodeComposite,
    /// VietWare X.
    VietwareX,
    /// BK HCM 2.
    BkHcm2,
}

impl VnEncoding {
    /// Tên hiển thị cho người dùng.
    pub fn label(self) -> &'static str {
        match self {
            VnEncoding::Unicode => "Unicode",
            VnEncoding::Vni => "VNI",
            VnEncoding::Tcvn3 => "TCVN3",
            VnEncoding::Viqr => "VIQR",
            VnEncoding::UnicodeComposite => "Unicode tổ hợp",
            VnEncoding::VietwareX => "VietWare X",
            VnEncoding::BkHcm2 => "BK HCM 2",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EncodingOptions {
    pub from: VnEncoding,
    pub to: VnEncoding,
    /// Đổi tên font theo bảng mã đích (VNI-Times ↔ Times New Roman...).
    pub change_font: bool,
    /// Font Unicode dùng khi đổi về Unicode.
    pub unicode_font: String,
}

impl Default for EncodingOptions {
    fn default() -> Self {
        EncodingOptions {
            from: VnEncoding::Tcvn3,
            to: VnEncoding::Unicode,
            change_font: true,
            unicode_font: "Times New Roman".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaseMode {
    /// CHỮ HOA
    Upper,
    /// chữ thường
    #[default]
    Lower,
    /// Hoa đầu câu
    Sentence,
    /// Hoa Đầu Mỗi Từ
    Title,
    /// Đảo hoa/thường
    Toggle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CaseOptions {
    pub mode: CaseMode,
}

/// Cách ghi kết quả.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OutputMode {
    /// Ghi file mới cạnh file gốc (`tên (VP).docx`), không bao giờ đè file gốc.
    #[default]
    NewFile,
    /// Ghi đè file gốc (an toàn: ghi tạm rồi đổi tên).
    Overwrite,
}

/// Yêu cầu chạy một việc trên danh sách file/thư mục.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficeRequest {
    pub task: OfficeTask,
    /// File hoặc thư mục; thư mục được mở rộng thành các file hợp loại (không đệ quy).
    pub targets: Vec<std::path::PathBuf>,
    #[serde(default)]
    pub output: OutputMode,
}

/// Kết quả cho một file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReport {
    pub input: std::path::PathBuf,
    /// File đã ghi (trùng `input` khi ghi đè; `None` khi lỗi hoặc việc chỉ đọc).
    pub output: Option<std::path::PathBuf>,
    pub ok: bool,
    /// Mô tả ngắn: việc đã làm hoặc lý do lỗi.
    pub message: String,
}

/// Kết quả của một handler thao tác trên gói trong bộ nhớ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Đã sửa gói; `message` mô tả việc đã làm. `new_extension` khi phải đổi đuôi (gỡ macro).
    Modified {
        message: String,
        new_extension: Option<&'static str>,
    },
    /// Không sửa gì (việc chỉ đọc, hoặc không có gì để sửa).
    Unchanged { message: String },
}

impl Outcome {
    pub fn modified(message: impl Into<String>) -> Self {
        Outcome::Modified {
            message: message.into(),
            new_extension: None,
        }
    }

    pub fn unchanged(message: impl Into<String>) -> Self {
        Outcome::Unchanged {
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_json_uses_kind_tag_and_camel_case() {
        let json = r#"{"kind":"word_page_numbers","position":"bottom_right","startNumber":3}"#;
        let task: OfficeTask = serde_json::from_str(json).unwrap();
        match task {
            OfficeTask::WordPageNumbers(o) => {
                assert_eq!(o.position, PagePosition::BottomRight);
                assert_eq!(o.start_number, 3);
                assert_eq!(o.font_size, 13.0);
            }
            other => panic!("sai biến thể: {other:?}"),
        }
        let unit: OfficeTask = serde_json::from_str(r#"{"kind":"word_nd30_headings"}"#).unwrap();
        assert_eq!(unit, OfficeTask::WordNd30Headings);
        let reset: OfficeTask =
            serde_json::from_str(r#"{"kind":"excel_reset_print","all_sheets":true}"#).unwrap();
        assert_eq!(reset, OfficeTask::ExcelResetPrint { all_sheets: true });
    }
}
