// Trạng thái toàn app: trang đang mở, chủ đề sáng/tối, công cụ dùng gần đây, thông báo nổi.
import { signal } from "@preact/signals";

// ------------------------------------------------------------------ Điều hướng (hash: #/word)

function readRoute(): string {
  const hash: string = window.location.hash.replace(/^#\/?/, "");
  return hash === "" ? "home" : hash;
}

export const route = signal<string>(readRoute());
window.addEventListener("hashchange", () => {
  route.value = readRoute();
});

const RECENT_KEY = "workbee.recent";
export const recent = signal<string[]>(JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]") as string[]);

export function navigate(id: string): void {
  if (id !== "home") {
    recent.value = [id, ...recent.value.filter((r) => r !== id)].slice(0, 6);
    localStorage.setItem(RECENT_KEY, JSON.stringify(recent.value));
  }
  if (route.value !== id) window.location.hash = `#/${id}`;
}

// ------------------------------------------------------------------ Chủ đề

export type Theme = "system" | "light" | "dark";
const THEME_KEY = "workbee.theme";
export const theme = signal<Theme>((localStorage.getItem(THEME_KEY) as Theme | null) ?? "system");

export function applyTheme(value: Theme): void {
  theme.value = value;
  localStorage.setItem(THEME_KEY, value);
  if (value === "system") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.setAttribute("data-theme", value);
}

// ------------------------------------------------------------------ Thông báo nổi (snackbar)

export interface Toast {
  id: number;
  text: string;
  action?: { label: string; run: () => void };
  leaving?: boolean;
}

export const toasts = signal<Toast[]>([]);
let toastSeq: number = 0;

export function toast(text: string, action?: Toast["action"], ms: number = 5000): void {
  toastSeq += 1;
  const id: number = toastSeq;
  toasts.value = [...toasts.value.slice(-2), { id, text, action }];
  window.setTimeout(() => dismissToast(id), ms);
}

export function dismissToast(id: number): void {
  toasts.value = toasts.value.map((t) => (t.id === id ? { ...t, leaving: true } : t));
  window.setTimeout(() => {
    toasts.value = toasts.value.filter((t) => t.id !== id);
  }, 160);
}

// ------------------------------------------------------------------ Kéo thả file vào cửa sổ

export const dragOver = signal<boolean>(false);
/** Trang đang mở đăng ký hàm nhận file kéo thả; `null` = trang không nhận file. */
export const dropHandler = signal<((paths: string[]) => void) | null>(null);
