// Màn hình "So sánh văn bản": so 2 file (Word, Excel, TXT, PDF) theo đoạn và theo từ, xuất bản
// so sánh có Theo dõi thay đổi của Word, và đếm từ/ký tự cho nhiều file.
import { baseName, button, checkbox, describeError, el, labeledInput, labeledSelect, pickFiles, tool } from "../dom";
import type { ExtraView, ViewContext } from "./types";

export interface Part {
  kind: "same" | "added" | "removed";
  text: string;
}

export interface Block {
  kind: "same" | "added" | "removed" | "changed";
  a?: string;
  b?: string;
  parts?: Part[];
  count?: number;
}

export interface CompareReply {
  stats: { added: number; removed: number; changedParagraphs: number; same: number; wordsAdded: number; wordsRemoved: number };
  blocks: Block[];
}

interface CountItem {
  path: string;
  ok: boolean;
  error?: string;
  words: number;
  chars: number;
  charsNoSpaces: number;
  paragraphs: number;
  lines: number;
  pages: number | null;
  note?: string;
}

interface CountReply {
  items: CountItem[];
  total: Omit<CountItem, "path" | "ok" | "error" | "note">;
}

const EXTENSIONS: readonly string[] = ["docx", "docm", "dotx", "xlsx", "xlsm", "txt", "md", "csv", "pdf"];

type Tab = "compare" | "count";
type Layout = "unified" | "side";

const state = {
  tab: "compare" as Tab,
  a: null as string | null,
  b: null as string | null,
  granularity: "word" as "word" | "char",
  ignoreCase: false,
  ignoreSpace: true,
  layout: "unified" as Layout,
  author: "Morphix",
  result: null as CompareReply | null,
  countPaths: [] as string[],
  counts: null as CountReply | null,
};

/** Chữ hiển thị bên A (cũ) và bên B (mới) của một khối, dạng các mẩu có loại. */
export function sides(block: Block): { left: Part[]; right: Part[] } {
  switch (block.kind) {
    case "same":
      return { left: [{ kind: "same", text: block.b ?? block.a ?? "" }], right: [{ kind: "same", text: block.b ?? block.a ?? "" }] };
    case "added":
      return { left: [], right: [{ kind: "added", text: block.b ?? "" }] };
    case "removed":
      return { left: [{ kind: "removed", text: block.a ?? "" }], right: [] };
    case "changed": {
      const parts: Part[] = block.parts ?? [];
      return { left: parts.filter((p) => p.kind !== "added"), right: parts.filter((p) => p.kind !== "removed") };
    }
  }
}

/** Mọi mẩu của khối theo kiểu hợp nhất (bớt gạch ngang, thêm tô xanh). */
export function unified(block: Block): Part[] {
  switch (block.kind) {
    case "same":
      return [{ kind: "same", text: block.b ?? block.a ?? "" }];
    case "added":
      return [{ kind: "added", text: block.b ?? "" }];
    case "removed":
      return [{ kind: "removed", text: block.a ?? "" }];
    case "changed":
      return block.parts ?? [];
  }
}

function partsLine(parts: readonly Part[]): HTMLElement {
  const line: HTMLDivElement = el("div", "cmp-text");
  for (const part of parts) {
    const tag: "ins" | "del" | "span" = part.kind === "added" ? "ins" : part.kind === "removed" ? "del" : "span";
    line.append(el(tag, `cmp-${part.kind}`, part.text));
  }
  return line;
}

function fileSlot(label: string, path: string | null, onPick: () => void, onClear: () => void): HTMLElement {
  const slot: HTMLDivElement = el("div", "cmp-slot");
  slot.append(el("span", "of-label", label));
  const row: HTMLDivElement = el("div", "of-row-gap");
  row.append(el("span", path === null ? "of-empty" : "cmp-file", path === null ? "Chưa chọn file" : `📄 ${baseName(path)}`));
  row.append(button(path === null ? "Chọn file" : "Đổi", "btn btn-outline of-small", onPick));
  if (path !== null) row.append(button("✕", "of-chip-x", onClear));
  slot.append(row);
  if (path !== null) slot.title = path;
  return slot;
}

