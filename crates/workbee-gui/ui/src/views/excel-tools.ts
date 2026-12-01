// Màn hình "Excel nâng cao": xử lý theo cột, gộp/tách workbook, hiện sheet ẩn, nén ảnh trong Office.
// Lõi: crates/workbee-office/src/excel_tools và media_compress.rs (công cụ xl_*, media_compress).
import { save } from "@tauri-apps/plugin-dialog";
import { baseName, button, checkbox, describeError, el, labeledInput, labeledSelect, pickFiles, pickFolder, tool } from "../dom";
import type { ExtraView, ViewContext } from "./types";

type Tab = "columns" | "combine" | "media";
type Output = "new_file" | "overwrite";

export interface ColumnInfo {
  letter: string;
  header: string;
  sample: string[];
}

export interface SheetSummary {
  name: string;
  state: string;
  hidden: boolean;
  rows: number;
  columns: ColumnInfo[];
}

interface ColumnResult {
  output: string | null;
  message: string;
  warnings: string[];
  duplicates: { value: string; rows: number[] }[];
  invalid: string[];
}

interface ResultRow {
  title: string;
  message: string;
  ok: boolean;
  path: string | null;
}

export const COLUMN_OPS: readonly (readonly [string, string, string])[] = [
  ["split_name", "Tách Họ | Đệm | Tên", "Thêm 3 cột Họ, Đệm, Tên ngay sau cột họ tên."],
  ["proper_name", "Chuẩn hoá họ tên", "Bỏ khoảng trắng thừa, viết Hoa Đầu Mỗi Từ (sửa tại chỗ)."],
  ["phone", "Chuẩn hoá số điện thoại", "Bỏ dấu cách/chấm/gạch, +84 → 0, giữ số 0 đầu; báo số sai."],
  ["number_words", "Đọc số thành chữ", "Thêm cột “Bằng chữ” ngay sau cột số tiền."],
  ["age", "Tính tuổi / thâm niên", "Thêm cột số năm tròn tính từ cột ngày (ngày sinh, ngày vào làm)."],
  ["join", "Ghép cột", "Ghép các cột đã chọn thành một cột mới."],
  ["duplicates", "Tô ô trùng (CCCD, mã...)", "Tô nền vàng các ô trùng giá trị và liệt kê dòng trùng."],
  ["remove_empty_rows", "Xoá dòng trống", "Xoá các dòng trống hoàn toàn trong vùng dữ liệu."],
];

const state = {
  tab: "columns" as Tab,
  // Theo cột
  file: null as string | null,
  sheets: [] as SheetSummary[],
  sheet: "",
  headerRow: 1,
  column: "",
  op: "split_name",
  joinColumns: [] as string[],
  separator: " ",
  currency: true,
  chan: false,
  at: "",
  header: "",
  output: "new_file" as Output,
  columnResult: null as ColumnResult | null,
  // Gộp - Tách
  books: [] as string[],
  stackSheet: "",
  stackHeaderRow: 1,
  addSource: true,
  rowsCols: true,
  // Nén ảnh
  media: [] as string[],
  maxPixels: "1920",
  quality: 80,
  // Kết quả chung của hai tab sau
  results: null as { title: string; rows: ResultRow[] } | null,
};

/** Tham số `xl_column` từ trạng thái biểu mẫu. */
export function columnArgs(s: {
  file: string;
  sheet: string;
  column: string;
  headerRow: number;
  op: string;
  joinColumns: string[];
  separator: string;
  currency: boolean;
  chan: boolean;
  at: string;
  header: string;
  output: Output;
}): Record<string, unknown> {
  const options: Record<string, unknown> = {};
  if (s.op === "join") {
    options["columns"] = s.joinColumns;
    options["separator"] = s.separator;
  }
  if (s.op === "number_words") {
    options["currency"] = s.currency;
    options["chan"] = s.chan;
  }
  if (s.op === "age" && s.at.trim() !== "") {
    options["at"] = s.at.trim();
  }
  if (s.header.trim() !== "") {
    options["header"] = s.header.trim();
  }
  return { path: s.file, sheet: s.sheet, column: s.column, headerRow: s.headerRow, op: s.op, options, output: s.output };
}

