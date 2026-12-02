// Việc đang chạy (mỗi lúc một việc, khớp với cờ chạy ở lõi): tiến trình + kết quả từng file hiện dần.
import { listen } from "@tauri-apps/api/event";
import { signal } from "@preact/signals";
import { call, errorText, tool, type FileReport } from "./ipc";

export interface JobState {
  /** Trang sở hữu việc (để chỉ trang đó hiện kết quả). */
  owner: string;
  title: string;
  running: boolean;
  done: number;
  total: number;
  items: FileReport[];
  error: string | null;
  startedAt: number;
}

export const job = signal<JobState | null>(null);

/** Chữ trợ lý AI đang viết cho việc hiện tại (đổ dần theo sự kiện `ai-token`). */
export const aiText = signal<{ owner: string; text: string }>({ owner: "", text: "" });
/** Dòng trạng thái mới nhất của việc dài ("Đang đọc trang 2/5…"). */
export const jobLog = signal<string>("");

let listening: boolean = false;

function patch(update: Partial<JobState>): void {
  if (job.value !== null) job.value = { ...job.value, ...update };
}

/** Lắng nghe sự kiện tiến trình từ lõi (gọi một lần khi khởi động). */
export function listenJobEvents(): void {
  if (listening) return;
  listening = true;
  void listen<{ done: number; total: number }>("office-progress", (event) => {
    if (job.value?.running) patch({ done: event.payload.done, total: event.payload.total });
  });
  void listen<string>("ai-token", (event) => {
    if (job.value?.running && aiText.value.owner === job.value.owner) aiText.value = { owner: job.value.owner, text: aiText.value.text + event.payload };
  });
  void listen<string>("office-log", (event) => {
    if (job.value?.running) jobLog.value = event.payload;
  });
  void listen<FileReport>("office-item", (event) => {
    const current: JobState | null = job.value;
    if (current?.running) patch({ items: [...current.items, event.payload] });
  });
}

function begin(owner: string, title: string): void {
  jobLog.value = "";
  job.value = { owner, title, running: true, done: 0, total: 0, items: [], error: null, startedAt: Date.now() };
}

/** Chạy việc Word/Excel/đổi mã (`office_run`); trả danh sách kết quả, `null` nếu lỗi. */
export async function runOffice(owner: string, title: string, request: unknown): Promise<FileReport[] | null> {
  begin(owner, title);
  try {
    const reports: FileReport[] = await call<FileReport[]>("office_run", { request });
    patch({ running: false, items: reports, done: reports.length, total: reports.length });
    return reports;
  } catch (error: unknown) {
    patch({ running: false, error: errorText(error) });
    return null;
  }
}

/** Chạy công cụ mở rộng; kết quả từng file (nếu công cụ báo) hiện dần trong `job.items`. */
export async function runTool<T>(owner: string, title: string, name: string, args: unknown): Promise<T | null> {
  begin(owner, title);
  try {
    const result: T = await tool<T>(name, args);
    const reports: FileReport[] | null = asReports(result);
    patch({ running: false, ...(reports ? { items: reports, done: reports.length, total: reports.length } : {}) });
    return result;
  } catch (error: unknown) {
    patch({ running: false, error: errorText(error) });
    return null;
  }
}

/** Kết quả dạng danh sách FileReport (nhiều công cụ trả kiểu này). */
export function asReports(value: unknown): FileReport[] | null {
  if (!Array.isArray(value)) return null;
  return value.every((v) => typeof v === "object" && v !== null && "ok" in v && "input" in v) ? (value as FileReport[]) : null;
}

/** Chạy việc AI (`ai_tool`); chữ AI viết hiện dần trong `aiText`. Trả kết quả, `null` nếu lỗi. */
export async function runAi<T>(owner: string, title: string, name: string, args: unknown): Promise<T | null> {
  begin(owner, title);
  aiText.value = { owner, text: "" };
  try {
    const result: T = await call<T>("ai_tool", { name, args });
    const reports: FileReport[] | null = isRecord(result) && Array.isArray(result["reports"]) ? asReports(result["reports"]) : asReports(result);
    patch({ running: false, ...(reports ? { items: reports, done: reports.length, total: reports.length } : {}) });
    return result;
  } catch (error: unknown) {
    patch({ running: false, error: errorText(error) });
    return null;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function cancelJob(): void {
  void call("office_cancel");
}

export function clearJob(owner: string): void {
  if (job.value?.owner === owner && !job.value.running) job.value = null;
}
