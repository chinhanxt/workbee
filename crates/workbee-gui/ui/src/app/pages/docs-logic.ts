// Logic thuần (không DOM) cho các trang PDF, OCR, So sánh văn bản, Đổi tên — để kiểm thử được.
import { extensionOf } from "../lib/ipc";

// ------------------------------------------------------------------ PDF

/** Kết quả nén đọc từ thông điệp của lõi: "2,3 MB → 640 KB (giảm 72%, Workbee)". */
export interface CompressInfo {
  before: string;
  after: string;
  percent: number;
  method: string;
}

export function parseCompressMessage(message: string): CompressInfo | null {
  const match: RegExpMatchArray | null = message.match(/^(.+?) → (.+?) \(giảm (\d+)%, ([^,)]+)/);
  if (match === null) return null;
  return { before: match[1]!, after: match[2]!, percent: Number(match[3]), method: match[4]!.trim() };
}

/** Dung lượng dạng chữ của lõi ("2,3 MB", "640 KB") ra byte, để cộng tổng. */
export function sizeToBytes(text: string): number {
  const match: RegExpMatchArray | null = text.trim().match(/^([\d.,]+)\s*(KB|MB|GB)$/i);
  if (match === null) return 0;
  const value: number = Number(match[1]!.replace(",", "."));
  const unit: string = match[2]!.toUpperCase();
  return Math.round(value * (unit === "GB" ? 1024 ** 3 : unit === "MB" ? 1024 ** 2 : 1024));
}

/** Byte ra chữ kiểu lõi (dấu phẩy thập phân). */
export function humanSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1).replace(".", ",")} MB`;
  return `${Math.ceil(bytes / 1024)} KB`;
}

/** File có thuộc danh sách đuôi không (thư mục luôn nhận: lõi tự lọc). */
export function hasExtension(path: string, isDir: boolean, extensions: readonly string[]): boolean {
  return isDir || extensions.includes(extensionOf(path));
}

/** Cỡ chữ chữ chìm trên trang thu nhỏ: cỡ pt người dùng nhập theo tỉ lệ, trống thì tự vừa theo độ dài chữ. */
export function watermarkPreviewSize(text: string, fontSize: number | null, pageWidthPx: number): number {
  const length: number = Math.max(1, [...text].length);
  if (fontSize !== null && fontSize > 0) return Math.max(6, (fontSize / 595) * pageWidthPx);
  // Đường chéo trang A4 ≈ 1,22 lần chiều rộng; chữ hoa rộng ≈ 0,62 cỡ chữ.
  return Math.max(8, Math.min(pageWidthPx * 0.28, (pageWidthPx * 1.05) / (length * 0.62)));
}

// ------------------------------------------------------------------ OCR

export interface HintSegment {
  code: boolean;
  text: string;
}

/** Tách hướng dẫn cài thành các đoạn chữ/lệnh (lệnh nằm trong dấu `...`) và danh sách lệnh để sao chép. */
export function extractCommands(hint: string): { segments: HintSegment[]; commands: string[] } {
  const segments: HintSegment[] = [];
  const commands: string[] = [];
  hint.split(/(`[^`]+`)/).forEach((piece) => {
    if (piece === "") return;
    if (piece.startsWith("`") && piece.endsWith("`") && piece.length > 2) {
      const command: string = piece.slice(1, -1);
      commands.push(command);
      segments.push({ code: true, text: command });
    } else {
      segments.push({ code: false, text: piece });
    }
  });
  return { segments, commands };
}

/** Liên kết http(s) đầu tiên trong chữ (để thành nút mở trang tải). */
export function firstUrl(text: string): string | null {
  const match: RegExpMatchArray | null = text.match(/https?:\/\/[^\s)"]+[^\s)".,]/);
  return match === null ? null : match[0];
}

// ------------------------------------------------------------------ So sánh

export interface Part {
  kind: "same" | "added" | "removed";
  text: string;
}

export interface Block {
  kind: "same" | "added" | "removed" | "changed";
  a?: string;
  b?: string;
  parts?: Part[];
  count?: number;
}

export interface CompareReply {
  stats: { added: number; removed: number; changedParagraphs: number; same: number; wordsAdded: number; wordsRemoved: number };
  blocks: Block[];
}

/** Chữ bên A (cũ) và bên B (mới) của một khối. */
export function sides(block: Block): { left: Part[]; right: Part[] } {
  switch (block.kind) {
    case "same":
      return { left: [{ kind: "same", text: block.b ?? block.a ?? "" }], right: [{ kind: "same", text: block.b ?? block.a ?? "" }] };
    case "added":
      return { left: [], right: [{ kind: "added", text: block.b ?? "" }] };
    case "removed":
      return { left: [{ kind: "removed", text: block.a ?? "" }], right: [] };
    case "changed": {
      const parts: Part[] = block.parts ?? [];
      return { left: parts.filter((p) => p.kind !== "added"), right: parts.filter((p) => p.kind !== "removed") };
    }
  }
}

/** Mọi mẩu của khối theo kiểu hợp nhất. */
export function unified(block: Block): Part[] {
  switch (block.kind) {
    case "same":
      return [{ kind: "same", text: block.b ?? block.a ?? "" }];
    case "added":
      return [{ kind: "added", text: block.b ?? "" }];
    case "removed":
      return [{ kind: "removed", text: block.a ?? "" }];
    case "changed":
      return block.parts ?? [];
  }
}

/** Đường dẫn mặc định cho bản so sánh: cạnh bản B, thêm "-so-sanh", đuôi .docx. */
export function comparisonPath(b: string): string {
  const sep: string = b.includes("\\") ? "\\" : "/";
  const parts: string[] = b.split(/[\\/]/);
  const name: string = parts.pop() ?? "so-sanh";
  const dot: number = name.lastIndexOf(".");
  const stem: string = dot > 0 ? name.slice(0, dot) : name;
  return [...parts, `${stem}-so-sanh.docx`].join(sep);
}

// ------------------------------------------------------------------ Đổi tên

export interface RenameRules {
  template: string;
  start: number;
  step: number;
  pad: number;
  dateFormat: "ymd" | "dmy";
  find: string;
  replace: string;
  regex: boolean;
  ignoreCase: boolean;
  removeDiacritics: boolean;
  spaces: "keep" | "dash" | "underscore" | "remove";
  case: "keep" | "upper" | "lower" | "title" | "sentence";
  sort: "name" | "date" | "none";
}

export const DEFAULT_RULES: RenameRules = {
  template: "{ten}",
  start: 1,
  step: 1,
  pad: 0,
  dateFormat: "ymd",
  find: "",
  replace: "",
  regex: false,
  ignoreCase: false,
  removeDiacritics: false,
  spaces: "keep",
  case: "keep",
  sort: "name",
};

/** Số nguyên không âm (sai hoặc âm thì dùng `fallback`). */
export function toCount(value: number, fallback: number): number {
  return Number.isFinite(value) && value >= 0 ? Math.floor(value) : fallback;
}

/** Chèn `token` vào `text` tại vùng chọn [start, end); trả chữ mới và vị trí con trỏ sau token. */
export function insertToken(text: string, token: string, start: number, end: number): { text: string; caret: number } {
  const from: number = Math.max(0, Math.min(start, text.length));
  const to: number = Math.max(from, Math.min(end, text.length));
  return { text: text.slice(0, from) + token + text.slice(to), caret: from + token.length };
}
