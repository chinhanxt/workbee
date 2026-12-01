// Chuyển đổi tệp (lõi workbee-core): việc hợp lệ cho tệp đã chọn, chạy việc, theo dõi tiến trình và lịch sử.
// Dùng chung cho trang "Chuyển đổi tệp" của cửa sổ chính và cửa sổ Khay.
import { listen } from "@tauri-apps/api/event";
import { signal } from "@preact/signals";
import type { WheelItem, WheelPayload } from "../../menu-types";
import type { HistoryEntry, JobSnapshot } from "../../recent";
import type { IconName } from "../icons";
import { call, errorText } from "./ipc";

export type { WheelItem, WheelPayload, HistoryEntry, JobSnapshot };

/** Việc chuyển đổi đang chạy (từ bất kỳ cửa sổ nào), `null` khi rảnh. */
export const activeJob = signal<JobSnapshot | null>(null);
/** Lịch sử gần đây; `null` khi đang tải lần đầu. */
export const history = signal<HistoryEntry[] | null>(null);
export const historyError = signal<string | null>(null);

const HISTORY_LIMIT: number = 12;
let listening: boolean = false;
// WHY đếm sự kiện: ảnh chụp `active_job` đọc chậm không được ghi đè sự kiện mới hơn tới trong lúc chờ.
let eventCount: number = 0;

export async function refreshHistory(): Promise<void> {
  const before: number = eventCount;
  try {
    const [job, entries] = await Promise.all([
      call<JobSnapshot | null>("active_job"),
      call<HistoryEntry[]>("recent_history", { limit: HISTORY_LIMIT }),
    ]);
    if (eventCount === before) activeJob.value = job;
    history.value = entries;
    historyError.value = null;
  } catch (error: unknown) {
    historyError.value = errorText(error);
    history.value = history.value ?? [];
  }
}

/** Lắng nghe tiến trình việc chuyển đổi (gọi một lần mỗi cửa sổ). */
export function listenConversion(): void {
  if (listening) return;
  listening = true;
  void listen<JobSnapshot>("job-update", (event) => {
    eventCount += 1;
    activeJob.value = event.payload;
  });
  void listen<JobSnapshot>("job-finished", () => {
    eventCount += 1;
    activeJob.value = null;
    void refreshHistory();
  });
  void refreshHistory();
}

export function menuPayload(paths: readonly string[]): Promise<WheelPayload> {
  return call<WheelPayload>("menu_payload", { paths });
}

export function runAction(id: string, paths: readonly string[]): Promise<number> {
  return call<number>("run_action", { id, paths });
}

export function cancelConversion(id: number): Promise<boolean> {
  return call<boolean>("cancel_job", { id });
}

export function openOutput(path: string): Promise<void> {
  return call<void>("open_output_directory", { path });
}

export async function clearHistory(): Promise<void> {
  await call<void>("clear_history");
  await refreshHistory();
}

// ------------------------------------------------------------------ Icon và màu theo việc

const AUDIO_EXT: readonly string[] = ["mp3", "m4a", "wav", "flac", "ogg", "opus", "aac"];

const OFFICE_ICON: Record<string, IconName> = {
  pdf: "picture_as_pdf",
  nd30: "fact_check",
  "print-a4": "print",
  dates: "calendar_month",
  "tcvn3-unicode": "translate",
  "vni-unicode": "translate",
  "clean-info": "shield",
  "remove-macros": "pest_control",
};

/** Icon cho một việc theo id ổn định của lõi (`convert:webp`, `media:mp3`, `office:pdf`...). */
export function actionIcon(id: string): IconName {
  const [kind = "", arg = ""] = id.split(":");
  switch (kind) {
    case "convert":
      return arg === "pdf" ? "picture_as_pdf" : "image";
    case "merge":
      return "picture_as_pdf";
    case "compress":
    case "compress-media":
      return "compress";
    case "strip":
      return "visibility_off";
    case "resize":
      return "photo_size_select_large";
    case "text":
      return arg === "md" ? "text_snippet" : "description";
    case "media":
      return arg === "gif" ? "movie" : AUDIO_EXT.includes(arg) ? "audio_file" : "video_file";
    case "cut":
      return "content_cut";
    case "speed":
      return "speed";
    case "pdf-to-text":
    case "pdf-to-markdown":
      return "text_snippet";
    case "archive":
      return "folder_zip";
    case "extract":
      return arg === "" ? "unarchive" : "music_note";
    case "office":
      return OFFICE_ICON[arg] ?? "description";
    default:
      return "bolt";
  }
}