async function pickOne(): Promise<string | null> {
  const picked: string[] = await pickFiles(EXTENSIONS, false, "Văn bản");
  return picked[0] ?? null;
}

async function runCompare(ctx: ViewContext): Promise<void> {
  if (state.a === null || state.b === null) {
    ctx.banner("error", "Chọn đủ bản A (cũ) và bản B (mới) để so sánh.");
    return;
  }
  const end = ctx.begin();
  try {
    state.result = await tool<CompareReply>("compare_run", {
      a: state.a,
      b: state.b,
      granularity: state.granularity,
      ignoreCase: state.ignoreCase,
      ignoreSpace: state.ignoreSpace,
    });
  } catch (error: unknown) {
    ctx.banner("error", describeError(error));
  } finally {
    end();
  }
}

async function runExport(ctx: ViewContext): Promise<void> {
  if (state.a === null || state.b === null) return;
  const end = ctx.begin();
  try {
    const reply = await tool<{ output: string }>("compare_export", {
      a: state.a,
      b: state.b,
      author: state.author,
      granularity: state.granularity,
      ignoreCase: state.ignoreCase,
      ignoreSpace: state.ignoreSpace,
    });
    end();
    ctx.banner("info", `Đã xuất bản so sánh: ${baseName(reply.output)} — mở bằng Word để Chấp nhận/Từ chối từng thay đổi.`);
    void ctx.reveal(reply.output);
  } catch (error: unknown) {
    end();
    ctx.banner("error", describeError(error));
  }
}

async function runCount(ctx: ViewContext): Promise<void> {
  if (state.countPaths.length === 0) {
    ctx.banner("error", "Thêm ít nhất một file để đếm.");
    return;
  }
  const end = ctx.begin();
  try {
    state.counts = await tool<CountReply>("count_run", { paths: state.countPaths });
  } catch (error: unknown) {
    ctx.banner("error", describeError(error));
  } finally {
    end();
  }
}

function renderResult(result: CompareReply): HTMLElement {
  const box: HTMLDivElement = el("div", "of-results");
  const s = result.stats;
  const head: HTMLDivElement = el("div", "of-results-head");
  const chips: HTMLDivElement = el("div", "of-row-gap");
  chips.append(
    el("span", "cmp-chip cmp-chip-added", `+${s.added} đoạn mới`),
    el("span", "cmp-chip cmp-chip-removed", `−${s.removed} đoạn bỏ`),
    el("span", "cmp-chip", `${s.changedParagraphs} đoạn sửa`),
    el("span", "cmp-chip", `+${s.wordsAdded} / −${s.wordsRemoved} từ`),
  );
  head.append(chips);
  const seg: HTMLDivElement = el("div", "segmented");
  for (const [value, text] of [
    ["unified", "Hợp nhất"],
    ["side", "Song song"],
  ] as const) {
    const b: HTMLButtonElement = button(text, "", () => {
      state.layout = value;
      const parent = box.parentElement;
      if (parent !== null) box.replaceWith(renderResult(result));
    });
    b.setAttribute("aria-selected", String(state.layout === value));
    seg.append(b);
  }
  head.append(seg);
  box.append(head);
  if (s.added + s.removed + s.changedParagraphs === 0) {
    box.append(el("p", "of-hint", "Hai bản giống nhau (theo tuỳ chọn đang chọn)."));
    return box;
  }
  const list: HTMLDivElement = el("div", state.layout === "side" ? "cmp-list cmp-side" : "cmp-list");
  if (state.layout === "side") {
    const header: HTMLDivElement = el("div", "cmp-row cmp-row-head");
    header.append(el("div", "", `A · ${baseName(state.a ?? "")}`), el("div", "", `B · ${baseName(state.b ?? "")}`));
    list.append(header);
  }
  for (const block of result.blocks) {
    if (block.kind === "same" && block.count !== undefined) {
      list.append(el("div", "cmp-collapsed", `… ${block.count} đoạn giống nhau …`));
      continue;
    }
    const row: HTMLDivElement = el("div", `cmp-row cmp-${block.kind}-row`);
    if (state.layout === "side") {
      const { left, right } = sides(block);
      row.append(partsLine(left), partsLine(right));
    } else {
      row.append(partsLine(unified(block)));
    }
    list.append(row);
  }
  box.append(list);
  return box;
}

