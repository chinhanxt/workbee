// Thành phần bổ sung (LibreOffice, Tesseract + tiếng Việt, Ghostscript, Poppler, FFmpeg): trạng thái và
// cài bằng một nút. Lõi: `deps_status`, `deps_install` (crates/workbee-office/src/deps).
import { listen } from "@tauri-apps/api/event";
import { signal } from "@preact/signals";
import { call, errorText, tool } from "./ipc";
import { toast } from "./store";

import { helpLink, missingIn, summarize, type DepComponent, type DepId, type DepsStatus, type InstallResult } from "./deps-logic";

export { helpLink, summarize };
export type { DepComponent, DepId, DepsStatus, InstallResult };

export interface InstallState {
  ids: DepId[];
  title: string;
  lines: string[];
}

/** Số dòng nhật ký giữ lại (đủ để xem lỗi, không phình bộ nhớ). */
const LOG_LIMIT: number = 400;

export const deps = signal<DepsStatus | null>(null);
export const depsError = signal<string | null>(null);
export const installing = signal<InstallState | null>(null);
/** Kết quả lần cài gần nhất (để hiện lỗi + nút Thử lại). */
export const lastInstall = signal<{ ids: DepId[]; title: string; results: InstallResult[] } | null>(null);
/** Tăng sau mỗi lần cài xong: trang PDF/OCR dò lại bộ máy của chúng. */
export const depsVersion = signal<number>(0);

let listening: boolean = false;
let loading: Promise<void> | null = null;

function listenLog(): void {
  if (listening) return;
  listening = true;
  void listen<string>("office-log", (event) => {
    const current: InstallState | null = installing.value;
    if (current === null) return;
    const lines: string[] = [...current.lines, event.payload];
    installing.value = { ...current, lines: lines.length > LOG_LIMIT ? lines.slice(-LOG_LIMIT) : lines };
  });
}

/** Dò trạng thái (không cache ở lõi). `force`: dò lại kể cả khi đã có. */
export function loadDeps(force: boolean = false): Promise<void> {
  if (!force && (deps.value !== null || loading !== null)) return loading ?? Promise.resolve();
  depsError.value = null;
  loading = tool<DepsStatus>("deps_status", {})
    .then((status) => {
      deps.value = status;
    })
    .catch((error: unknown) => {
      depsError.value = errorText(error);
    })
    .finally(() => {
      loading = null;
    });
  return loading;
}

export function componentOf(id: DepId): DepComponent | undefined {
  return deps.value?.components.find((c) => c.id === id);
}

/** Thành phần trong `ids` còn thiếu (chưa dò xong thì trả rỗng). */
export function missingOf(ids: readonly DepId[]): DepId[] {
  return missingIn(deps.value, ids);
}

/** Cài các thành phần; hiện tiến trình + nhật ký, xong thì dò lại và báo kết quả. */
export async function installDeps(ids: readonly DepId[], title: string): Promise<InstallResult[] | null> {
  if (installing.value !== null || ids.length === 0) return null;
  listenLog();
  installing.value = { ids: [...ids], title, lines: [] };
  lastInstall.value = null;
  try {
    const results: InstallResult[] = await tool<InstallResult[]>("deps_install", { ids });
    lastInstall.value = { ids: [...ids], title, results };
    toast(summarize(results));
    return results;
  } catch (error: unknown) {
    const message: string = errorText(error);
    lastInstall.value = { ids: [...ids], title, results: ids.map((id) => ({ id, name: componentOf(id)?.name ?? id, ok: false, message })) };
    return null;
  } finally {
    installing.value = null;
    await loadDeps(true);
    depsVersion.value += 1;
  }
}

export function openUrl(url: string): void {
  void call("office_open_url", { url }).catch((error: unknown) => toast(errorText(error)));
}
