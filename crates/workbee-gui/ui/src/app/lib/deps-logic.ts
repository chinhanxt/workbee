// Logic thuần của thành phần bổ sung (không đụng Tauri/DOM) để test được.

export type DepId = "libreoffice" | "tesseract" | "tesseract_vie" | "ghostscript" | "poppler" | "ffmpeg";

export interface DepComponent {
  id: DepId;
  name: string;
  purpose: string;
  installed: boolean;
  path: string | null;
  installable: boolean;
  method: string;
  needsAdmin: boolean;
  sizeHint: string;
  note: string | null;
}

export interface DepsStatus {
  os: "linux" | "windows" | "macos";
  components: DepComponent[];
}

export interface InstallResult {
  id: DepId;
  name: string;
  ok: boolean;
  message: string;
}

/** Thành phần trong `ids` còn thiếu; chưa dò xong (`null`) thì coi như chưa biết: trả rỗng. */
export function missingIn(status: DepsStatus | null, ids: readonly DepId[]): DepId[] {
  if (status === null) return [];
  return ids.filter((id) => status.components.find((c) => c.id === id)?.installed === false);
}

/** Câu tóm tắt kết quả cài cho thông báo nổi. */
export function summarize(results: readonly InstallResult[]): string {
  const failed: InstallResult[] = results.filter((r) => !r.ok);
  if (failed.length === 0) {
    return results.length === 1 ? `Đã cài xong ${results[0]!.name}` : `Đã cài xong ${results.length} thành phần`;
  }
  if (failed.length === results.length) return `Chưa cài được ${failed.map((r) => r.name).join(", ")}`;
  return `Đã cài ${results.length - failed.length}/${results.length}; còn lỗi: ${failed.map((r) => r.name).join(", ")}`;
}

/** Trang hỗ trợ khi máy thiếu công cụ cài (Homebrew trên macOS, App Installer trên Windows). */
export function helpLink(os: DepsStatus["os"] | undefined): { label: string; url: string } | null {
  if (os === "macos") return { label: "Mở trang tải trình cài ứng dụng cho Mac", url: "https://brew.sh" };
  if (os === "windows") return { label: "Mở trình cài ứng dụng của Windows", url: "ms-windows-store://pdp/?productid=9NBLGGH4NNS1" };
  return null;
}