function renderCompare(ctx: ViewContext): HTMLElement {
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "So sánh hai văn bản"),
    el("p", "of-card-desc", "Chọn bản cũ (A) và bản mới (B): Word, Excel, TXT/MD hoặc PDF. Kéo thả 2 file vào cửa sổ cũng được."),
  );
  const slots: HTMLDivElement = el("div", "cmp-slots");
  slots.append(
    fileSlot("Bản A (cũ)", state.a, () => void pickOne().then((p) => { if (p !== null) { state.a = p; state.result = null; ctx.rerender(); } }), () => {
      state.a = null;
      state.result = null;
      ctx.rerender();
    }),
    button("⇄", "btn btn-ghost of-small cmp-swap", () => {
      [state.a, state.b] = [state.b, state.a];
      state.result = null;
      ctx.rerender();
    }),
    fileSlot("Bản B (mới)", state.b, () => void pickOne().then((p) => { if (p !== null) { state.b = p; state.result = null; ctx.rerender(); } }), () => {
      state.b = null;
      state.result = null;
      ctx.rerender();
    }),
  );
  card.append(slots);
  const options: HTMLDivElement = el("div", "of-grid");
  options.append(
    labeledSelect("So theo", [["word", "Từng từ"], ["char", "Từng ký tự (thấy cả sửa dấu)"]], state.granularity, (v) => {
      state.granularity = v === "char" ? "char" : "word";
    }),
    labeledInput("Tên người sửa (khi xuất)", state.author, (v) => {
      state.author = v;
    }),
  );
  card.append(options);
  const checks: HTMLDivElement = el("div", "of-row-gap cmp-checks");
  checks.append(
    checkbox("Không phân biệt hoa/thường", state.ignoreCase, (v) => (state.ignoreCase = v)),
    checkbox("Bỏ qua khác biệt khoảng trắng", state.ignoreSpace, (v) => (state.ignoreSpace = v)),
  );
  card.append(checks);
  const actions: HTMLDivElement = el("div", "of-actions");
  const ready: boolean = state.a !== null && state.b !== null && !ctx.running();
  actions.append(
    button("🔎 So sánh", "btn btn-primary", () => void runCompare(ctx), !ready),
    button("📝 Xuất bản so sánh (Track Changes)", "btn btn-outline", () => void runExport(ctx), !ready),
  );
  card.append(actions);
  card.append(el("p", "of-note", "💡 Bản so sánh là file Word theo bản B, đánh dấu chèn/xoá bằng Theo dõi thay đổi thật: mở bằng Word/LibreOffice để Chấp nhận hoặc Từ chối từng chỗ. Phần thân văn bản được đánh dấu; đầu/chân trang chỉ hiện trong kết quả xem."));
  const box: HTMLDivElement = el("div", "of-section");
  box.append(card);
  if (state.result !== null) box.append(renderResult(state.result));
  return box;
}

