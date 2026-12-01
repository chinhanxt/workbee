// Cài đặt chuyển đổi (chất lượng, thư mục lưu, tỉ lệ đổi cỡ): đọc/ghi qua lõi, tự lưu sau khi sửa.
import { signal } from "@preact/signals";
import { formFromSettings, settingsFromForm, type Settings, type SettingsForm, type SettingsParse } from "../../settings-form";
import { call, errorText } from "./ipc";

export type { SettingsForm };

export const settingsForm = signal<SettingsForm | null>(null);
export const settingsError = signal<string | null>(null);
/** Lỗi kiểm tra của ô tỉ lệ (hiện ngay cạnh ô). */
export const fieldError = signal<string | null>(null);

let saveTimer: number | undefined;
let saved: ((ok: boolean) => void) | null = null;

export async function loadSettings(): Promise<void> {
  try {
    settingsForm.value = formFromSettings(await call<Settings>("get_settings"));
    settingsError.value = null;
  } catch (error: unknown) {
    settingsError.value = errorText(error);
  }
}

/** Gọi `callback` mỗi khi lưu xong (để hiện thông báo). */
export function onSettingsSaved(callback: (ok: boolean) => void): void {
  saved = callback;
}

/** Sửa một phần cài đặt; lưu sau 400 ms không sửa thêm. */
export function updateSettings(patch: Partial<SettingsForm>): void {
  if (settingsForm.value === null) return;
  settingsForm.value = { ...settingsForm.value, ...patch };
  window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => void persist(), 400);
}

async function persist(): Promise<void> {
  const form: SettingsForm | null = settingsForm.value;
  if (form === null) return;
  const parsed: SettingsParse = settingsFromForm(form);
  if (!parsed.ok) {
    fieldError.value = parsed.message;
    return;
  }
  fieldError.value = null;
  try {
    await call<void>("save_settings", { settings: parsed.settings });
    settingsError.value = null;
    saved?.(true);
  } catch (error: unknown) {
    settingsError.value = errorText(error);
    saved?.(false);
  }
}
