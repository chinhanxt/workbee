// Logic thuần (không DOM) cho các màn hình văn bản hành chính: trộn thư, thể thức NĐ30, mẫu văn bản.

/** Khoá so khớp tên trường với tên cột, giống `field_key` của lõi Rust: thường hoá, `_` thành cách. */
export function fieldKey(name: string): string {
  return name
    .trim()
    .replace(/^"+|"+$/g, "")
    .replace(/_/g, " ")
    .split(/\s+/)
    .filter((p) => p !== "")
    .join(" ")
    .toLowerCase();
}

/** Thư mục chứa file (giữ kiểu dấu phân cách của hệ điều hành). */
export function dirName(path: string): string {
  const index: number = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return index > 0 ? path.slice(0, index) : path;
}

export function joinPath(dir: string, name: string): string {
  const sep: string = dir.includes("\\") && !dir.includes("/") ? "\\" : "/";
  return dir.endsWith(sep) ? `${dir}${name}` : `${dir}${sep}${name}`;
}

export function extensionOf(path: string): string {
  const name: string = path.split(/[\\/]/).pop() ?? "";
  const dot: number = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

export const DATA_EXTENSIONS: readonly string[] = ["xlsx", "xlsm", "csv"];
export const WORD_EXTENSIONS: readonly string[] = ["docx", "docm", "dotx", "dotm"];

/** Mẫu tên file mặc định: STT (nếu có) và cột tên đầu tiên giống họ tên. */
export function defaultPattern(columns: readonly string[]): string {
  const keys: string[] = columns.map(fieldKey);
  const parts: string[] = [];
  const stt: number = keys.findIndex((k) => k === "stt" || k === "số tt" || k === "tt");
  if (stt >= 0) parts.push(`{{${columns[stt]!}}}`);
  const name: number = keys.findIndex((k) => k.includes("tên") || k.includes("ten"));
  if (name >= 0) parts.push(`{{${columns[name]!}}}`);
  if (parts.length === 0 && columns.length > 0) parts.push(`{{${columns[0]!}}}`);
  return parts.join(" - ");
}

export interface FieldInfo {
  name: string;
  filter: string | null;
  matched: boolean | null;
}

/** Tên trường thiếu cột dữ liệu (không lặp). */
export function missingFields(fields: readonly FieldInfo[]): string[] {
  return [...new Set(fields.filter((f) => f.matched === false).map((f) => f.name))];
}

export const FILTER_LABELS: Record<string, string> = {
  chu: "đọc số thành chữ",
  ngay: "ngày ... tháng ... năm",
  hoa: "CHỮ HOA",
  thuong: "chữ thường",
};

export type Level = "lỗi" | "cảnh báo" | "gợi ý";

export interface Issue {
  code: string;
  level: Level;
  location: string;
  message: string;
  fixable: boolean;
}

/** Nhóm vấn đề theo mức, giữ thứ tự lỗi → cảnh báo → gợi ý. */
export function groupIssues(issues: readonly Issue[]): [Level, Issue[]][] {
  const order: Level[] = ["lỗi", "cảnh báo", "gợi ý"];
  return order.map((level) => [level, issues.filter((i) => i.level === level)] as [Level, Issue[]]).filter(([, list]) => list.length > 0);
}

/** Trường của mẫu văn bản → nhãn hiển thị. */
export const TEMPLATE_FIELD_LABELS: Record<string, string> = {
  coQuanChuQuan: "Cơ quan chủ quản (nếu có)",
  coQuanBanHanh: "Cơ quan ban hành",
  vietTatCoQuan: "Viết tắt cơ quan (UBND, STC...)",
  so: "Số văn bản",
  diaDanh: "Địa danh",
  ngay: "Ngày (dd/mm/yyyy, trống = hôm nay)",
  trichYeu: "Trích yếu nội dung",
  kinhGui: "Kính gửi / Nơi được cử đến",
  nguoiKy: "Người ký",
  chucVu: "Chức vụ người ký",
  quyenHan: "Thẩm quyền ký",
};

/** Trường về cơ quan được nhớ giữa các lần dùng. */
export const REMEMBERED_FIELDS: readonly string[] = ["coQuanChuQuan", "coQuanBanHanh", "vietTatCoQuan", "diaDanh", "nguoiKy", "chucVu", "quyenHan"];

export const QUYEN_HAN: readonly (readonly [string, string])[] = [
  ["", "Ký trực tiếp"],
  ["TM.", "TM. (thay mặt tập thể)"],
  ["KT.", "KT. (ký thay)"],
  ["Q.", "Q. (quyền)"],
  ["TL.", "TL. (thừa lệnh)"],
  ["TUQ.", "TUQ. (thừa uỷ quyền)"],
];

/** Chỉ giữ các trường cần nhớ. */
export function pickRemembered(values: Record<string, string>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const key of REMEMBERED_FIELDS) {
    const v: string | undefined = values[key];
    if (v !== undefined && v !== "") out[key] = v;
  }
  return out;
}
