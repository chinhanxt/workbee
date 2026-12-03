// Gói AI chạy trên máy: trạng thái, tải, xoá. Trong app chỉ gọi tên gói theo việc, không lộ tên model.
import { signal } from "@preact/signals";
import { call, errorText } from "./ipc";
import { runAi } from "./job";

export type PackId = "assistant" | "assistant_lite" | "listener" | "photo";

/** Hai gói trợ lý chữ/ảnh (bản đầy đủ, bản nhẹ). */
export const isAssistantPack = (id: PackId): boolean => id === "assistant" || id === "assistant_lite";

/** Biểu tượng theo việc của gói. */
export function packIcon(id: PackId): "graphic_eq" | "account_box" | "wand_stars" {
  return id === "listener" ? "graphic_eq" : id === "photo" ? "account_box" : "wand_stars";
}

export interface PackStatus {
  id: PackId;
  name: string;
  purpose: string;
  installed: boolean;
  available: boolean;
  downloadBytes: number;
  diskBytes: number;
  minRamGb: number;
  recommended: boolean;
  note: string | null;
  partial: boolean;
}

export interface AiStatus {
  ramGb: number | null;
  packs: PackStatus[];
  assistant: PackId | null;
  listener: boolean;
  photo: boolean;
}

export const aiStatus = signal<AiStatus | null>(null);
export const aiStatusError = signal<string | null>(null);

export async function refreshAi(): Promise<void> {
  try {
    aiStatus.value = await call<AiStatus>("ai_tool", { name: "ai_status", args: {} });
    aiStatusError.value = null;
  } catch (error: unknown) {
    aiStatusError.value = errorText(error);
  }
}

/** Dung lượng dễ đọc: 3,3 GB / 640 MB. */
export function size(bytes: number): string {
  const gb: number = bytes / 1024 ** 3;
  return gb >= 1 ? `${gb.toFixed(1).replace(".", ",")} GB` : `${Math.max(1, Math.round(bytes / 1024 ** 2))} MB`;
}

export const PACK_OWNER = "ai-packs";

export async function installPack(id: PackId): Promise<void> {
  const name: string = aiStatus.value?.packs.find((p) => p.id === id)?.name ?? "gói AI";
  const done = await runAi<{ status: AiStatus }>(PACK_OWNER, `Tải ${name}`, "ai_install", { pack: id });
  if (done) aiStatus.value = done.status;
  else await refreshAi();
}

export async function removePack(id: PackId): Promise<void> {
  aiStatus.value = await call<AiStatus>("ai_tool", { name: "ai_remove", args: { pack: id } });
}

/** Gói trợ lý nên đề xuất tải cho máy này. */
export function suggestedAssistant(status: AiStatus): PackStatus | undefined {
  return status.packs.find((p) => isAssistantPack(p.id) && p.recommended) ?? status.packs.find((p) => p.id === "assistant");
}
