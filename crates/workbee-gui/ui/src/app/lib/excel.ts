// Logic thuần của trang Excel nâng cao (không gọi Tauri, test được bằng vitest).
import type { IconName } from "../icons";

export type OutputMode = "new_file" | "overwrite";

export interface ColumnInfo {
  letter: string;
  header: string;
  sample: string[];
}

export interface SheetSummary {
  name: string;
  state: string;
  hidden: boolean;
  rows: number;
  columns: ColumnInfo[];
}

export interface ColumnResult {
  output: string | null;
  message: string;
  warnings: string[];
  duplicates: { value: string; rows: number[] }[];
  invalid: string[];
}

export interface ColumnOp {
  id: string;
  title: string;
  description: string;
  icon: IconName;
  /** Việc không cần chọn cột (xoá dòng trống xét cả vùng dữ liệu). */
  noColumn?: boolean;
  /** Việc thêm cột mới (cho phép đặt tiêu đề). */
  newColumn?: boolean;
}

export const COLUMN_OPS: readonly ColumnOp[] = [
  { id: "split_name", title: "Tách họ tên", description: "Thêm 3 cột Họ, Đệm, Tên ngay sau cột họ tên.", icon: "person" },
  { id: "join", title: "Ghép cột", description: "Ghép nhiều cột thành một cột mới.", icon: "call_merge", newColumn: true },
  { id: "number_words", title: "Đọc số thành chữ", description: "Thêm cột “Bằng chữ” sau cột số tiền.", icon: "functions", newColumn: true },
  { id: "proper_name", title: "Chuẩn hoá họ tên", description: "Bỏ khoảng trắng thừa, viết hoa đầu mỗi từ.", icon: "badge" },
  { id: "phone", title: "Chuẩn hoá SĐT", description: "+84 → 0, bỏ dấu cách và dấu chấm, báo số sai.", icon: "call" },
  { id: "age", title: "Tuổi / thâm niên", description: "Số năm tròn tính từ cột ngày.", icon: "cake", newColumn: true },
  { id: "duplicates", title: "Tô ô trùng", description: "Tô vàng giá trị trùng (CCCD, mã…) và liệt kê.", icon: "content_copy" },
  { id: "remove_empty_rows", title: "Xoá dòng trống", description: "Xoá dòng trống hoàn toàn trong vùng dữ liệu.", icon: "playlist_remove", noColumn: true },
];

export interface ColumnForm {
  file: string;
  sheet: string;
  column: string;
  headerRow: number;
  op: string;
  joinColumns: string[];
  separator: string;
  currency: boolean;
  chan: boolean;
  at: string;
  header: string;
  output: OutputMode;
}

/** Tham số `xl_column` từ biểu mẫu. */
export function columnArgs(s: ColumnForm): Record<string, unknown> {
  const options: Record<string, unknown> = {};
  if (s.op === "join") {
    options["columns"] = s.joinColumns;
    options["separator"] = s.separator;
  }
  if (s.op === "number_words") {
    options["currency"] = s.currency;
    options["chan"] = s.chan;
  }
  if (s.op === "age" && s.at.trim() !== "") options["at"] = s.at.trim();
  if (s.header.trim() !== "") options["header"] = s.header.trim();
  return { path: s.file, sheet: s.sheet, column: s.column, headerRow: s.headerRow, op: s.op, options, output: s.output };
}

/** Dung lượng dễ đọc kiểu Việt Nam (dấu phẩy thập phân). */
export function humanSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / 1048576).toFixed(1).replace(".", ",")} MB`;
  return `${Math.ceil(bytes / 1024)} KB`;
}

/** Phần trăm dung lượng giảm được (0–100, làm tròn); file to hơn thì 0. */
export function savedPercent(before: number, after: number): number {
  if (before <= 0 || after >= before) return 0;
  return Math.round(((before - after) / before) * 100);
}

/** Từ khoá tiêu đề cột hợp với từng việc (so không dấu), để chọn sẵn đúng cột. */
const COLUMN_HINTS: Record<string, RegExp> = {
  split_name: /ho\s*(va)?\s*ten|^ten\b|ho ten|name/,
  proper_name: /ho\s*(va)?\s*ten|^ten\b|ho ten|name/,
  phone: /sdt|so dien thoai|dien thoai|di dong|phone|mobile/,
  number_words: /so tien|thanh tien|tien|luong|tong|amount/,
  age: /ngay sinh|nam sinh|ngay vao|ngay|date/,
  duplicates: /cccd|cmnd|dinh danh|ma\b|ma so|so hieu|id\b/,
};

function foldVi(text: string): string {
  return text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/g, "d").replace(/Đ/g, "D").toLowerCase().trim();
}

/** Cột nên chọn sẵn cho việc `op`: tiêu đề khớp từ khoá của việc, không có thì cột đầu tiên có tiêu đề. */
export function suggestColumn(sheet: SheetSummary | undefined, op: string): string {
  const hint: RegExp | undefined = COLUMN_HINTS[op];
  const match = hint ? sheet?.columns.find((c) => hint.test(foldVi(c.header))) : undefined;
  return match?.letter ?? firstNamedColumn(sheet);
}

/** Cột đầu tiên có tiêu đề, để chọn sẵn. */
export function firstNamedColumn(sheet: SheetSummary | undefined): string {
  return sheet?.columns.find((c) => c.header !== "")?.letter ?? sheet?.columns[0]?.letter ?? "A";
}

export const EXCEL_EXT: readonly string[] = ["xlsx", "xlsm", "xltx", "xltm"];
export const OFFICE_EXT: readonly string[] = ["docx", "docm", "dotx", "dotm", "xlsx", "xlsm", "xltx", "xltm", "pptx", "pptm", "ppsx", "potx"];