/** Dung lượng dễ đọc. */
export function humanSize(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / 1048576).toFixed(1).replace(".", ",")} MB`;
  }
  return `${Math.ceil(bytes / 1024)} KB`;
}

const EXCEL_EXT: readonly string[] = ["xlsx", "xlsm", "xltx", "xltm"];
const OFFICE_EXT: readonly string[] = ["docx", "docm", "dotx", "dotm", "xlsx", "xlsm", "xltx", "xltm", "pptx", "pptm", "ppsx", "potx"];

function extOf(path: string): string {
  const name: string = baseName(path);
  const dot: number = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

function outputSwitch(value: Output, onChange: (v: Output) => void): HTMLElement {
  const wrap: HTMLDivElement = el("div", "of-output");
  wrap.append(el("span", "of-label", "Ghi kết quả:"));
  const seg: HTMLDivElement = el("div", "segmented");
  for (const [v, t] of [
    ["new_file", "Tạo file mới (thêm -vp)"],
    ["overwrite", "Ghi đè file gốc"],
  ] as const) {
    const b: HTMLButtonElement = button(t, "", () => onChange(v));
    b.setAttribute("aria-selected", String(value === v));
    seg.append(b);
  }
  wrap.append(seg);
  return wrap;
}

function fileChips(paths: string[], onRemove: (p: string) => void): HTMLElement {
  const list: HTMLUListElement = el("ul", "of-chips");
  for (const p of paths) {
    const chip: HTMLLIElement = el("li", "of-chip");
    chip.title = p;
    chip.append(el("span", "", `📄 ${baseName(p)}`), button("✕", "of-chip-x", () => onRemove(p)));
    list.append(chip);
  }
  return list;
}

function progressBar(ctx: ViewContext): HTMLElement | null {
  const p = ctx.progress();
  if (!ctx.running()) return null;
  const wrap: HTMLDivElement = el("div", "of-progress");
  const track: HTMLDivElement = el("div", "bar-track");
  const fill: HTMLDivElement = el("div", "bar-fill");
  fill.style.width = p === null || p.total === 0 ? "15%" : `${Math.round((p.done / p.total) * 100)}%`;
  track.append(fill);
  wrap.append(track, el("p", "of-hint", p === null ? "Đang xử lý…" : `Đang xử lý ${Math.min(p.done + 1, p.total)}/${p.total}…`));
  return wrap;
}

function renderResults(ctx: ViewContext): HTMLElement {
  const box: HTMLDivElement = el("div", "of-results");
  if (state.results === null) return box;
  box.append(el("strong", "", state.results.title));
  const list: HTMLUListElement = el("ul", "of-result-list");
  for (const row of state.results.rows) {
    const li: HTMLLIElement = el("li", row.ok ? "of-result" : "of-result is-failed");
    const text: HTMLDivElement = el("div", "of-result-text");
    text.append(el("span", "of-result-name", `${row.ok ? "✅" : "❌"} ${row.title}`), el("span", "of-result-msg", row.message));
    li.append(text);
    if (row.path !== null) {
      const path: string = row.path;
      li.append(button("Mở thư mục", "btn btn-ghost of-small", () => void ctx.reveal(path)));
    }
    list.append(li);
  }
  box.append(list);
  return box;
}

async function guarded(ctx: ViewContext, work: () => Promise<void>): Promise<void> {
  const finish = ctx.begin();
  try {
    await work();
  } catch (error: unknown) {
    ctx.banner("error", describeError(error));
  } finally {
    finish();
  }
}

// ------------------------------------------------------------------ Theo cột

async function loadFile(path: string, ctx: ViewContext): Promise<void> {
  state.file = path;
  state.columnResult = null;
  try {
    const result = await tool<{ sheets: SheetSummary[] }>("xl_inspect", { path, headerRow: state.headerRow });
    state.sheets = result.sheets;
    const visible: SheetSummary | undefined = result.sheets.find((s) => !s.hidden) ?? result.sheets[0];
    state.sheet = visible?.name ?? "";
    state.column = visible?.columns.find((c) => c.header !== "")?.letter ?? "A";
    state.joinColumns = [];
  } catch (error: unknown) {
    state.sheets = [];
    ctx.banner("error", describeError(error));
  }
  ctx.rerender();
}

function renderColumns(ctx: ViewContext): HTMLElement {
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "Xử lý theo cột"),
    el("p", "of-card-desc", "Chọn file Excel, sheet và cột; chọn việc rồi bấm Chạy. Cột mới được chèn ngay sau cột đã chọn."),
  );
  const pickRow: HTMLDivElement = el("div", "of-row-gap");
  pickRow.append(
    button("📁 Chọn file Excel", "btn btn-outline of-small", () => {
      void pickFiles(EXCEL_EXT, false, "Excel").then((paths) => {
        if (paths[0] !== undefined) void loadFile(paths[0], ctx);
      });
    }),
  );
  if (state.file !== null) pickRow.append(el("span", "of-hint", baseName(state.file)));
  card.append(pickRow);
  if (state.file === null || state.sheets.length === 0) {
    card.append(el("p", "of-empty", "Chưa chọn file (có thể kéo thả file .xlsx vào cửa sổ)."));
    return card;
  }
  const sheet: SheetSummary | undefined = state.sheets.find((s) => s.name === state.sheet);
  const grid: HTMLDivElement = el("div", "of-grid");
  grid.append(
    labeledSelect(
      "Sheet",
      state.sheets.map((s) => [s.name, `${s.name}${s.hidden ? " (ẩn)" : ""} · ${s.rows} dòng`] as const),
      state.sheet,
      (v) => {
        state.sheet = v;
        state.column = state.sheets.find((s) => s.name === v)?.columns[0]?.letter ?? "A";
        state.joinColumns = [];
        ctx.rerender();
      },
    ),
    labeledInput(
      "Dòng tiêu đề (0 = không có)",
      String(state.headerRow),
      (v) => {
        const n: number = Math.max(0, Math.floor(Number(v)));
        if (Number.isFinite(n) && n !== state.headerRow) {
          state.headerRow = n;
          if (state.file !== null) void loadFile(state.file, ctx);
        }
      },
      "number",
    ),
    labeledSelect(
      "Việc cần làm",
      COLUMN_OPS.map(([v, t]) => [v, t] as const),
      state.op,
      (v) => {
        state.op = v;
        ctx.rerender();
      },
    ),
  );
  if (state.op !== "remove_empty_rows") {
    grid.append(
      labeledSelect(
        state.op === "join" ? "Chèn cột ghép sau cột" : "Cột",
        (sheet?.columns ?? []).map((c) => [c.letter, `${c.letter}${c.header !== "" ? ` — ${c.header}` : ""}${c.sample[0] !== undefined ? ` (vd: ${c.sample[0]})` : ""}`] as const),
        state.column,
        (v) => {
          state.column = v;
        },
      ),
    );
  }
  if (["number_words", "age", "join"].includes(state.op)) {
    grid.append(labeledInput("Tiêu đề cột mới (tuỳ chọn)", state.header, (v) => (state.header = v), "text", state.op === "age" ? "Tuổi" : state.op === "join" ? "Ghép" : "Bằng chữ"));
  }
  if (state.op === "number_words") {
    grid.append(checkbox("Thêm “đồng”", state.currency, (v) => (state.currency = v)), checkbox("Thêm “chẵn”", state.chan, (v) => (state.chan = v)));
  }
  if (state.op === "age") {
    grid.append(labeledInput("Tính đến ngày (trống = hôm nay)", state.at, (v) => (state.at = v), "text", "dd/mm/yyyy"));
  }
  if (state.op === "join") {
    grid.append(labeledInput("Dấu nối", state.separator, (v) => (state.separator = v)));
  }
  card.append(grid);
  if (state.op === "join") {
    const pick: HTMLDivElement = el("div", "of-row-gap");
    pick.append(el("span", "of-label", "Cột cần ghép (theo thứ tự bấm):"));
    for (const c of sheet?.columns ?? []) {
      pick.append(
        checkbox(`${c.letter}${c.header !== "" ? ` ${c.header}` : ""}`, state.joinColumns.includes(c.letter), (v) => {
          state.joinColumns = v ? [...state.joinColumns, c.letter] : state.joinColumns.filter((x) => x !== c.letter);
        }),
      );
    }
    card.append(pick);
  }
  const description: string = COLUMN_OPS.find(([v]) => v === state.op)?.[2] ?? "";
  card.append(el("p", "of-note", `💡 ${description}`));
  card.append(
    outputSwitch(state.output, (v) => {
      state.output = v;
      ctx.rerender();
    }),
  );
  const actions: HTMLDivElement = el("div", "of-actions");
  actions.append(
    button(
      "▶ Chạy",
      "btn btn-primary",
      () =>
        void guarded(ctx, async () => {
          if (state.file === null) return;
          if (state.op === "join" && state.joinColumns.length < 2) {
            ctx.banner("error", "Chọn ít nhất hai cột cần ghép.");
            return;
          }
          state.columnResult = await tool<ColumnResult>("xl_column", columnArgs({ ...state, file: state.file }));
          // Đọc lại cấu trúc: cột mới đã được chèn.
          const path: string = state.columnResult.output ?? state.file;
          if (state.output === "overwrite") await loadFile(path, ctx);
        }),
      ctx.running(),
    ),
  );
  card.append(actions);
  const bar: HTMLElement | null = progressBar(ctx);
  if (bar !== null) card.append(bar);
  const r: ColumnResult | null = state.columnResult;
  if (r !== null) {
    const box: HTMLDivElement = el("div", "of-results");
    const head: HTMLDivElement = el("div", "of-results-head");
    head.append(el("strong", "", `✅ ${r.message}`));
    if (r.output !== null) {
      const out: string = r.output;
      head.append(button("Mở thư mục", "btn btn-ghost of-small", () => void ctx.reveal(out)));
    }
    box.append(head);
    const list: HTMLUListElement = el("ul", "of-result-list");
    for (const w of r.warnings) list.append(el("li", "of-result", `⚠️ ${w}`));
    for (const d of r.duplicates) list.append(el("li", "of-result", `🔁 ${d.value} — dòng ${d.rows.join(", ")}`));
    for (const i of r.invalid.slice(0, 50)) list.append(el("li", "of-result is-failed", `❌ ${i}`));
    if (r.invalid.length > 50) list.append(el("li", "of-result", `… và ${r.invalid.length - 50} ô khác`));
    box.append(list);
    card.append(box);
  }
  return card;
}

// ------------------------------------------------------------------ Gộp - Tách

function renderCombine(ctx: ViewContext): HTMLElement {
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "Gộp - Tách file Excel"),
    el("p", "of-card-desc", "Gộp báo cáo của nhiều đơn vị thành một bảng, gộp mọi sheet vào một file, tách từng sheet ra file riêng, hoặc hiện sheet/hàng/cột bị ẩn."),
  );
  const pickRow: HTMLDivElement = el("div", "of-row-gap");
  pickRow.append(
    button("📁 Thêm file Excel", "btn btn-outline of-small", () => {
      void pickFiles(EXCEL_EXT, true, "Excel").then((paths) => {
        for (const p of paths) if (!state.books.includes(p)) state.books.push(p);
        ctx.rerender();
      });
    }),
  );
  if (state.books.length > 0) {
    pickRow.append(
      button("Xoá hết", "btn btn-ghost of-small", () => {
        state.books = [];
        ctx.rerender();
      }),
    );
  }
  card.append(pickRow);
  if (state.books.length === 0) {
    card.append(el("p", "of-empty", "Chưa chọn file (có thể kéo thả nhiều file .xlsx vào cửa sổ)."));
  } else {
    card.append(
      fileChips(state.books, (p) => {
        state.books = state.books.filter((x) => x !== p);
        ctx.rerender();
      }),
    );
  }
  const grid: HTMLDivElement = el("div", "of-grid");
  grid.append(
    labeledInput("Sheet lấy dữ liệu (trống = sheet đầu)", state.stackSheet, (v) => (state.stackSheet = v)),
    labeledInput("Dòng tiêu đề", String(state.stackHeaderRow), (v) => (state.stackHeaderRow = Math.max(0, Math.floor(Number(v)) || 0)), "number"),
    checkbox("Thêm cột “Nguồn” (tên file)", state.addSource, (v) => (state.addSource = v)),
    checkbox("Hiện cả hàng/cột ẩn", state.rowsCols, (v) => (state.rowsCols = v)),
  );
  card.append(grid);
  card.append(
    outputSwitch(state.output, (v) => {
      state.output = v;
      ctx.rerender();
    }),
  );
  const busy: boolean = ctx.running() || state.books.length === 0;
  const actions: HTMLDivElement = el("div", "of-actions");
  actions.append(
    button(
      "🧩 Gộp dữ liệu thành 1 bảng",
      "btn btn-primary",
      () =>
        void guarded(ctx, async () => {
          if (state.books.length < 2) {
            ctx.banner("error", "Chọn ít nhất hai file để gộp dữ liệu.");
            return;
          }
          const out: string | null = await save({ defaultPath: "Gop-du-lieu.xlsx", filters: [{ name: "Excel", extensions: ["xlsx"] }] });
          if (out === null) return;
          const r = await tool<{ output: string; files: number; rows: number; warnings: string[] }>("xl_stack", {
            paths: state.books,
            sheet: state.stackSheet,
            headerRow: state.stackHeaderRow,
            addSourceColumn: state.addSource,
            out,
          });
          state.results = {
            title: `Gộp ${r.files} file: ${r.rows} dòng dữ liệu`,
            rows: [{ title: baseName(r.output), message: "File kết quả", ok: true, path: r.output }, ...r.warnings.map((w) => ({ title: "Lưu ý", message: w, ok: false, path: null }))],
          };
        }),
      busy,
    ),
    button(
      "📚 Gộp mọi sheet vào 1 file",
      "btn btn-outline",
      () =>
        void guarded(ctx, async () => {
          const out: string | null = await save({ defaultPath: "Gop-sheet.xlsx", filters: [{ name: "Excel", extensions: ["xlsx"] }] });
          if (out === null) return;
          const r = await tool<{ output: string; sheets: string[]; warnings: string[] }>("xl_combine_sheets", { paths: state.books, out });
          state.results = {
            title: `Đã gộp ${r.sheets.length} sheet`,
            rows: [{ title: baseName(r.output), message: r.sheets.join(", "), ok: true, path: r.output }, ...r.warnings.map((w) => ({ title: "Lưu ý", message: w, ok: false, path: null }))],
          };
        }),
      busy,
    ),
    button(
      "✂ Tách từng sheet ra file",
      "btn btn-outline",
      () =>
        void guarded(ctx, async () => {
          const dir: string | null = await pickFolder();
          if (dir === null) return;
          const rows: ResultRow[] = [];
          for (const path of state.books) {
            try {
              const r = await tool<{ outputs: { sheet: string; path: string }[]; warnings: string[] }>("xl_split_sheets", { path, outDir: dir });
              rows.push(...r.outputs.map((o) => ({ title: baseName(o.path), message: `Sheet “${o.sheet}”`, ok: true, path: o.path })));
              rows.push(...r.warnings.map((w) => ({ title: baseName(path), message: w, ok: false, path: null })));
            } catch (error: unknown) {
              rows.push({ title: baseName(path), message: describeError(error), ok: false, path: null });
            }
          }
          state.results = { title: "Tách sheet", rows };
        }),
      busy,
    ),
    button(
      "👁 Hiện sheet/hàng/cột ẩn",
      "btn btn-outline",
      () =>
        void guarded(ctx, async () => {
          const r = await tool<{ files: { input: string; output: string | null; ok: boolean; message: string }[] }>("xl_unhide", {
            paths: state.books,
            rowsCols: state.rowsCols,
            output: state.output,
          });
          state.results = {
            title: "Hiện phần bị ẩn",
            rows: r.files.map((f) => ({ title: baseName(f.output ?? f.input), message: f.message, ok: f.ok, path: f.output ?? f.input })),
          };
        }),
      busy,
    ),
  );
  card.append(actions);
  const bar: HTMLElement | null = progressBar(ctx);
  if (bar !== null) card.append(bar);
  return card;
}

// ------------------------------------------------------------------ Nén ảnh

function renderMedia(ctx: ViewContext): HTMLElement {
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "Nén ảnh trong Word / Excel / PowerPoint"),
    el("p", "of-card-desc", "Thu nhỏ và nén lại ảnh chèn trong file để gửi email/Zalo nhanh. Ảnh có nền trong suốt giữ nguyên trong suốt; chỉ thay khi bản mới nhỏ hơn."),
  );
  const pickRow: HTMLDivElement = el("div", "of-row-gap");
  pickRow.append(
    button("📁 Thêm file", "btn btn-outline of-small", () => {
      void pickFiles(OFFICE_EXT, true, "Office").then((paths) => {
        for (const p of paths) if (!state.media.includes(p)) state.media.push(p);
        ctx.rerender();
      });
    }),
  );
  if (state.media.length > 0) {
    pickRow.append(
      button("Xoá hết", "btn btn-ghost of-small", () => {
        state.media = [];
        ctx.rerender();
      }),
    );
  }
  card.append(pickRow);
  card.append(
    state.media.length === 0
      ? el("p", "of-empty", "Chưa chọn file (.docx, .xlsx, .pptx... — có thể kéo thả vào cửa sổ).")
      : fileChips(state.media, (p) => {
          state.media = state.media.filter((x) => x !== p);
          ctx.rerender();
        }),
  );
  const grid: HTMLDivElement = el("div", "of-grid");
  grid.append(
    labeledSelect(
      "Cạnh dài tối đa của ảnh",
      [
        ["1280", "1280 px (gửi Zalo/email)"],
        ["1600", "1600 px"],
        ["1920", "1920 px (Full HD, mặc định)"],
        ["2560", "2560 px (in ấn đẹp)"],
        ["3840", "3840 px (giữ gần như nguyên)"],
      ],
      state.maxPixels,
      (v) => (state.maxPixels = v),
    ),
  );
  const quality: HTMLDivElement = el("div", "of-field");
  const label: HTMLSpanElement = el("span", "of-label", `Chất lượng JPEG: ${state.quality}`);
  const range: HTMLInputElement = el("input");
  range.type = "range";
  range.min = "40";
  range.max = "95";
  range.value = String(state.quality);
  range.addEventListener("input", () => {
    state.quality = Number(range.value);
    label.textContent = `Chất lượng JPEG: ${state.quality}`;
  });
  quality.append(label, range);
  grid.append(quality);
  card.append(grid);
  card.append(
    outputSwitch(state.output, (v) => {
      state.output = v;
      ctx.rerender();
    }),
  );
  const actions: HTMLDivElement = el("div", "of-actions");
  actions.append(
    button(
      "🗜 Nén ảnh",
      "btn btn-primary",
      () =>
        void guarded(ctx, async () => {
          const r = await tool<{
            files: { input: string; output: string | null; ok: boolean; message: string; before: number; after: number }[];
            totalBefore: number;
            totalAfter: number;
          }>("media_compress", { paths: state.media, maxPixels: Number(state.maxPixels), quality: state.quality, output: state.output });
          state.results = {
            title: `Tổng: ${humanSize(r.totalBefore)} → ${humanSize(r.totalAfter)}`,
            rows: r.files.map((f) => ({ title: baseName(f.output ?? f.input), message: f.message, ok: f.ok, path: f.output ?? f.input })),
          };
        }),
      ctx.running() || state.media.length === 0,
    ),
  );
  card.append(actions);
  const bar: HTMLElement | null = progressBar(ctx);
  if (bar !== null) card.append(bar);
  return card;
}

// ------------------------------------------------------------------ khung

export const excelToolsView: ExtraView = {
  id: "excel-tools",
  title: "Excel nâng cao",
  icon: "📊",
  render(ctx: ViewContext): HTMLElement {
    const box: HTMLDivElement = el("div", "of-section");
    const tabs: HTMLDivElement = el("div", "segmented of-tabs");
    for (const [id, label] of [
      ["columns", "Theo cột"],
      ["combine", "Gộp - Tách"],
      ["media", "Nén ảnh"],
    ] as const) {
      const b: HTMLButtonElement = button(label, "", () => {
        state.tab = id;
        state.results = null;
        ctx.rerender();
      });
      b.setAttribute("aria-selected", String(state.tab === id));
      tabs.append(b);
    }
    box.append(tabs);
    box.append(state.tab === "columns" ? renderColumns(ctx) : state.tab === "combine" ? renderCombine(ctx) : renderMedia(ctx));
    if (state.tab !== "columns") box.append(renderResults(ctx));
    return box;
  },
  onDrop(paths: string[], ctx: ViewContext): void {
    if (state.tab === "columns") {
      const first: string | undefined = paths.find((p) => EXCEL_EXT.includes(extOf(p)));
      if (first !== undefined) void loadFile(first, ctx);
      else ctx.banner("error", "Kéo thả một file Excel (.xlsx).");
      return;
    }
    const allowed: readonly string[] = state.tab === "combine" ? EXCEL_EXT : OFFICE_EXT;
    const list: string[] = state.tab === "combine" ? state.books : state.media;
    let skipped: number = 0;
    for (const p of paths) {
      if (!allowed.includes(extOf(p))) {
        skipped += 1;
      } else if (!list.includes(p)) {
        list.push(p);
      }
    }
    if (skipped > 0) ctx.banner("info", `Bỏ qua ${skipped} mục không phải file ${state.tab === "combine" ? "Excel" : "Word/Excel/PowerPoint"}.`);
    ctx.rerender();
  },
};
