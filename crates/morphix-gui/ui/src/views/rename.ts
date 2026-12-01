// Màn hình "Đổi tên file": đổi tên hàng loạt theo mẫu (số thứ tự, ngày, thư mục), tìm/thay, bỏ dấu,
// hoa/thường; xem trước từng tên, chặn tên trùng/cấm, và hoàn tác lần đổi gần nhất.
import { open } from "@tauri-apps/plugin-dialog";
import { baseName, button, checkbox, describeError, el, labeledInput, labeledSelect, pickFolder, tool } from "../dom";
import type { ExtraView, ViewContext } from "./types";

export interface RenameRules {
  template: string;
  start: number;
  step: number;
  pad: number;
  dateFormat: "ymd" | "dmy";
  find: string;
  replace: string;
  regex: boolean;
  ignoreCase: boolean;
  removeDiacritics: boolean;
  spaces: "keep" | "dash" | "underscore" | "remove";
  case: "keep" | "upper" | "lower" | "title" | "sentence";
  sort: "name" | "date" | "none";
}

interface RenameItem {
  from: string;
  to: string;
  oldName: string;
  newName: string;
  status: "ok" | "unchanged" | "duplicate" | "empty" | "invalid" | "exists" | "missing";
  message: string;
}

interface PreviewReply {
  items: RenameItem[];
  problems: number;
  changes: number;
}

export const DEFAULT_RULES: RenameRules = {
  template: "{ten}",
  start: 1,
  step: 1,
  pad: 0,
  dateFormat: "ymd",
  find: "",
  replace: "",
  regex: false,
  ignoreCase: false,
  removeDiacritics: false,
  spaces: "keep",
  case: "keep",
  sort: "name",
};

const VARIABLES: readonly [string, string][] = [
  ["{ten}", "tên cũ"],
  ["{stt}", "số thứ tự"],
  ["{ngay}", "ngày sửa file"],
  ["{thumuc}", "tên thư mục"],
  ["{ext}", "đuôi cũ"],
];

const STATUS_LABEL: Record<RenameItem["status"], string> = {
  ok: "",
  unchanged: "Giữ nguyên",
  duplicate: "Trùng tên",
  empty: "Tên rỗng",
  invalid: "Tên không hợp lệ",
  exists: "Đã có file",
  missing: "Không thấy file",
};

const state = {
  paths: [] as string[],
  rules: { ...DEFAULT_RULES } as RenameRules,
  preview: null as PreviewReply | null,
  previewError: null as string | null,
};

let tableHost: HTMLElement | null = null;
let applyButton: HTMLButtonElement | null = null;
let timer: ReturnType<typeof setTimeout> | null = null;
let requestId: number = 0;
/** Lần đổi gần nhất trong phiên: tên mới → tên cũ, để Hoàn tác trả danh sách về đúng file. */
let lastMoves: Map<string, string> = new Map();

/** Số nguyên không âm từ ô nhập (rỗng hoặc sai thì dùng `fallback`). */
export function toCount(value: string, fallback: number): number {
  const n: number = Number.parseInt(value, 10);
  return Number.isFinite(n) && n >= 0 ? n : fallback;
}

function schedulePreview(): void {
  if (timer !== null) clearTimeout(timer);
  timer = setTimeout(() => void refreshPreview(), 200);
}

async function refreshPreview(): Promise<void> {
  const id: number = ++requestId;
  if (state.paths.length === 0) {
    state.preview = null;
    state.previewError = null;
    paintTable();
    return;
  }
  try {
    const reply: PreviewReply = await tool<PreviewReply>("rename_preview", { paths: state.paths, rules: state.rules });
    if (id !== requestId) return;
    state.preview = reply;
    state.previewError = null;
  } catch (error: unknown) {
    if (id !== requestId) return;
    state.previewError = describeError(error);
  }
  paintTable();
}

