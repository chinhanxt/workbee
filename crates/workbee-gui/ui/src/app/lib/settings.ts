// Logic thuần của trang Cài đặt: kiểu `Settings` của lõi, kiểm tỉ lệ đổi cỡ, đọc báo cáo tích hợp desktop.

export type QualityChoice = "small" | "balanced" | "high";

/** Khớp JSON của `Settings` trong crates/workbee-gui/src/settings.rs. */
export interface Settings {
  quality: QualityChoice;
  output_dir: string | null;
  default_resize_percent: number;
}

export const QUALITY_OPTIONS: readonly (readonly [QualityChoice, string])[] = [
  ["small", "Nhỏ gọn"],
  ["balanced", "Cân bằng"],
  ["high", "Cao"],
];

/** Tỉ lệ đổi cỡ hợp lệ (cùng giới hạn với settings::validate ở Rust). */
export function validPercent(value: number): boolean {
  return Number.isInteger(value) && value >= 1 && value <= 100;
}

export type IntegrationTone = "ok" | "warn" | "muted";

export interface IntegrationRow {
  id: string;
  label: string;
  /** Lời giải thích dễ hiểu (không lộ chi tiết kỹ thuật). */
  description: string;
  status: string;
  statusLabel: string;
  tone: IntegrationTone;
  message: string;
}

const STATUS_LABEL: Record<string, readonly [string, IntegrationTone]> = {
  installed: ["Đã cài", "ok"],
  already_installed: ["Đã cài", "ok"],
  removed: ["Đã gỡ", "muted"],
  already_absent: ["Chưa cài", "muted"],
  missing: ["Thiếu", "warn"],
  stale: ["Cần cài lại", "warn"],
  conflict: ["Xung đột", "warn"],
  unsupported: ["Không hỗ trợ", "muted"],
  unknown: ["Không rõ", "warn"],
  not_applicable: ["Không áp dụng", "muted"],
  failed: ["Lỗi", "warn"],
};

/** Tên và lời giải thích dễ hiểu của từng mục tích hợp desktop. */
const COMPONENT_TEXT: Record<string, readonly [string, string]> = {
  windows_context_menu: ["Menu chuột phải trong Windows", "Bấm chuột phải lên tệp → Workbee để chuyển đổi, nén, xử lý văn bản."],
  nautilus_extension: ["Menu chuột phải trong Files", "Bấm chuột phải lên tệp trong Files → Workbee, chỉ hiện việc hợp với tệp đang chọn."],
  nautilus_accel: ["Phím tắt trong Files", "Mở Workbee với các tệp đang chọn bằng phím tắt."],
  gnome_shortcut: ["Phím tắt Alt + C", "Mở Workbee với các tệp đang chọn ở bất kỳ đâu."],
  dolphin_service_menu: ["Menu chuột phải trong trình quản lý tệp KDE", "Bấm chuột phải lên tệp → Workbee."],
  thunar_action: ["Menu chuột phải trong trình quản lý tệp Xfce", "Bấm chuột phải lên tệp → Workbee."],
  nemo_script_menu: ["Menu chuột phải trong trình quản lý tệp Cinnamon", "Bấm chuột phải lên tệp → Workbee."],
  caja_script: ["Menu chuột phải trong trình quản lý tệp MATE", "Bấm chuột phải lên tệp → Workbee."],
  caja_script_menu: ["Menu chuột phải trong trình quản lý tệp MATE", "Bấm chuột phải lên tệp → Workbee."],
  desktop_context_menu: ["Menu chuột phải trên màn hình nền", "Bấm chuột phải lên tệp đặt trên màn hình nền → Workbee."],
  application_launcher: ["Biểu tượng trong danh sách ứng dụng", "Tìm và mở Workbee như mọi ứng dụng khác."],
  autostart: ["Tự chạy khi đăng nhập", "Workbee sẵn sàng ở khay hệ thống để menu chuột phải mở nhanh."],
  tray_support: ["Biểu tượng ở khay hệ thống", "Bấm biểu tượng con ong để mở Workbee nhanh."],
  nautilus_script: ["Menu dự phòng trong Files", "Dùng khi máy chưa hỗ trợ menu Workbee đầy đủ."],
  nautilus_script_menu: ["Menu dự phòng trong Files", "Dùng khi máy chưa hỗ trợ menu Workbee đầy đủ."],
};

/** Mục chỉ dùng để Workbee tự kiểm, người dùng không cần thấy. */
const HIDDEN_COMPONENTS: ReadonlySet<string> = new Set(["desktop_validation"]);


function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Các thành phần tích hợp từ báo cáo `workbee doctor --json`; bỏ những mục không áp dụng cho máy này. */
export function integrationRows(report: unknown): IntegrationRow[] {
  const integration: unknown = isRecord(report) ? report["integration"] : null;
  const components: unknown = isRecord(integration) ? integration["components"] : null;
  if (!Array.isArray(components)) throw new Error("Báo cáo không có danh sách tích hợp.");
  return components
    .filter(isRecord)
    .map((c): IntegrationRow => {
      const id: string = typeof c["id"] === "string" ? c["id"] : "?";
      const status: string = typeof c["status"] === "string" ? c["status"] : "unknown";
      const [statusLabel, tone] = STATUS_LABEL[status] ?? (["Không rõ", "warn"] as const);
      const text = COMPONENT_TEXT[id];
      return {
        id,
        label: text?.[0] ?? "Tích hợp với máy",
        description:
          (text?.[1] ?? "") +
          // Menu Files cần thêm một gói của máy: báo trước sẽ hỏi mật khẩu.
          (id === "nautilus_extension" && status === "missing" && /nautilus/i.test(String(c["message"] ?? "")) ? " Khi cài, máy sẽ hỏi mật khẩu một lần." : ""),
        status,
        statusLabel,
        tone,
        message: typeof c["message"] === "string" ? c["message"] : "",
      };
    })
    // WHY bỏ "unsupported": máy không có thành phần đó (vd. menu Linux trên macOS), hiện ra chỉ gây rối.
    .filter((row) => row.status !== "not_applicable" && row.status !== "unsupported" && !HIDDEN_COMPONENTS.has(row.id))
    .reduce<IntegrationRow[]>((rows, row) => {
      // Hai thành phần cùng một việc với người dùng (vd. hai dạng menu dự phòng) gộp thành một dòng;
      // dòng gộp chỉ "đã sẵn sàng" khi cả hai đã sẵn sàng.
      const same: number = rows.findIndex((r) => r.label === row.label);
      if (same < 0) rows.push(row);
      else if (rows[same]!.tone === "ok" && row.tone !== "ok") rows[same] = row;
      return rows;
    }, [])
    .sort((a, b) => order(a.id) - order(b.id));
}

/** Thứ tự hiện: theo thứ tự khai báo trong COMPONENT_TEXT (mục chính trước, dự phòng sau). */
function order(id: string): number {
  const index: number = Object.keys(COMPONENT_TEXT).indexOf(id);
  return index < 0 ? 999 : index;
}

/** Có thành phần cần cài lại không. */
/** Lời nhắn kèm theo sau khi bấm Cài (vd. chưa nhập mật khẩu máy). */
export function installNote(report: unknown): string | null {
  return isRecord(report) && typeof report["install_note"] === "string" ? report["install_note"] : null;
}

/** Mục chưa sẵn sàng (cần bấm Cài). */
export function isMissing(row: IntegrationRow): boolean {
  return row.tone !== "ok" && row.status !== "unsupported";
}

export function needsRepair(rows: readonly IntegrationRow[]): boolean {
  return rows.some((r) => r.tone === "warn");
}
