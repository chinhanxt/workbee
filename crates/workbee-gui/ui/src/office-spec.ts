// Mô tả khai báo các bảng việc của cửa sổ Tiện ích văn phòng. Mỗi bảng có trường nhập và nút;
// bấm nút thì `buildTask` dựng JSON đúng hợp đồng `OfficeTask` (crate workbee-office, task.rs).
// Mặc định lấy theo Tiện ích văn phòng v3.1.

export type Family = "word" | "excel" | "any";

export type Option = readonly [value: string, label: string];

export interface MarginsValue {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

export type Field =
  | { kind: "select"; key: string; label: string; options: readonly Option[]; def: string; numeric?: boolean; nullValue?: string }
  | { kind: "number"; key: string; label: string; def: number; step?: number; min?: number; max?: number; unit?: string }
  | { kind: "text"; key: string; label: string; def: string; placeholder?: string; hint?: string }
  | { kind: "password"; key: string; label: string; hint?: string }
  | { kind: "check"; key: string; label: string; def: boolean }
  | { kind: "font"; key: string; label: string; def: string }
  | { kind: "margins"; key: string; label: string; def: MarginsValue; presets?: readonly { label: string; value: MarginsValue }[] };

export type Values = Record<string, unknown>;

export interface Action {
  label: string;
  /** `kind` của OfficeTask. */
  task: string;
  primary?: boolean;
  danger?: boolean;
  /** Chỉ gửi các trường này (mặc định: mọi trường của bảng). */
  fields?: readonly string[];
  /** Dựng tham số riêng thay vì gửi nguyên các trường. */
  build?: (values: Values) => Values;
  /** Việc chỉ đọc, không ghi file. */
  readOnly?: boolean;
}

export interface Panel {
  id: string;
  title: string;
  description: string;
  family: Family;
  fields: readonly Field[];
  actions: readonly Action[];
  note?: string;
}

export interface Section {
  id: string;
  title: string;
  icon: string;
  panels: readonly Panel[];
}

const FONT_SIZES: readonly Option[] = ["8", "9", "10", "11", "12", "13", "14", "16", "18", "20", "22", "24", "26", "28", "36", "48", "72"].map(
  (v) => [v, v] as const,
);

const PAPERS: readonly Option[] = [
  ["a4", "A4"],
  ["a3", "A3"],
  ["a5", "A5"],
  ["letter", "Letter"],
  ["legal", "Legal"],
  ["b4", "B4"],
  ["b5", "B5"],
  ["keep", "Giữ nguyên"],
];

const POSITIONS: readonly Option[] = [
  ["top_left", "Đầu trang - Trái"],
  ["top_center", "Đầu trang - Giữa"],
  ["top_right", "Đầu trang - Phải"],
  ["bottom_left", "Cuối trang - Trái"],
  ["bottom_center", "Cuối trang - Giữa"],
  ["bottom_right", "Cuối trang - Phải"],
];

const ORIENTATIONS: readonly Option[] = [
  ["portrait", "Đứng (Portrait)"],
  ["landscape", "Ngang (Landscape)"],
];

export const ENCODINGS: readonly Option[] = [
  ["unicode", "Unicode"],
  ["tcvn3", "TCVN3 (ABC) — .VnTime"],
  ["vni", "VNI Windows — VNI-Times"],
  ["viqr", "VIQR"],
  ["unicode_composite", "Unicode tổ hợp"],
  ["vietware_x", "VietWare X"],
  ["bk_hcm2", "BK HCM 2"],
];

export const CASE_MODES: readonly Option[] = [
  ["upper", "CHỮ HOA"],
  ["lower", "chữ thường"],
  ["sentence", "Hoa đầu câu"],
  ["title", "Hoa Đầu Mỗi Từ"],
  ["toggle", "đẢO hOA tHƯỜNG"],
];

const NDA30_MARGINS: MarginsValue = { top: 2, bottom: 2, left: 3, right: 2 };

const SECURITY_FIELDS = (lockLabel: string): readonly Field[] => [
  { kind: "text", key: "author", label: "Tác giả", def: "", placeholder: "Để trống = giữ nguyên" },
  { kind: "text", key: "title", label: "Tiêu đề", def: "", placeholder: "Để trống = giữ nguyên" },
  { kind: "check", key: "cleanMetadata", label: "Xoá sạch thông tin cá nhân cũ", def: true },
  {
    kind: "select",
    key: "protect",
    label: "Chế độ khoá",
    options: [
      ["keep", "Giữ nguyên"],
      ["unlock", "Mở khoá hoàn toàn (cho phép sửa tự do)"],
      ["header_footer_only", lockLabel],
      ["read_only", "Khoá tuyệt đối (chỉ xem, không sửa)"],
    ],
    def: "keep",
  },
  { kind: "password", key: "password", label: "Mật khẩu quản trị", hint: "Dùng để khoá; để trống thì khoá không mật khẩu." },
];

export const SECTIONS: readonly Section[] = [
  {
    id: "word",
    title: "Word",
    icon: "",
    panels: [
      {
        id: "word-format",
        title: "Font - Khổ giấy - Lề",
        description: "Thiết lập font, cỡ chữ, khổ giấy, lề, giãn dòng và thụt lề cho toàn bộ văn bản.",
        family: "word",
        fields: [
          { kind: "font", key: "font", label: "Font chữ", def: "Times New Roman" },
          { kind: "select", key: "fontSize", label: "Cỡ chữ", options: FONT_SIZES, def: "14", numeric: true },
          { kind: "select", key: "paper", label: "Khổ giấy", options: PAPERS, def: "a4" },
          { kind: "margins", key: "margins", label: "Lề (cm)", def: NDA30_MARGINS, presets: [{ label: "Chuẩn NĐ30", value: NDA30_MARGINS }] },
          {
            kind: "select",
            key: "lineSpacing",
            label: "Giãn dòng",
            options: ["1", "1.15", "1.3", "1.5", "2", "2.5", "3"].map((v) => [v, v] as const),
            def: "1.15",
            numeric: true,
          },
          { kind: "number", key: "spaceBefore", label: "Cách đoạn trước", def: 0, step: 1, min: 0, unit: "pt" },
          { kind: "number", key: "spaceAfter", label: "Cách đoạn sau", def: 6, step: 1, min: 0, unit: "pt" },
          {
            kind: "select",
            key: "indent",
            label: "Thụt lề",
            options: [
              ["none", "(Không)"],
              ["first_line", "Dòng đầu (First line)"],
              ["hanging", "Thụt lề treo (Hanging)"],
            ],
            def: "none",
          },
          { kind: "number", key: "indentCm", label: "Độ thụt", def: 1.27, step: 0.01, min: 0, unit: "cm" },
          { kind: "check", key: "applyToAllText", label: "Áp dụng cho toàn bộ nội dung (ghi đè định dạng riêng của từng đoạn)", def: true },
          { kind: "check", key: "hideSpellingErrors", label: "Tắt gạch chân chính tả / ngữ pháp", def: false },
        ],
        actions: [{ label: "Áp dụng định dạng", task: "word_format", primary: true }],
      },
      {
        id: "word-page-numbers",
        title: "Số trang",
        description: "Đánh hoặc xoá số trang; quản lý ngắt phần.",
        family: "word",
        fields: [
          { kind: "select", key: "position", label: "Vị trí", options: POSITIONS, def: "top_center" },
          {
            kind: "select",
            key: "format",
            label: "Định dạng",
            options: [
              ["arabic", "1, 2, 3..."],
              ["trang_n", "Trang 1, Trang 2..."],
              ["n_of_total", "1/n, 2/n..."],
              ["trang_n_of_total", "Trang 1/n, Trang 2/n..."],
              ["roman_lower", "i, ii, iii..."],
              ["roman_upper", "I, II, III..."],
              ["letter_lower", "a, b, c..."],
              ["letter_upper", "A, B, C..."],
            ],
            def: "arabic",
          },
          { kind: "number", key: "startNumber", label: "Bắt đầu từ số", def: 1, step: 1, min: 0 },
          { kind: "number", key: "skipPages", label: "Bỏ qua (trang đầu)", def: 0, step: 1, min: 0, unit: "trang" },
          { kind: "font", key: "font", label: "Font số trang", def: "Times New Roman" },
          { kind: "select", key: "fontSize", label: "Cỡ", options: FONT_SIZES.slice(0, 12), def: "13", numeric: true },
          { kind: "number", key: "distanceCm", label: "Cách mép giấy", def: 1.25, step: 0.05, min: 0, unit: "cm" },
          { kind: "check", key: "differentFirst", label: "Trang đầu khác biệt (không hiện số ở trang 1)", def: false },
          { kind: "check", key: "differentOddEven", label: "Trang chẵn/lẻ khác nhau (lẻ bên phải, chẵn bên trái)", def: false },
          { kind: "check", key: "linkPrevious", label: "Dùng chung đầu trang/chân trang với phần trước", def: true },
        ],
        actions: [
          { label: "Đánh số trang", task: "word_page_numbers", primary: true },
          { label: "Xoá số trang", task: "word_remove_page_numbers", fields: [] },
          { label: "Xoá tất cả ngắt phần", task: "word_remove_sections", fields: [], danger: true },
          { label: "Đếm số phần", task: "word_count_sections", fields: [], readOnly: true },
        ],
        note: "Bỏ qua N trang: N trang đầu không đánh số, số bắt đầu từ trang N+1 (tự tạo ngắt phần).",
      },
      {
        id: "word-orientation",
        title: "Hướng trang - Xoay trang",
        description: "Đổi hướng toàn bộ tài liệu, hoặc xoay một số trang theo ý.",
        family: "word",
        fields: [
          { kind: "select", key: "orientation", label: "Hướng toàn bộ tài liệu", options: ORIENTATIONS, def: "portrait" },
          { kind: "margins", key: "margins", label: "Lề (cm)", def: NDA30_MARGINS, presets: [{ label: "Chuẩn NĐ30", value: NDA30_MARGINS }] },
          { kind: "text", key: "pages", label: "Trang cần xoay", def: "", placeholder: "Ví dụ: 3 hoặc 3,5,7-10" },
          { kind: "select", key: "rotateOrientation", label: "Xoay các trang đó thành", options: [ORIENTATIONS[1]!, ORIENTATIONS[0]!], def: "landscape" },
        ],
        actions: [
          { label: "Đổi hướng toàn bộ", task: "word_orientation", primary: true, fields: ["orientation", "margins"] },
          {
            label: "Xoay trang đã chọn",
            task: "word_rotate_pages",
            build: (v) => ({ pages: v["pages"], orientation: v["rotateOrientation"], margins: v["margins"] }),
          },
          { label: "Về dọc + xoá ngắt phần", task: "word_reset_orientation", fields: [], danger: true },
        ],
        note: "Xoay trang sẽ tạo ngắt phần; lề giữ nguyên ý nghĩa (Trái vẫn là Trái).",
      },
      {
        id: "word-toc",
        title: "Đầu trang - Mục lục",
        description: "Chữ đầu trang/chân trang và mục lục tự động theo đề mục.",
        family: "word",
        fields: [
          { kind: "text", key: "header", label: "Đầu trang", def: "", placeholder: "Để trống = không đổi" },
          { kind: "text", key: "footer", label: "Chân trang", def: "", placeholder: "Để trống = không đổi" },
          { kind: "check", key: "insertToc", label: "Tạo mới mục lục", def: true },
          { kind: "select", key: "tocLevels", label: "Số cấp", options: ["1", "2", "3", "4", "5"].map((v) => [v, v] as const), def: "3", numeric: true },
          { kind: "number", key: "tocPage", label: "Chèn mục lục ở trang", def: 1, step: 1, min: 1 },
          { kind: "check", key: "pageBreakAfter", label: "Ngắt trang sau mục lục", def: true },
        ],
        actions: [
          { label: "Áp dụng", task: "word_header_toc", primary: true },
          { label: "Cập nhật mục lục", task: "word_update_toc", fields: [] },
        ],
        note: "Số trang trong mục lục được Word tính lại khi mở tệp.",
      },
      {
        id: "word-nd30",
        title: "Đề mục chuẩn NĐ30",
        description: "Chuẩn hoá 4 cấp đề mục theo Nghị định 30/2020/NĐ-CP.",
        family: "word",
        fields: [],
        actions: [{ label: "Cập nhật kiểu đề mục", task: "word_nd30_headings", primary: true }],
        note: "Đề mục cấp 1: IN HOA, ĐẬM, ĐỨNG (Phần/Chương) · Đề mục cấp 2: Chữ thường, ĐẬM, ĐỨNG (Mục 1, 2...) · Đề mục cấp 3: Chữ thường, ĐẬM, NGHIÊNG (a, b...) · Đề mục cấp 4: Chữ thường, NGHIÊNG.",
      },
      {
        id: "word-fix",
        title: "Sửa lỗi định dạng nhanh",
        description: "Sửa lỗi hay gặp khi chép văn bản từ web/PDF; đổi kiểu ngoặc kép.",
        family: "word",
        fields: [
          { kind: "check", key: "lineBreaks", label: "Ngắt dòng mềm (Shift+Enter → Enter)", def: true },
          { kind: "check", key: "whitespace", label: "Xoá khoảng trắng thừa (nhiều cách → 1)", def: true },
          { kind: "check", key: "splitTables", label: "Sửa bảng tách đôi / nhảy trang trống", def: false },
          {
            kind: "select",
            key: "style",
            label: "Kiểu ngoặc kép",
            options: [
              ["curly", "Dấu móc “...” (VB Hành chính)"],
              ["straight", "Dấu nháy \"...\" (VB Đảng)"],
            ],
            def: "curly",
          },
        ],
        actions: [
          { label: "Sửa lỗi đã chọn", task: "word_fix", primary: true, fields: ["lineBreaks", "whitespace", "splitTables"] },
          { label: "Đổi ngoặc kép", task: "word_quotes", fields: ["style"] },
        ],
      },
      {
        id: "word-security",
        title: "Bảo mật - Thông tin",
        description: "Tác giả, tiêu đề, xoá thông tin cá nhân, khoá chỉ xem.",
        family: "word",
        fields: SECURITY_FIELDS("Chỉ khoá đầu trang/chân trang (vẫn sửa nội dung chính)"),
        actions: [{ label: "Áp dụng", task: "word_security", primary: true }],
      },
    ],
  },
  {
    id: "excel",
    title: "Excel",
    icon: "",
    panels: [
      {
        id: "excel-page-numbers",
        title: "Số trang Excel",
        description: "Thêm hoặc xoá số trang ở đầu trang/chân trang khi in.",
        family: "excel",
        fields: [
          { kind: "select", key: "position", label: "Vị trí", options: POSITIONS, def: "bottom_center" },
          {
            kind: "select",
            key: "format",
            label: "Định dạng",
            options: [
              ["trang_n_of_total", "Trang 1 / n"],
              ["trang_n", "Trang 1"],
              ["n_of_total", "1 / n"],
              ["arabic", "1, 2, 3..."],
            ],
            def: "trang_n_of_total",
          },
          { kind: "font", key: "font", label: "Font", def: "Times New Roman" },
          { kind: "select", key: "fontSize", label: "Cỡ", options: FONT_SIZES.slice(0, 7), def: "11", numeric: true },
          { kind: "number", key: "distanceCm", label: "Cách mép", def: 0.65, step: 0.05, min: 0, unit: "cm" },
          { kind: "check", key: "allSheets", label: "Áp dụng tất cả các Sheet", def: true },
          { kind: "check", key: "differentFirst", label: "Trang đầu khác biệt", def: false },
        ],
        actions: [
          { label: "Thêm số trang", task: "excel_page_numbers", primary: true, build: (v) => ({ ...v, remove: false }) },
          { label: "Xoá số trang", task: "excel_page_numbers", danger: true, build: (v) => ({ ...v, remove: true }) },
        ],
      },
      {
        id: "excel-print",
        title: "Trang in Excel",
        description: "Hướng giấy, khổ giấy, thu phóng vừa trang, lề, căn giữa, lặp dòng tiêu đề.",
        family: "excel",
        fields: [
          {
            kind: "select",
            key: "orientation",
            label: "Hướng giấy",
            options: [["", "Giữ nguyên hướng giấy"], ["landscape", "Khổ ngang (Landscape)"], ["portrait", "Khổ dọc (Portrait)"]],
            def: "",
            nullValue: "",
          },
          { kind: "select", key: "paper", label: "Khổ giấy", options: [["keep", "Giữ nguyên"], ["a4", "A4"], ["a3", "A3"]], def: "a4" },
          {
            kind: "select",
            key: "fit",
            label: "Thu phóng",
            options: [
              ["auto_fill_width", "Vừa khít chiều ngang (tự tính theo vùng có dữ liệu)"],
              ["fit_columns", "Dồn mọi cột vào 1 trang ngang (chỉ thu nhỏ)"],
              ["fit_rows", "Dồn mọi dòng vào 1 trang dọc"],
              ["fit_sheet", "Dồn cả sheet vào 1 trang"],
              ["actual", "100% (kích thước thực)"],
              ["keep", "Giữ nguyên thu phóng hiện tại"],
            ],
            def: "auto_fill_width",
          },
          {
            kind: "margins",
            key: "margins",
            label: "Lề (cm)",
            def: { top: 0, bottom: 0, left: 0, right: 0 },
            presets: [
              { label: "Về 0", value: { top: 0, bottom: 0, left: 0, right: 0 } },
              { label: "Chuẩn A4", value: { top: 1, bottom: 1, left: 0.8, right: 0.8 } },
            ],
          },
          { kind: "check", key: "headerFooterZero", label: "Đưa lề đầu trang/chân trang về 0 (khi không đánh số trang)", def: false },
          { kind: "check", key: "centerHorizontally", label: "Căn giữa theo chiều ngang", def: true },
          { kind: "check", key: "centerVertically", label: "Căn giữa theo chiều dọc", def: false },
          { kind: "check", key: "useTitleRows", label: "Lặp lại dòng tiêu đề ở mỗi trang in", def: false },
          { kind: "text", key: "titleRows", label: "Dòng tiêu đề", def: "1:1", hint: "1:1 lặp dòng 1; 2:5 lặp dòng 2–5; để trống để xoá." },
          { kind: "check", key: "allSheets", label: "Áp dụng tất cả các Sheet", def: true },
        ],
        actions: [
          { label: "Áp dụng trang in", task: "excel_print_setup", primary: true },
          { label: "Khôi phục mặc định in", task: "excel_reset_print", danger: true, build: (v) => ({ all_sheets: v["allSheets"] }) },
        ],
      },
      {
        id: "excel-dates",
        title: "Ngày tháng - Dọn file",
        description: "Chuẩn hoá ngày dd/mm/yyyy; xoá tên vùng ẩn/bị lỗi và kiểu định dạng thừa làm file nặng, chậm.",
        family: "excel",
        fields: [
          { kind: "check", key: "hiddenNames", label: "Xoá tên vùng ẩn", def: true },
          { kind: "check", key: "brokenNames", label: "Xoá tên vùng bị lỗi", def: true },
          { kind: "check", key: "unusedStyles", label: "Xoá kiểu định dạng thừa không dùng", def: true },
        ],
        actions: [
          { label: "Ngày tháng → dd/mm/yyyy", task: "excel_normalize_dates", fields: [] },
          { label: "Dọn file", task: "excel_cleanup", primary: true },
        ],
      },
      {
        id: "excel-security",
        title: "Bảo mật - Thông tin",
        description: "Tác giả, tiêu đề, xoá thông tin cá nhân, khoá sheet/workbook.",
        family: "excel",
        fields: SECURITY_FIELDS("Chỉ khoá cấu trúc workbook (không thêm/xoá sheet)"),
        actions: [{ label: "Áp dụng", task: "excel_security", primary: true }],
      },
    ],
  },
  {
    id: "chung",
    title: "Đổi mã - Dọn tệp",
    icon: "",
    panels: [
      {
        id: "encoding",
        title: "Đổi bảng mã tiếng Việt",
        description: "Đổi toàn bộ chữ trong file Word, Excel hoặc TXT giữa TCVN3, VNI, Unicode... kèm đổi font.",
        family: "any",
        fields: [
          { kind: "select", key: "from", label: "Từ bảng mã", options: ENCODINGS, def: "tcvn3" },
          { kind: "select", key: "to", label: "Sang bảng mã", options: ENCODINGS, def: "unicode" },
          { kind: "check", key: "changeFont", label: "Đổi font theo bảng mã (.VnTime → Times New Roman...)", def: true },
          { kind: "font", key: "unicodeFont", label: "Font Unicode", def: "Times New Roman" },
        ],
        actions: [{ label: "Đổi bảng mã", task: "convert_encoding", primary: true }],
      },
      {
        id: "case",
        title: "Chữ hoa - thường",
        description: "Đổi chữ hoa/thường cho toàn bộ chữ trong file (Unicode).",
        family: "any",
        fields: [{ kind: "select", key: "mode", label: "Kiểu", options: CASE_MODES, def: "sentence" }],
        actions: [{ label: "Đổi chữ hoa/thường", task: "change_case", primary: true }],
      },
      {
        id: "macros",
        title: "Gỡ mã lệnh tự động (diệt virus ẩn trong tệp Office)",
        description: "Gỡ toàn bộ mã lệnh tự động: .docm → .docx, .xlsm → .xlsx. Dùng khi tệp nhiễm virus ẩn trong tệp Office.",
        family: "any",
        fields: [],
        actions: [{ label: "Gỡ mã lệnh tự động", task: "remove_macros", primary: true }],
        note: "Áp dụng cho cả tệp Word và Excel có mã lệnh tự động.",
      },
    ],
  },
];

/** Giá trị mặc định của một bảng. */
export function defaultValues(panel: Panel): Values {
  const values: Values = {};
  for (const field of panel.fields) {
    switch (field.kind) {
      case "select":
        values[field.key] = field.def;
        break;
      case "number":
      case "text":
      case "check":
      case "font":
        values[field.key] = field.def;
        break;
      case "password":
        values[field.key] = "";
        break;
      case "margins":
        values[field.key] = { ...field.def };
        break;
    }
  }
  return values;
}

/** Chuyển giá trị thô của biểu mẫu sang kiểu đúng (số, null). */
export function normalizeValues(panel: Panel, raw: Values): Values {
  const out: Values = {};
  for (const field of panel.fields) {
    const value: unknown = raw[field.key];
    if (field.kind === "select") {
      const text: string = String(value ?? field.def);
      if (field.nullValue !== undefined && text === field.nullValue) {
        out[field.key] = null;
      } else {
        out[field.key] = field.numeric === true ? Number(text) : text;
      }
    } else if (field.kind === "number") {
      const n: number = Number(value);
      out[field.key] = Number.isFinite(n) ? n : field.def;
    } else if (field.kind === "check") {
      out[field.key] = value === true;
    } else if (field.kind === "margins") {
      const m = (value ?? field.def) as Partial<MarginsValue>;
      const num = (x: unknown, d: number): number => (Number.isFinite(Number(x)) ? Number(x) : d);
      out[field.key] = {
        top: num(m.top, field.def.top),
        bottom: num(m.bottom, field.def.bottom),
        left: num(m.left, field.def.left),
        right: num(m.right, field.def.right),
      };
    } else {
      out[field.key] = String(value ?? "");
    }
  }
  return out;
}

/** JSON `OfficeTask` cho một nút. */
export function buildTask(panel: Panel, action: Action, raw: Values): Values {
  const values: Values = normalizeValues(panel, raw);
  if (action.build !== undefined) {
    return { kind: action.task, ...action.build(values) };
  }
  const keys: readonly string[] = action.fields ?? panel.fields.map((f) => f.key);
  const params: Values = {};
  for (const key of keys) {
    params[key] = values[key];
  }
  return { kind: action.task, ...params };
}

const WORD_EXT: readonly string[] = ["docx", "docm", "dotx", "dotm"];
const EXCEL_EXT: readonly string[] = ["xlsx", "xlsm", "xltx", "xltm", "xlam"];
const TEXT_EXT: readonly string[] = ["txt", "csv", "md", "srt", "html", "htm"];

function extension(path: string): string {
  const name: string = path.split(/[\\/]/).pop() ?? "";
  const dot: number = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

/** File (không phải thư mục) có dùng được cho nhóm việc không. Thư mục: luôn gửi, lõi tự lọc. */
export function fileMatches(task: string, path: string, isDir: boolean): boolean {
  if (isDir) {
    return true;
  }
  const ext: string = extension(path);
  if (task === "convert_encoding" || task === "change_case") {
    return WORD_EXT.includes(ext) || EXCEL_EXT.includes(ext) || TEXT_EXT.includes(ext);
  }
  if (task === "remove_macros") {
    return WORD_EXT.includes(ext) || EXCEL_EXT.includes(ext);
  }
  if (task.startsWith("excel_")) {
    return EXCEL_EXT.includes(ext);
  }
  return WORD_EXT.includes(ext);
}

/** Đuôi file mở được trong hộp chọn file theo nhóm. */
export function dialogExtensions(family: Family): string[] {
  if (family === "word") {
    return [...WORD_EXT];
  }
  if (family === "excel") {
    return [...EXCEL_EXT];
  }
  return [...WORD_EXT, ...EXCEL_EXT, ...TEXT_EXT];
}