export type ActionTone = "blue" | "green" | "red" | "yellow" | "teal" | "gray" | "purple";

/** Nhóm màu của việc (khớp bảng màu `data-tone` trong shell.css). */
export function actionTone(id: string): ActionTone {
  const [kind = "", arg = ""] = id.split(":");
  if (kind === "office") return arg === "pdf" ? "red" : "green";
  if (kind === "convert") return arg === "pdf" ? "red" : "yellow";
  if (kind === "merge" || kind === "pdf-to-text" || kind === "pdf-to-markdown") return "red";
  if (kind === "media" || kind === "cut" || kind === "speed" || (kind === "extract" && arg !== "")) return "purple";
  if (kind === "text") return "blue";
  if (kind === "archive" || kind === "extract") return "gray";
  return "teal";
}

/** Việc thường trước công cụ, việc gợi ý lên đầu nhóm. */
export function splitActions(items: readonly WheelItem[]): { convert: WheelItem[]; tools: WheelItem[] } {
  const ordered: WheelItem[] = [...items].sort((a, b) => Number(b.is_suggested) - Number(a.is_suggested));
  return { convert: ordered.filter((i) => !i.is_tool), tools: ordered.filter((i) => i.is_tool) };
}

/** Một dòng giải thích dưới tên việc, để người dùng văn phòng biết nên chọn gì. */
const FORMAT_HINTS: Record<string, string> = {
  pdf: "Gửi, in, nộp hồ sơ",
  png: "Ảnh nét, nền trong suốt",
  jpg: "Ảnh chụp, nhẹ, dùng mọi nơi",
  jpeg: "Ảnh chụp, nhẹ, dùng mọi nơi",
  webp: "Nhẹ hơn JPG, đăng web/Zalo",
  avif: "Nhẹ nhất, máy mới mới mở được",
  gif: "Ảnh động, ít màu",
  tiff: "Lưu trữ, in ấn chất lượng cao",
  bmp: "Ảnh thô, dung lượng lớn",
  mp3: "Âm thanh phổ biến nhất",
  m4a: "Âm thanh nhẹ, nghe trên điện thoại",
  wav: "Âm thanh gốc, không nén",
  flac: "Âm thanh nén không mất chất lượng",
  ogg: "Âm thanh mở, nhẹ",
  opus: "Ghi âm giọng nói rất nhẹ",
  mp4: "Video xem được mọi nơi",
  mkv: "Video nhiều phụ đề, âm thanh",
  webm: "Video cho web",
  mov: "Video cho máy Apple",
  avi: "Video cho máy cũ",
  zip: "Nén gửi kèm email",
  "7z": "Nén nhỏ nhất",
  "tar.gz": "Nén cho máy Linux",
  txt: "Chỉ lấy chữ",
  md: "Chữ có định dạng nhẹ",
  docx: "Mở bằng Word",
  html: "Trang web",
  csv: "Mở bằng Excel",
};

const TOOL_HINTS: Array<[RegExp, string]> = [
  [/nén|compress/i, "Giảm dung lượng, giữ định dạng"],
  [/cỡ|resize/i, "Thu nhỏ kích thước ảnh"],
  [/metadata|thông tin|sạch/i, "Xoá thông tin máy chụp, vị trí"],
  [/gộp|merge/i, "Ghép nhiều ảnh thành một PDF"],
  [/giải nén|extract/i, "Bung tệp ra thư mục cạnh tệp nén"],
];

export function actionHint(label: string): string {
  const key: string = label.trim().toLowerCase().replace(/^(sang|nén thành)\s+/, "");
  if (FORMAT_HINTS[key] !== undefined) return FORMAT_HINTS[key]!;
  return TOOL_HINTS.find(([re]) => re.test(label))?.[1] ?? "";
}
