// Màn hình Mẫu văn bản: tạo Quyết định, Công văn, Tờ trình... đúng thể thức NĐ30.
import { save } from "@tauri-apps/plugin-dialog";
import { baseName, button, describeError, el, labeledInput, labeledSelect, tool } from "../dom";
import { pickRemembered, QUYEN_HAN, TEMPLATE_FIELD_LABELS } from "./admin-logic";
import type { ExtraView, ViewContext } from "./types";

interface TemplateInfo {
  id: string;
  name: string;
  abbr: string;
  fields: string[];
}

const STORAGE_KEY: string = "morphix.mau-van-ban.co-quan";

function remembered(): Record<string, string> {
  try {
    const raw: string | null = window.localStorage.getItem(STORAGE_KEY);
    return raw === null ? {} : (JSON.parse(raw) as Record<string, string>);
  } catch {
    return {};
  }
}

const state = {
  list: null as TemplateInfo[] | null,
  loading: false,
  selected: "quyet-dinh",
  values: remembered(),
  created: null as string | null,
};

async function loadList(ctx: ViewContext): Promise<void> {
  if (state.loading) return;
  state.loading = true;
  try {
    state.list = await tool<TemplateInfo[]>("template_list", {});
  } catch (error: unknown) {
    ctx.banner("error", describeError(error));
    state.list = [];
  }
  ctx.rerender();
}

async function create(ctx: ViewContext, info: TemplateInfo): Promise<void> {
  const path: string | null = await save({
    defaultPath: `${info.name}.docx`,
    filters: [{ name: "Văn bản Word", extensions: ["docx"] }],
  });
  if (path === null) return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(pickRemembered(state.values)));
  } catch {
    // Không lưu được thì lần sau điền lại; không ảnh hưởng việc tạo file.
  }
  try {
    const result = await tool<{ output: string }>("template_create", { id: info.id, values: state.values, outPath: path });
    state.created = result.output;
    ctx.banner("info", `Đã tạo ${baseName(result.output)}.`);
  } catch (error: unknown) {
    ctx.banner("error", describeError(error));
  }
}

function render(ctx: ViewContext): HTMLElement {
  const box: HTMLDivElement = el("div", "of-section");
  if (state.list === null) {
    void loadList(ctx);
    box.append(el("p", "of-hint", "Đang tải danh sách mẫu…"));
    return box;
  }
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "Mẫu văn bản hành chính"),
    el("p", "of-card-desc", "Tạo văn bản đúng thể thức NĐ30: khổ A4, lề chuẩn, Times New Roman, Quốc hiệu, Tiêu ngữ, số ký hiệu, nơi nhận, số trang giữa đầu trang."),
  );
  const grid: HTMLDivElement = el("div", "of-template-grid");
  for (const t of state.list) {
    const b: HTMLButtonElement = button(`${t.name}${t.abbr !== "" ? ` (${t.abbr})` : ""}`, "of-template-card", () => {
      state.selected = t.id;
      ctx.rerender();
    });
    b.setAttribute("aria-selected", String(t.id === state.selected));
    grid.append(b);
  }
  card.append(grid);
  box.append(card);

  const info: TemplateInfo | undefined = state.list.find((t) => t.id === state.selected) ?? state.list[0];
  if (info === undefined) return box;
  const form: HTMLDivElement = el("div", "of-card");
  form.append(el("h3", "of-card-title", info.name));
  const fields: HTMLDivElement = el("div", "of-grid");
  for (const key of info.fields) {
    const label: string = TEMPLATE_FIELD_LABELS[key] ?? key;
    const value: string = state.values[key] ?? "";
    if (key === "quyenHan") {
      fields.append(labeledSelect(label, QUYEN_HAN, value, (v) => (state.values[key] = v)));
    } else {
      fields.append(labeledInput(label, value, (v) => (state.values[key] = v), "text", key === "ngay" ? "dd/mm/yyyy" : ""));
    }
  }
  form.append(fields);
  form.append(el("p", "of-note", "💡 Ô để trống sẽ thành chỗ “......” để điền sau. Thông tin cơ quan và người ký được nhớ cho lần sau."));
  const actions: HTMLDivElement = el("div", "of-actions");
  actions.append(button(`🗂️ Tạo ${info.name}`, "btn btn-primary", () => void create(ctx, info)));
  const created: string | null = state.created;
  if (created !== null) {
    actions.append(el("span", "of-hint", `Đã tạo: ${baseName(created)}`), button("Mở thư mục", "btn btn-ghost of-small", () => void ctx.reveal(created)));
  }
  form.append(actions);
  box.append(form);
  return box;
}

export const templatesView: ExtraView = {
  id: "mau-van-ban",
  title: "Mẫu văn bản",
  icon: "🗂️",
  render,
};
