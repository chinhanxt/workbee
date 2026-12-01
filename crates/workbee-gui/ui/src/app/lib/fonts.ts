// Danh sách font trên máy cho ô chọn font (lấy một lần, có sẵn font phổ biến khi chưa tải xong).
import { signal } from "@preact/signals";
import { call } from "./ipc";

const COMMON: readonly string[] = [
  "Times New Roman",
  "Arial",
  "Calibri",
  "Cambria",
  "Tahoma",
  "Verdana",
  "Segoe UI",
  "Roboto",
  ".VnTime",
  ".VnTimeH",
  ".VnArial",
  "VNI-Times",
  "VNI-Helve",
];

export const fonts = signal<string[]>([...COMMON]);

export function loadFonts(): void {
  void call<string[]>("office_fonts")
    .then((installed) => {
      fonts.value = [...new Set([...COMMON, ...installed])];
    })
    .catch(() => undefined);
}
