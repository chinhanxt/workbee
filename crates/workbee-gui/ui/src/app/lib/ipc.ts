// Gọi lõi Rust qua Tauri và các kiểu dữ liệu dùng chung.
import { invoke } from "@tauri-apps/api/core";
import { documentDir, join } from "@tauri-apps/api/path";
import { open, save } from "@tauri-apps/plugin-dialog";

export interface FileReport {
  input: string;
  output: string | null;
  ok: boolean;
  message: string;
}

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

/** Công cụ mở rộng của lõi (`workbee_office::tools::run_tool`). */
export function tool<T>(name: string, args: unknown): Promise<T> {
  return invoke<T>("office_tool", { name, args });
}

export function reveal(path: string): Promise<void> {
  return invoke<void>("office_reveal", { path });
}

/** Hộp chọn file theo đuôi; trả danh sách (rỗng nếu huỷ). */
export async function pickFiles(extensions: readonly string[], multiple: boolean = true, name: string = "Tài liệu"): Promise<string[]> {
  const picked: string | string[] | null = await open({
    multiple,
    directory: false,
    filters: extensions.length > 0 ? [{ name, extensions: [...extensions] }] : undefined,
  });
  if (picked === null) return [];
  return Array.isArray(picked) ? picked : [picked];
}

export async function pickFolder(): Promise<string | null> {
  const picked: string | string[] | null = await open({ directory: true, multiple: false });
  return typeof picked === "string" ? picked : null;
}

/** Hộp Lưu. Tên trơn (không kèm thư mục) thì mở sẵn ở thư mục Tài liệu thay vì thư mục chạy app. */
export async function pickSave(defaultPath: string, extensions: readonly string[], name: string = "Tài liệu"): Promise<string | null> {
  let start: string = defaultPath;
  if (!/[\\/]/.test(defaultPath)) {
    try {
      start = await join(await documentDir(), defaultPath);
    } catch {
      start = defaultPath;
    }
  }
  return save({ defaultPath: start, filters: [{ name, extensions: [...extensions] }] });
}

export function baseName(path: string): string {
  return path.split(/[\\/]/).filter((p) => p !== "").pop() ?? path;
}

export function dirName(path: string): string {
  const parts: string[] = path.split(/[\\/]/);
  parts.pop();
  return parts.join(path.includes("\\") ? "\\" : "/");
}

export function extensionOf(path: string): string {
  const name: string = baseName(path);
  const dot: number = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

export function looksLikeDir(path: string): boolean {
  return extensionOf(path) === "";
}
