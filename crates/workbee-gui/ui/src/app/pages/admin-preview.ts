// Logic thuần cho phần xem trước của Trộn thư và Mẫu văn bản (khớp cách lõi Rust dựng văn bản).
import { fieldKey } from "../../views/admin-logic";

/** Ký tự không được có trong tên tệp trên Windows. */
const FORBIDDEN = /[<>:"/\\|?*\u0000-\u001f]/g;

/** Thay {{Cột}}, {{Cột|hoa}}, «Cột» bằng giá trị dòng; dùng để xem trước tên tệp đầu tiên. */
export function previewFileName(pattern: string, columns: readonly string[], row: readonly string[]): string {
  const value = (name: string, filter: string | undefined): string => {
    const index: number = columns.findIndex((c) => fieldKey(c) === fieldKey(name));
    const raw: string = index >= 0 ? (row[index] ?? "") : "";
    if (filter === "hoa") return raw.toUpperCase();
    if (filter === "thuong") return raw.toLowerCase();
    return raw;
  };
  const replaced: string = pattern
    .replace(/\{\{\s*([^}|]+?)\s*(?:\|\s*(\w+)\s*)?\}\}/g, (_, name: string, filter: string | undefined) => value(name, filter))
    .replace(/«([^»]+)»/g, (_, name: string) => value(name, undefined));
  const clean: string = replaced.replace(FORBIDDEN, "-").replace(/\s+/g, " ").trim();
  return clean === "" ? "ban-ghi-1" : clean;
}

/** "ngày 05 tháng 02 năm 2026" theo NĐ30: ngày dưới 10 và tháng 1, 2 có số 0 ở trước. */
export function dateText(input: string, today: Date = new Date()): string {
  const match: RegExpMatchArray | null = input.trim().match(/^(\d{1,2})\/(\d{1,2})\/(\d{4})$/);
  const d: number = match ? Number(match[1]) : today.getDate();
  const m: number = match ? Number(match[2]) : today.getMonth() + 1;
  const y: number = match ? Number(match[3]) : today.getFullYear();
  const day: string = d < 10 ? `0${d}` : String(d);
  const month: string = m < 3 ? `0${m}` : String(m);
  return `ngày ${day} tháng ${month} năm ${y}`;
}

/** Giá trị trống thì thành chỗ chấm để điền sau (như lõi). */
export function dots(value: string | undefined, fallback: string): string {
  const v: string = (value ?? "").trim();
  return v === "" ? fallback : v;
}

/** "Số: 12/QĐ-UBND"; công văn không có tên loại: "Số: 12/UBND". */
export function numberLine(abbr: string, so: string | undefined, vietTat: string | undefined): string {
  const number: string = dots(so, "    ");
  const agency: string = dots(vietTat, "...");
  return abbr === "" ? `Số: ${number}/${agency}` : `Số: ${number}/${abbr}-${agency}`;
}

/** Dòng thẩm quyền ký (TM., KT., Q., TL., TUQ.) như lõi. */
export function authorityLines(values: Record<string, string>): string[] {
  const title: string = dots(values["chucVu"], "CHỨC VỤ NGƯỜI KÝ").toUpperCase();
  const agency: string = dots(values["coQuanBanHanh"], "TÊN CƠ QUAN").toUpperCase();
  switch ((values["quyenHan"] ?? "").trim()) {
    case "TM.":
      return [`TM. ${agency}`, title];
    case "KT.":
      return [`KT. ${title}`, `PHÓ ${title}`];
    case "Q.":
      return [`Q. ${title}`];
    case "TL.":
    case "TUQ.":
      return [`${values["quyenHan"]!.trim()} ${title}`, "CHỨC VỤ NGƯỜI KÝ"];
    default:
      return [title];
  }
}

/** Tên loại và trích yếu hiện ở giữa trang; công văn đặt trích yếu "V/v" dưới số ký hiệu nên không có. */
export function titleBlock(id: string, name: string, trichYeu: string | undefined): { title: string; summary: string } | null {
  const summary: string = dots(trichYeu, "trích yếu nội dung");
  if (id === "cong-van") return null;
  if (id === "quyet-dinh" || id === "to-trinh") return { title: name.toUpperCase(), summary: `Về việc ${summary}` };
  if (id === "giay-moi" || id === "giay-gioi-thieu" || id === "hop-dong") return { title: name.toUpperCase(), summary: trichYeu?.trim() ? summary : "" };
  return { title: name.toUpperCase(), summary };
}

/** Nơi nhận mặc định của từng mẫu (giống lõi). */
export function recipients(id: string): string[] {
  if (id === "quyet-dinh") return ["- Như Điều 3;", "- ...............;", "- Lưu: VT, ....."];
  if (id === "cong-van" || id === "to-trinh") return ["- Như trên;", "- ...............;", "- Lưu: VT, ....."];
  if (id === "giay-moi") return ["- Như trên;", "- Lưu: VT, ....."];
  if (id === "giay-gioi-thieu") return ["- Như trên;", "- Lưu: VT."];
  return ["- ...............;", "- ...............;", "- Lưu: VT, ....."];
}