/** Vẽ lại riêng bảng xem trước (không vẽ lại cả cửa sổ để ô đang gõ không mất con trỏ). */
function paintTable(): void {
  if (applyButton !== null) {
    const p = state.preview;
    applyButton.disabled = p === null || p.problems > 0 || p.changes === 0 || state.previewError !== null;
    applyButton.textContent = p === null ? "Đổi tên" : `Đổi tên ${p.changes} file`;
  }
  if (tableHost === null) return;
  const host: HTMLElement = tableHost;
  if (state.previewError !== null) {
    host.replaceChildren(el("p", "banner-error", state.previewError));
    return;
  }
  const p = state.preview;
  if (p === null) {
    host.replaceChildren(el("p", "of-empty", "Thêm file hoặc thư mục để xem tên mới."));
    return;
  }
  const summary: HTMLParagraphElement = el(
    "p",
    p.problems > 0 ? "rn-summary is-failed" : "rn-summary",
    p.problems > 0 ? `${p.problems} tên cần sửa trước khi đổi.` : `${p.changes} file sẽ đổi tên, ${p.items.length - p.changes} giữ nguyên.`,
  );
  const table: HTMLTableElement = el("table", "cmp-table rn-table");
  const head: HTMLTableRowElement = el("tr");
  for (const h of ["#", "Tên cũ", "Tên mới", ""]) head.append(el("th", "", h));
  table.append(head);
  p.items.forEach((item, index) => {
    const bad: boolean = item.status !== "ok" && item.status !== "unchanged";
    const row: HTMLTableRowElement = el("tr", bad ? "is-failed" : item.status === "unchanged" ? "is-muted" : "");
    row.append(el("td", "", String(index + 1)));
    const old: HTMLTableCellElement = el("td", "", item.oldName);
    old.title = item.from;
    row.append(old, el("td", "rn-new", item.newName));
    const status: HTMLTableCellElement = el("td", "rn-status", STATUS_LABEL[item.status]);
    status.title = item.message;
    row.append(status);
    table.append(row);
  });
  host.replaceChildren(summary, table);
}

function setRule<K extends keyof RenameRules>(key: K, value: RenameRules[K]): void {
  state.rules = { ...state.rules, [key]: value };
  schedulePreview();
}

async function apply(ctx: ViewContext): Promise<void> {
  const end = ctx.begin();
  try {
    const reply = await tool<{ renamed: number }>("rename_apply", { paths: state.paths, rules: state.rules });
    // Danh sách giờ trỏ tới tên mới để đổi tiếp được ngay.
    const moved = new Map<string, string>((state.preview?.items ?? []).filter((i) => i.status === "ok").map((i) => [i.from, i.to]));
    state.paths = state.paths.map((p) => moved.get(p) ?? p);
    lastMoves = new Map([...moved].map(([from, to]) => [to, from]));
    end();
    ctx.banner("info", `Đã đổi tên ${reply.renamed} file. Có thể bấm Hoàn tác để trả lại tên cũ.`);
  } catch (error: unknown) {
    end();
    ctx.banner("error", describeError(error));
  }
  schedulePreview();
}

async function undo(ctx: ViewContext): Promise<void> {
  try {
    const reply = await tool<{ restored: number; message: string }>("rename_undo", {});
    // File lẻ trong danh sách đang mang tên mới: trả về tên cũ (thư mục thì vẫn đúng).
    state.paths = state.paths.map((p) => lastMoves.get(p) ?? p);
    lastMoves = new Map();
    ctx.banner("info", reply.message);
  } catch (error: unknown) {
    ctx.banner("error", describeError(error));
  }
  schedulePreview();
}

function addPaths(paths: readonly string[], ctx: ViewContext): void {
  state.paths = [...new Set([...state.paths, ...paths])];
  ctx.rerender();
  schedulePreview();
}

