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

const COMPONENT_LABEL: Record<string, string> = {
  nautilus_extension: "Menu trong Files (Nautilus)",
  nautilus_script: "Scripts của Files",
  nautilus_accel: "Phím tắt trong Files",
  desktop_context_menu: "Menu chuột phải trên màn hình",
  application_launcher: "Biểu tượng trong danh sách ứng dụng",
  autostart: "Tự chạy khi đăng nhập",
  dolphin_service_menu: "Menu Dolphin (KDE)",
  thunar_actions: "Menu Thunar (Xfce)",
  nemo_script: "Scripts của Nemo",
  caja_script: "Scripts của Caja",
  windows_context_menu: "Menu chuột phải Windows",
};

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
      return {
        id,
        label: COMPONENT_LABEL[id] ?? id.replace(/_/g, " "),
        status,
        statusLabel,
        tone,
        message: typeof c["message"] === "string" ? c["message"] : "",
      };
    })
    .filter((row) => row.status !== "not_applicable");
}

/** Có thành phần cần cài lại không. */
export function needsRepair(rows: readonly IntegrationRow[]): boolean {
  return rows.some((r) => r.tone === "warn");
}