function renderCount(ctx: ViewContext): HTMLElement {
  const card: HTMLDivElement = el("div", "of-card");
  card.append(el("h2", "of-card-title", "Đếm từ, ký tự"), el("p", "of-card-desc", "Đếm số từ, ký tự (có/không khoảng trắng), đoạn, dòng cho nhiều file Word, Excel, TXT, PDF."));
  const list: HTMLUListElement = el("ul", "of-chips");
  for (const path of state.countPaths) {
    const chip: HTMLLIElement = el("li", "of-chip");
    chip.title = path;
    chip.append(el("span", "", `📄 ${baseName(path)}`));
    chip.append(
      button("✕", "of-chip-x", () => {
        state.countPaths = state.countPaths.filter((p) => p !== path);
        ctx.rerender();
      }),
    );
    list.append(chip);
  }
  if (state.countPaths.length === 0) card.append(el("p", "of-empty", "Chưa có file nào. Bấm Thêm file hoặc kéo thả vào cửa sổ."));
  card.append(list);
  const actions: HTMLDivElement = el("div", "of-actions");
  actions.append(
    button("📁 Thêm file", "btn btn-outline", () => {
      void pickFiles(EXTENSIONS, true, "Văn bản").then((paths) => {
        state.countPaths = [...new Set([...state.countPaths, ...paths])];
        ctx.rerender();
      });
    }),
    button("🔢 Đếm", "btn btn-primary", () => void runCount(ctx), state.countPaths.length === 0 || ctx.running()),
  );
  card.append(actions);
  const box: HTMLDivElement = el("div", "of-section");
  box.append(card);
  if (state.counts !== null) {
    const table: HTMLTableElement = el("table", "cmp-table");
    const head: HTMLTableRowElement = el("tr");
    for (const h of ["File", "Từ", "Ký tự", "Không khoảng trắng", "Đoạn", "Dòng", "Trang"]) head.append(el("th", "", h));
    table.append(head);
    const fmt = (n: number | null | undefined): string => (n === null || n === undefined ? "—" : n.toLocaleString("vi-VN"));
    for (const item of state.counts.items) {
      const row: HTMLTableRowElement = el("tr", item.ok ? "" : "is-failed");
      const name: HTMLTableCellElement = el("td", "", baseName(item.path));
      name.title = item.error ?? item.note ?? item.path;
      row.append(name);
      if (item.ok) {
        for (const v of [item.words, item.chars, item.charsNoSpaces, item.paragraphs, item.lines, item.pages]) row.append(el("td", "", fmt(v)));
      } else {
        const err: HTMLTableCellElement = el("td", "", item.error ?? "Lỗi");
        err.colSpan = 6;
        row.append(err);
      }
      table.append(row);
    }
    if (state.counts.items.length > 1) {
      const t = state.counts.total;
      const row: HTMLTableRowElement = el("tr", "cmp-total");
      row.append(el("td", "", "Tổng"));
      for (const v of [t.words, t.chars, t.charsNoSpaces, t.paragraphs, t.lines, t.pages]) row.append(el("td", "", fmt(v)));
      table.append(row);
    }
    const res: HTMLDivElement = el("div", "of-results");
    res.append(table);
    const notes: string[] = [...new Set(state.counts.items.map((i) => i.note).filter((n): n is string => n !== undefined))];
    for (const note of notes) res.append(el("p", "of-hint", `💡 ${note}`));
    box.append(res);
  }
  return box;
}

export const compareView: ExtraView = {
  id: "compare",
  title: "So sánh văn bản",
  icon: "🔎",
  render(ctx: ViewContext): HTMLElement {
    const wrap: HTMLDivElement = el("div", "of-section");
    const tabs: HTMLDivElement = el("div", "segmented of-tabs");
    for (const [value, text] of [
      ["compare", "So sánh 2 bản"],
      ["count", "Đếm từ"],
    ] as const) {
      const b: HTMLButtonElement = button(text, "", () => {
        state.tab = value;
        ctx.rerender();
      });
      b.setAttribute("aria-selected", String(state.tab === value));
      tabs.append(b);
    }
    wrap.append(tabs, state.tab === "compare" ? renderCompare(ctx) : renderCount(ctx));
    return wrap;
  },
  onDrop(paths: string[], ctx: ViewContext): void {
    const files: string[] = paths.filter((p) => EXTENSIONS.some((ext) => p.toLowerCase().endsWith(`.${ext}`)));
    if (files.length === 0) {
      ctx.banner("error", "Chỉ nhận file Word, Excel, TXT/MD hoặc PDF.");
      return;
    }
    if (state.tab === "count") {
      state.countPaths = [...new Set([...state.countPaths, ...files])];
    } else if (files.length >= 2) {
      state.a = files[0]!;
      state.b = files[1]!;
      state.result = null;
    } else if (state.a === null) {
      state.a = files[0]!;
    } else {
      state.b = files[0]!;
      state.result = null;
    }
    ctx.rerender();
  },
};