export const renameView: ExtraView = {
  id: "rename",
  title: "Đổi tên file",
  icon: "🏷️",
  render(ctx: ViewContext): HTMLElement {
    const box: HTMLDivElement = el("div", "of-section");
    const card: HTMLDivElement = el("div", "of-card");
    card.append(
      el("h2", "of-card-title", "Đổi tên file hàng loạt"),
      el("p", "of-card-desc", "Đặt tên theo mẫu, đánh số thứ tự, thêm ngày, bỏ dấu tiếng Việt. Xem trước từng tên; tên trùng hoặc chứa ký tự cấm bị chặn; hoàn tác được lần đổi gần nhất."),
    );
    const files: HTMLDivElement = el("div", "of-targets-head");
    files.append(el("strong", "", state.paths.length === 0 ? "Chưa có file" : `${state.paths.length} mục đã thêm`));
    const fileActions: HTMLDivElement = el("div", "of-row-gap");
    fileActions.append(
      button("📁 Thêm file", "btn btn-outline of-small", () => {
        // WHY không lọc đuôi: đổi tên dùng cho mọi loại file (ảnh scan, PDF, tài liệu...).
        void open({ multiple: true, directory: false }).then((picked) => {
          if (picked !== null) addPaths(Array.isArray(picked) ? picked : [picked], ctx);
        });
      }),
      button("🗂 Thêm thư mục", "btn btn-outline of-small", () => void pickFolder().then((p) => { if (p !== null) addPaths([p], ctx); })),
    );
    if (state.paths.length > 0) {
      fileActions.append(
        button("Xoá hết", "btn btn-ghost of-small", () => {
          state.paths = [];
          state.preview = null;
          ctx.rerender();
        }),
      );
    }
    files.append(fileActions);
    card.append(files);
    if (state.paths.length > 0) {
      const chips: HTMLUListElement = el("ul", "of-chips");
      for (const path of state.paths) {
        const chip: HTMLLIElement = el("li", "of-chip");
        chip.title = path;
        chip.append(el("span", "", baseName(path)));
        chip.append(
          button("✕", "of-chip-x", () => {
            state.paths = state.paths.filter((p) => p !== path);
            ctx.rerender();
            schedulePreview();
          }),
        );
        chips.append(chip);
      }
      card.append(chips);
    }

    const r = state.rules;
    const template = labeledInput("Mẫu tên mới", r.template, (v) => setRule("template", v), "text", "{ten}");
    const templateInput: HTMLInputElement | null = template.querySelector("input");
    if (templateInput !== null) templateInput.id = "rn-template";
    const vars: HTMLDivElement = el("div", "of-row-gap rn-vars");
    for (const [token, label] of VARIABLES) {
      vars.append(
        button(`${token} ${label}`, "btn btn-ghost of-small", () => {
          if (templateInput === null) return;
          const at: number = templateInput.selectionStart ?? templateInput.value.length;
          templateInput.value = templateInput.value.slice(0, at) + token + templateInput.value.slice(templateInput.selectionEnd ?? at);
          templateInput.focus();
          templateInput.setSelectionRange(at + token.length, at + token.length);
          setRule("template", templateInput.value);
        }),
      );
    }
    template.append(vars);
    const grid: HTMLDivElement = el("div", "of-grid");
    grid.append(
      template,
      labeledInput("Số bắt đầu", String(r.start), (v) => setRule("start", toCount(v, 1)), "number"),
      labeledInput("Bước", String(r.step), (v) => setRule("step", toCount(v, 1)), "number"),
      labeledInput("Số chữ số (đệm 0)", String(r.pad), (v) => setRule("pad", toCount(v, 0)), "number"),
      labeledSelect("Kiểu ngày", [["ymd", "2026-12-01"], ["dmy", "01-12-2026"]], r.dateFormat, (v) => setRule("dateFormat", v === "dmy" ? "dmy" : "ymd")),
      labeledInput("Tìm", r.find, (v) => setRule("find", v)),
      labeledInput("Thay bằng", r.replace, (v) => setRule("replace", v)),
      labeledSelect(
        "Khoảng trắng",
        [["keep", "Giữ nguyên"], ["dash", "Thành dấu -"], ["underscore", "Thành dấu _"], ["remove", "Bỏ hẳn"]],
        r.spaces,
        (v) => setRule("spaces", v as RenameRules["spaces"]),
      ),
      labeledSelect(
        "Chữ hoa/thường",
        [["keep", "Giữ nguyên"], ["lower", "chữ thường"], ["upper", "CHỮ HOA"], ["title", "Hoa Đầu Từ"], ["sentence", "Hoa đầu câu"]],
        r.case,
        (v) => setRule("case", v as RenameRules["case"]),
      ),
      labeledSelect("Thứ tự đánh số", [["name", "Theo tên (2 trước 10)"], ["date", "Theo ngày sửa, cũ trước"], ["none", "Theo thứ tự đã thêm"]], r.sort, (v) =>
        setRule("sort", v as RenameRules["sort"]),
      ),
    );
    for (const input of grid.querySelectorAll("input, select")) {
      const label: string = input.parentElement?.querySelector(".of-label")?.textContent ?? "";
      if (input.id === "") input.id = `rn-${label.replace(/\s+/g, "-")}`;
    }
    card.append(grid);
    const checks: HTMLDivElement = el("div", "of-row-gap cmp-checks");
    checks.append(
      checkbox("Bỏ dấu tiếng Việt", r.removeDiacritics, (v) => setRule("removeDiacritics", v)),
      checkbox("Tìm theo biểu thức chính quy (regex)", r.regex, (v) => setRule("regex", v)),
      checkbox("Không phân biệt hoa/thường khi tìm", r.ignoreCase, (v) => setRule("ignoreCase", v)),
    );
    card.append(checks);
    const actions: HTMLDivElement = el("div", "of-actions");
    applyButton = button("Đổi tên", "btn btn-primary", () => void apply(ctx), true);
    actions.append(
      applyButton,
      button("↩ Hoàn tác lần đổi trước", "btn btn-outline", () => void undo(ctx), ctx.running()),
      button("Đặt lại quy tắc", "btn btn-ghost", () => {
        state.rules = { ...DEFAULT_RULES };
        ctx.rerender();
        schedulePreview();
      }),
    );
    card.append(actions);
    box.append(card);
    const results: HTMLDivElement = el("div", "of-results");
    tableHost = results;
    box.append(results);
    paintTable();
    if (state.preview === null && state.paths.length > 0) schedulePreview();
    return box;
  },
  onDrop(paths: string[], ctx: ViewContext): void {
    addPaths(paths, ctx);
  },
};
