// Màn hình Thể thức NĐ30: kiểm tra văn bản Word theo Nghị định 30/2020/NĐ-CP và sửa tự động.
import { baseName, button, describeError, el, pickFiles, tool } from "../dom";
import { extensionOf, groupIssues, WORD_EXTENSIONS, type Issue } from "./admin-logic";
import type { ExtraView, ViewContext } from "./types";

interface CheckResult {
  path: string;
  issues: Issue[];
  summary: { errors: number; warnings: number; hints: number; fixable: number; text: string };
}

interface FileReport {
  input: string;
  output: string | null;
  ok: boolean;
  message: string;
}

const state = {
  files: [] as string[],
  results: new Map<string, CheckResult | string>(),
  output: "new_file" as "new_file" | "overwrite",
  reports: [] as FileReport[],
};

function addFiles(paths: readonly string[], ctx: ViewContext): void {
  for (const p of paths) {
    if (WORD_EXTENSIONS.includes(extensionOf(p)) && !state.files.includes(p)) state.files.push(p);
  }
  void checkAll(ctx);
}

async function checkAll(ctx: ViewContext): Promise<void> {
  for (const path of state.files) {
    try {
      state.results.set(path, await tool<CheckResult>("nd30_check", { path }));
    } catch (error: unknown) {
      state.results.set(path, describeError(error));
    }
  }
  ctx.rerender();
}

async function fixAll(ctx: ViewContext): Promise<void> {
  const paths: string[] = state.files.filter((p) => {
    const r = state.results.get(p);
    return typeof r === "object" && r.summary.fixable > 0;
  });
  if (paths.length === 0) {
    ctx.banner("info", "Không có lỗi nào sửa tự động được.");
    return;
  }
  if (state.output === "overwrite" && !window.confirm(`Ghi đè ${paths.length} file gốc bằng bản đã sửa?`)) return;
  const done: () => void = ctx.begin();
  try {
    state.reports = await tool<FileReport[]>("nd30_fix", { paths, output: state.output });
    // Kiểm lại bản đã sửa để người dùng thấy còn gì.
    for (const r of state.reports) {
      if (r.ok && r.output !== null) {
        if (!state.files.includes(r.output)) state.files.push(r.output);
        state.results.set(r.output, await tool<CheckResult>("nd30_check", { path: r.output }));
      }
    }
  } catch (error: unknown) {
    ctx.banner("error", describeError(error));
  } finally {
    done();
  }
}

const LEVEL_CLASS: Record<string, string> = { lỗi: "of-level-error", "cảnh báo": "of-level-warn", "gợi ý": "of-level-hint" };

function fileCard(path: string, ctx: ViewContext): HTMLElement {
  const result = state.results.get(path);
  const card: HTMLDivElement = el("div", "of-results");
  const head: HTMLDivElement = el("div", "of-results-head");
  head.append(el("strong", "", `📄 ${baseName(path)}`));
  const actions: HTMLDivElement = el("div", "of-row-gap");
  actions.append(
    button("Mở thư mục", "btn btn-ghost of-small", () => void ctx.reveal(path)),
    button("✕", "of-chip-x", () => {
      state.files = state.files.filter((f) => f !== path);
      state.results.delete(path);
      ctx.rerender();
    }),
  );
  head.append(actions);
  card.append(head);
  if (result === undefined) {
    card.append(el("p", "of-hint", "Đang kiểm tra…"));
    return card;
  }
  if (typeof result === "string") {
    card.append(el("p", "of-hint of-warn", result));
    return card;
  }
  card.append(el("p", result.issues.length === 0 ? "of-ok" : "of-hint", result.summary.text));
  for (const [level, issues] of groupIssues(result.issues)) {
    const list: HTMLUListElement = el("ul", "of-result-list");
    for (const issue of issues) {
      const row: HTMLLIElement = el("li", "of-result");
      const text: HTMLDivElement = el("div", "of-result-text");
      const title: HTMLSpanElement = el("span", "of-result-name");
      title.append(el("span", `of-level ${LEVEL_CLASS[level] ?? ""}`, level), document.createTextNode(` ${issue.message}`));
      text.append(title, el("span", "of-result-msg", `${issue.location}${issue.fixable ? " · sửa tự động được" : ""}`));
      row.append(text);
      list.append(row);
    }
    card.append(list);
  }
  return card;
}

function render(ctx: ViewContext): HTMLElement {
  const box: HTMLDivElement = el("div", "of-section");
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "Kiểm tra thể thức NĐ30"),
    el(
      "p",
      "of-card-desc",
      "Soát khổ giấy, lề, phông chữ, cỡ chữ, giãn dòng, Quốc hiệu, Tiêu ngữ, số ký hiệu, địa danh ngày tháng, tên cơ quan, số trang, Nơi nhận theo Nghị định 30/2020/NĐ-CP; sửa tự động những lỗi sửa được.",
    ),
  );
  const actions: HTMLDivElement = el("div", "of-actions");
  actions.append(
    button("📁 Chọn văn bản Word", "btn btn-outline", () => {
      void pickFiles(WORD_EXTENSIONS, true, "Văn bản Word").then((p) => addFiles(p, ctx));
    }),
    button("🔍 Kiểm tra lại", "btn btn-outline", () => void checkAll(ctx), state.files.length === 0 || ctx.running()),
    button("🛠 Sửa tự động các lỗi sửa được", "btn btn-primary", () => void fixAll(ctx), state.files.length === 0 || ctx.running()),
  );
  card.append(actions);
  const mode: HTMLDivElement = el("div", "of-output");
  mode.append(el("span", "of-label", "Ghi bản đã sửa:"));
  const seg: HTMLDivElement = el("div", "segmented");
  for (const [value, text] of [
    ["new_file", "Tạo file mới (thêm -vp)"],
    ["overwrite", "Ghi đè file gốc"],
  ] as const) {
    const b: HTMLButtonElement = button(text, "", () => {
      state.output = value;
      ctx.rerender();
    });
    b.setAttribute("aria-selected", String(state.output === value));
    seg.append(b);
  }
  mode.append(seg);
  card.append(mode);
  if (state.files.length === 0) card.append(el("p", "of-empty", "Kéo thả file Word vào đây hoặc bấm Chọn văn bản Word."));
  box.append(card);
  if (state.reports.length > 0) {
    const res: HTMLDivElement = el("div", "of-results");
    res.append(el("strong", "", "Kết quả sửa"));
    const list: HTMLUListElement = el("ul", "of-result-list");
    for (const r of state.reports) {
      const row: HTMLLIElement = el("li", r.ok ? "of-result" : "of-result is-failed");
      const text: HTMLDivElement = el("div", "of-result-text");
      text.append(el("span", "of-result-name", `${r.ok ? "✅" : "❌"} ${baseName(r.output ?? r.input)}`), el("span", "of-result-msg", r.message));
      row.append(text);
      list.append(row);
    }
    res.append(list);
    box.append(res);
  }
  for (const path of state.files) box.append(fileCard(path, ctx));
  return box;
}

export const nd30View: ExtraView = {
  id: "the-thuc-nd30",
  title: "Thể thức NĐ30",
  icon: "✅",
  render,
  onDrop(paths, ctx) {
    addFiles(paths, ctx);
  },
};
