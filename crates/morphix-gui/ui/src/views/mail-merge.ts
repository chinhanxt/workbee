// Màn hình Trộn thư: danh sách Excel/CSV + mẫu Word → mỗi dòng một file hoặc một file gộp.
import { baseName, button, describeError, el, labeledInput, labeledSelect, pickFiles, pickFolder, tool } from "../dom";
import {
  DATA_EXTENSIONS,
  defaultPattern,
  dirName,
  extensionOf,
  FILTER_LABELS,
  joinPath,
  missingFields,
  WORD_EXTENSIONS,
  type FieldInfo,
} from "./admin-logic";
import type { ExtraView, ViewContext } from "./types";

interface Inspect {
  sheets: string[];
  sheet: string;
  columns: string[];
  rows: string[][];
  total: number;
}

interface MergeResult {
  outputs: string[];
  count: number;
  warnings: string[];
}

const state = {
  data: "",
  sheet: "",
  headerRow: "1",
  inspect: null as Inspect | null,
  template: "",
  fields: [] as FieldInfo[],
  mode: "files" as "files" | "single",
  outDir: "",
  pattern: "",
  rows: "",
  result: null as MergeResult | null,
};

async function loadData(ctx: ViewContext): Promise<void> {
  if (state.data === "") return;
  try {
    state.inspect = await tool<Inspect>("merge_inspect", {
      data: state.data,
      sheet: state.sheet === "" ? null : state.sheet,
      headerRow: Math.max(1, Number(state.headerRow) || 1),
    });
    state.sheet = state.inspect.sheet;
    if (state.pattern === "") state.pattern = defaultPattern(state.inspect.columns);
    if (state.outDir === "") state.outDir = joinPath(dirName(state.data), "tron-thu");
  } catch (error: unknown) {
    state.inspect = null;
    ctx.banner("error", describeError(error));
  }
  await loadFields(ctx);
}

async function loadFields(ctx: ViewContext): Promise<void> {
  if (state.template === "") {
    ctx.rerender();
    return;
  }
  try {
    const result = await tool<{ fields: FieldInfo[] }>("merge_fields", { template: state.template, columns: state.inspect?.columns ?? null });
    state.fields = result.fields;
  } catch (error: unknown) {
    state.fields = [];
    ctx.banner("error", describeError(error));
  }
  ctx.rerender();
}

async function setData(path: string, ctx: ViewContext): Promise<void> {
  state.data = path;
  state.sheet = "";
  state.result = null;
  await loadData(ctx);
}

async function setTemplate(path: string, ctx: ViewContext): Promise<void> {
  state.template = path;
  state.result = null;
  await loadFields(ctx);
}

async function runMerge(ctx: ViewContext): Promise<void> {
  if (state.data === "" || state.template === "") {
    ctx.banner("error", "Chọn file dữ liệu và mẫu Word trước.");
    return;
  }
  const done: () => void = ctx.begin();
  try {
    state.result = await tool<MergeResult>("merge_run", {
      data: state.data,
      sheet: state.sheet === "" ? null : state.sheet,
      headerRow: Math.max(1, Number(state.headerRow) || 1),
      template: state.template,
      mode: state.mode,
      outDir: state.outDir,
      fileNamePattern: state.pattern,
      rows: state.rows.trim() === "" ? null : state.rows,
    });
  } catch (error: unknown) {
    ctx.banner("error", describeError(error));
  } finally {
    done();
  }
}

function previewTable(inspect: Inspect): HTMLElement {
  const wrap: HTMLDivElement = el("div", "of-table-wrap");
  const table: HTMLTableElement = el("table", "of-table");
  const head: HTMLTableRowElement = el("tr");
  head.append(el("th", "", "#"));
  for (const c of inspect.columns) head.append(el("th", "", c));
  table.append(head);
  inspect.rows.forEach((row, i) => {
    const tr: HTMLTableRowElement = el("tr");
    tr.append(el("td", "of-muted", String(i + 1)));
    for (const v of row) tr.append(el("td", "", v));
    table.append(tr);
  });
  wrap.append(table);
  return wrap;
}

