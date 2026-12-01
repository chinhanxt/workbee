// Danh sách file đầu vào và bảng kết quả dùng chung cho các màn hình PDF và OCR.
import { baseName, button, el, pickFiles } from "../dom";
import type { ViewContext } from "./types";

export interface FileReport {
  input: string;
  output: string | null;
  ok: boolean;
  message: string;
}

/** Đuôi file (chữ thường, không dấu chấm). */
export function extensionOf(path: string): string {
  const name: string = baseName(path);
  const dot: number = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

/** Thêm các file hợp đuôi chưa có trong danh sách; trả số file bị bỏ vì sai loại. */
export function addFiles(list: string[], paths: readonly string[], extensions: readonly string[]): number {
  let rejected: number = 0;
  for (const path of paths) {
    if (!extensions.includes(extensionOf(path))) {
      rejected += 1;
    } else if (!list.includes(path)) {
      list.push(path);
    }
  }
  return rejected;
}

/** Đổi chỗ phần tử `index` với phần tử kế bên theo `delta` (-1 lên, +1 xuống). */
export function moveItem<T>(list: T[], index: number, delta: number): void {
  const target: number = index + delta;
  if (target < 0 || target >= list.length) return;
  const [item] = list.splice(index, 1);
  list.splice(target, 0, item as T);
}

/** Khung chọn file: nút chọn, danh sách (có nút lên/xuống khi cần thứ tự), nút xoá. */
export function fileListCard(
  ctx: ViewContext,
  list: string[],
  extensions: readonly string[],
  options: { title: string; empty: string; ordered?: boolean },
): HTMLElement {
  const card: HTMLDivElement = el("div", "of-targets");
  const head: HTMLDivElement = el("div", "of-targets-head");
  head.append(el("strong", "", options.title));
  const actions: HTMLDivElement = el("div", "of-row-gap");
  actions.append(
    button("📁 Chọn file", "btn btn-outline of-small", () => {
      void pickFiles(extensions).then((picked) => {
        const rejected: number = addFiles(list, picked, extensions);
        if (rejected > 0) ctx.banner("info", `Bỏ qua ${rejected} file không đúng loại.`);
        ctx.rerender();
      });
    }),
  );
  if (list.length > 0) {
    actions.append(
      button("Xoá hết", "btn btn-ghost of-small", () => {
        list.splice(0, list.length);
        ctx.rerender();
      }),
    );
  }
  head.append(actions);
  card.append(head);
  if (list.length === 0) {
    card.append(el("p", "of-empty", options.empty));
    return card;
  }
  const rows: HTMLOListElement = el("ol", "of-file-rows");
  list.forEach((path: string, index: number) => {
    const row: HTMLLIElement = el("li", "of-file-row");
    const name: HTMLSpanElement = el("span", "of-file-name", `${options.ordered === true ? `${index + 1}. ` : ""}${baseName(path)}`);
    name.title = path;
    row.append(name);
    const tools: HTMLDivElement = el("div", "of-row-gap");
    if (options.ordered === true) {
      tools.append(
        button("↑", "of-chip-x", () => {
          moveItem(list, index, -1);
          ctx.rerender();
        }, index === 0),
        button("↓", "of-chip-x", () => {
          moveItem(list, index, 1);
          ctx.rerender();
        }, index === list.length - 1),
      );
    }
    tools.append(
      button("✕", "of-chip-x", () => {
        list.splice(index, 1);
        ctx.rerender();
      }),
    );
    row.append(tools);
    rows.append(row);
  });
  card.append(rows);
  return card;
}

/** Thanh tiến trình khi đang chạy. */
export function progressBar(ctx: ViewContext): HTMLElement | null {
  if (!ctx.running()) return null;
  const wrap: HTMLDivElement = el("div", "of-progress");
  const p = ctx.progress();
  const bar: HTMLDivElement = el("div", "bar-track");
  const fill: HTMLDivElement = el("div", "bar-fill");
  fill.style.width = p === null || p.total === 0 ? "8%" : `${Math.round((p.done / p.total) * 100)}%`;
  bar.append(fill);
  wrap.append(bar, el("p", "of-hint", p === null ? "Đang chạy…" : `Đang xử lý ${Math.min(p.done + 1, p.total)}/${p.total}…`));
  return wrap;
}

/** Bảng kết quả: mỗi file một dòng, nút mở thư mục chứa kết quả. */
export function resultsCard(ctx: ViewContext, title: string, reports: readonly FileReport[] | null): HTMLElement | null {
  if (reports === null) return null;
  const card: HTMLDivElement = el("div", "of-results");
  const ok: number = reports.filter((r) => r.ok).length;
  card.append(el("strong", "", `${title}: ${ok}/${reports.length} thành công`));
  const list: HTMLUListElement = el("ul", "of-result-list");
  for (const report of reports) {
    const row: HTMLLIElement = el("li", report.ok ? "of-result" : "of-result is-failed");
    const text: HTMLDivElement = el("div", "of-result-text");
    text.append(
      el("span", "of-result-name", `${report.ok ? "✅" : "❌"} ${baseName(report.output ?? report.input)}`),
      el("span", "of-result-msg", report.message),
    );
    row.append(text);
    const target: string = report.output ?? report.input;
    row.append(button("Mở thư mục", "btn btn-ghost of-small", () => void ctx.reveal(target)));
    list.append(row);
  }
  card.append(list);
  return card;
}