function fieldChips(): HTMLElement {
  const list: HTMLUListElement = el("ul", "of-chips");
  for (const f of state.fields) {
    const chip: HTMLLIElement = el("li", f.matched === false ? "of-chip of-chip-bad" : "of-chip of-chip-ok");
    const filter: string = f.filter !== null ? ` · ${FILTER_LABELS[f.filter] ?? f.filter}` : "";
    chip.append(el("span", "", `${f.matched === false ? "⚠" : "✓"} ${f.name}${filter}`));
    list.append(chip);
  }
  return list;
}

function render(ctx: ViewContext): HTMLElement {
  const box: HTMLDivElement = el("div", "of-section");
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "Trộn thư"),
    el("p", "of-card-desc", "Danh sách Excel/CSV + mẫu Word → giấy mời, quyết định, giấy khen, phiếu lương hàng loạt. Trong mẫu dùng «Tên cột», {{Tên cột}} hoặc trường MERGEFIELD của Word."),
  );

  // 1. Dữ liệu.
  const dataRow: HTMLDivElement = el("div", "of-row-gap");
  dataRow.append(
    button("📊 Chọn dữ liệu (Excel/CSV)", "btn btn-outline of-small", () => {
      void pickFiles(DATA_EXTENSIONS, false, "Dữ liệu").then((p) => (p[0] !== undefined ? setData(p[0], ctx) : undefined));
    }),
    el("span", "of-hint", state.data === "" ? "Chưa chọn" : baseName(state.data)),
  );
  card.append(el("span", "of-label", "1. Dữ liệu"), dataRow);
  if (state.inspect !== null) {
    const opts: HTMLDivElement = el("div", "of-grid");
    if (state.inspect.sheets.length > 1) {
      opts.append(
        labeledSelect("Sheet", state.inspect.sheets.map((s) => [s, s] as const), state.sheet, (v) => {
          state.sheet = v;
          void loadData(ctx);
        }),
      );
    }
    const header: HTMLDivElement = labeledInput("Dòng tiêu đề", state.headerRow, (v) => (state.headerRow = v), "number");
    header.append(button("Đọc lại", "btn btn-ghost of-small", () => void loadData(ctx)));
    opts.append(header);
    card.append(opts, previewTable(state.inspect), el("p", "of-hint", `${state.inspect.total} dòng dữ liệu · ${state.inspect.columns.length} cột${state.inspect.total > state.inspect.rows.length ? ` · xem trước ${state.inspect.rows.length} dòng đầu` : ""}`));
  }

  // 2. Mẫu Word.
  const tplRow: HTMLDivElement = el("div", "of-row-gap");
  tplRow.append(
    button("📄 Chọn mẫu Word", "btn btn-outline of-small", () => {
      void pickFiles(WORD_EXTENSIONS, false, "Mẫu Word").then((p) => (p[0] !== undefined ? setTemplate(p[0], ctx) : undefined));
    }),
    el("span", "of-hint", state.template === "" ? "Chưa chọn" : baseName(state.template)),
  );
  card.append(el("span", "of-label", "2. Mẫu Word"), tplRow);
  if (state.template !== "") {
    if (state.fields.length === 0) {
      card.append(el("p", "of-hint", "Không thấy trường nào trong mẫu. Gõ «Tên cột» hoặc {{Tên cột}} vào chỗ cần điền."));
    } else {
      card.append(fieldChips());
      const missing: string[] = missingFields(state.fields);
      if (missing.length > 0 && state.inspect !== null) {
        card.append(el("p", "of-hint of-warn", `Trường không có cột tương ứng (sẽ để trống): ${missing.join(", ")}`));
      }
    }
    card.append(el("p", "of-note", "💡 Bộ lọc: {{Số tiền|chu}} đọc số thành chữ · {{Ngày|ngay}} viết “ngày 05 tháng 02 năm 2026” · {{Tên|hoa}} chữ hoa · {{Tên|thuong}} chữ thường."));
  }

  // 3. Kết quả.
  card.append(el("span", "of-label", "3. Kết quả"));
  const mode: HTMLDivElement = el("div", "segmented");
  for (const [value, text] of [
    ["files", "Mỗi dòng một file"],
    ["single", "Gộp thành một file"],
  ] as const) {
    const b: HTMLButtonElement = button(text, "", () => {
      state.mode = value;
      ctx.rerender();
    });
    b.setAttribute("aria-selected", String(state.mode === value));
    mode.append(b);
  }
  card.append(mode);
  const grid: HTMLDivElement = el("div", "of-grid");
  if (state.mode === "files") {
    grid.append(labeledInput("Tên file", state.pattern, (v) => (state.pattern = v), "text", "{{STT}} - {{Họ tên}}"));
  }
  grid.append(labeledInput("Chỉ trộn các dòng", state.rows, (v) => (state.rows = v), "text", "Trống = tất cả; ví dụ 2-15 hoặc 1,3,5"));
  const out: HTMLDivElement = el("div", "of-field");
  out.append(el("span", "of-label", "Thư mục lưu"));
  const outRow: HTMLDivElement = el("div", "of-row-gap");
  outRow.append(
    el("span", "of-hint", state.outDir === "" ? "Chưa chọn" : state.outDir),
    button("Chọn…", "btn btn-ghost of-small", () => {
      void pickFolder().then((d) => {
        if (d !== null) {
          state.outDir = d;
          ctx.rerender();
        }
      });
    }),
  );
  out.append(outRow);
  grid.append(out);
  card.append(grid);

  const actions: HTMLDivElement = el("div", "of-actions");
  actions.append(button("📨 Trộn thư", "btn btn-primary", () => void runMerge(ctx), ctx.running() || state.data === "" || state.template === "" || state.outDir === ""));
  card.append(actions);
  const progress = ctx.progress();
  if (ctx.running() && progress !== null) {
    const bar: HTMLDivElement = el("div", "bar-track of-progress");
    const fill: HTMLDivElement = el("div", "bar-fill");
    fill.style.width = `${progress.total === 0 ? 0 : Math.round((progress.done / progress.total) * 100)}%`;
    bar.append(fill);
    card.append(bar, el("p", "of-hint", `Đang trộn ${Math.min(progress.done + 1, progress.total)}/${progress.total}…`));
  }
  box.append(card);

  if (state.result !== null) {
    const res: HTMLDivElement = el("div", "of-results");
    const head: HTMLDivElement = el("div", "of-results-head");
    head.append(el("strong", "", state.mode === "single" ? `Đã gộp ${state.result.count} bản ghi vào 1 file` : `Đã tạo ${state.result.outputs.length} file`));
    const first: string | undefined = state.result.outputs[0];
    if (first !== undefined) head.append(button("Mở thư mục", "btn btn-ghost of-small", () => void ctx.reveal(first)));
    res.append(head);
    const list: HTMLUListElement = el("ul", "of-result-list");
    for (const path of state.result.outputs.slice(0, 50)) {
      const row: HTMLLIElement = el("li", "of-result");
      row.append(el("span", "of-result-name", `✅ ${baseName(path)}`));
      list.append(row);
    }
    for (const w of state.result.warnings) {
      const row: HTMLLIElement = el("li", "of-result is-failed");
      row.append(el("span", "of-result-msg", `⚠ ${w}`));
      list.append(row);
    }
    res.append(list);
    box.append(res);
  }
  return box;
}

export const mailMergeView: ExtraView = {
  id: "tron-thu",
  title: "Trộn thư",
  icon: "📨",
  render,
  onDrop(paths, ctx) {
    for (const p of paths) {
      const ext: string = extensionOf(p);
      if (DATA_EXTENSIONS.includes(ext)) void setData(p, ctx);
      else if (WORD_EXTENSIONS.includes(ext)) void setTemplate(p, ctx);
    }
  },
};
