// Màn hình OCR: nhận dạng chữ tiếng Việt từ ảnh chụp/scan và PDF scan bằng Tesseract trên máy.
import { button, describeError, el, labeledSelect, tool } from "../dom";
import { addFiles, fileListCard, progressBar, resultsCard, type FileReport } from "./file-list";
import type { ExtraView, ViewContext } from "./types";

interface OcrStatus {
  tesseract: string | null;
  languages: string[];
  vietnamese: boolean;
  pdfRenderer: string | null;
  hint: string;
  ready: boolean;
}

const OCR_EXT: readonly string[] = ["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp", "gif", "pdf"];

const state = {
  files: [] as string[],
  output: "docx",
  status: null as OcrStatus | null,
  loading: false,
  results: null as FileReport[] | null,
};

function loadStatus(ctx: ViewContext, force: boolean = false): void {
  if ((state.status !== null && !force) || state.loading) return;
  state.loading = true;
  void tool<OcrStatus>("ocr_status", {})
    .then((status) => {
      state.status = status;
    })
    .catch((error: unknown) => ctx.banner("error", `Không kiểm tra được Tesseract: ${describeError(error)}`))
    .finally(() => {
      state.loading = false;
      ctx.rerender();
    });
}

function statusCard(ctx: ViewContext): HTMLElement {
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "Nhận dạng chữ (OCR)"),
    el("p", "of-card-desc", "Biến ảnh chụp, bản scan, PDF scan thành văn bản sửa được: Word, TXT hoặc PDF tìm kiếm được. Chạy ngay trên máy, không gửi ảnh ra ngoài."),
  );
  const s: OcrStatus | null = state.status;
  const line: HTMLDivElement = el("div", "of-engine-line");
  if (s === null) {
    line.append(el("span", "of-hint", "Đang kiểm tra Tesseract…"));
  } else {
    line.append(
      el("span", s.tesseract !== null ? "of-badge is-ok" : "of-badge", s.tesseract !== null ? "✓ Tesseract" : "• Tesseract (chưa có)"),
      el("span", s.vietnamese ? "of-badge is-ok" : "of-badge", s.vietnamese ? "✓ Tiếng Việt" : "• Tiếng Việt (chưa có)"),
      el("span", s.pdfRenderer !== null ? "of-badge is-ok" : "of-badge", s.pdfRenderer !== null ? `✓ Đọc PDF (${s.pdfRenderer})` : "• Đọc PDF scan (chưa có)"),
    );
  }
  card.append(line);
  if (s !== null && s.hint !== "") {
    card.append(el("p", "of-note", `💡 ${s.hint}`));
    const again: HTMLDivElement = el("div", "of-actions");
    again.append(button("Kiểm tra lại", "btn btn-ghost of-small", () => loadStatus(ctx, true)));
    card.append(again);
  }
  return card;
}

export const OCR_VIEW: ExtraView = {
  id: "ocr",
  title: "OCR - Ảnh thành chữ",
  icon: "🔍",
  render(ctx: ViewContext): HTMLElement {
    loadStatus(ctx);
    const box: HTMLDivElement = el("div", "of-section");
    box.append(statusCard(ctx));
    box.append(fileListCard(ctx, state.files, OCR_EXT, { title: "Ảnh hoặc PDF scan", empty: "Kéo thả ảnh (PNG, JPG, TIFF...) hoặc PDF scan vào đây, hoặc bấm Chọn file." }));
    const card: HTMLDivElement = el("div", "of-card");
    const grid: HTMLDivElement = el("div", "of-grid");
    grid.append(
      labeledSelect("Xuất ra", [["docx", "Word (.docx) — sửa được ngay"], ["txt", "Chữ thuần (.txt)"], ["pdf", "PDF tìm kiếm/chép được chữ"]], state.output, (v) => (state.output = v)),
    );
    card.append(grid);
    const actions: HTMLDivElement = el("div", "of-actions");
    const ready: boolean = state.status?.ready === true;
    actions.append(
      button("🔍 Nhận dạng chữ", "btn btn-primary", () => {
        if (state.files.length === 0) {
          ctx.banner("error", "Chưa chọn ảnh hoặc PDF nào.");
          return;
        }
        const end = ctx.begin();
        void tool<FileReport[]>("ocr_run", { paths: state.files, output: state.output })
          .then((reports) => {
            state.results = reports;
          })
          .catch((error: unknown) => ctx.banner("error", describeError(error)))
          .finally(end);
      }, ctx.running() || !ready),
    );
    if (!ready && state.status !== null) actions.append(el("span", "of-hint", "Cài Tesseract có tiếng Việt rồi bấm Kiểm tra lại."));
    card.append(actions, el("p", "of-hint", "Mẹo: ảnh chụp thẳng, đủ sáng, chữ rõ cho kết quả tốt nhất; bản scan nên từ 300 DPI."));
    const bar: HTMLElement | null = progressBar(ctx);
    if (bar !== null) card.append(bar);
    box.append(card);
    const results: HTMLElement | null = resultsCard(ctx, "Nhận dạng chữ", state.results);
    if (results !== null) box.append(results);
    return box;
  },
  onDrop(paths: string[], ctx: ViewContext): void {
    const rejected: number = addFiles(state.files, paths, OCR_EXT);
    if (rejected > 0) ctx.banner("info", `Bỏ qua ${rejected} file không phải ảnh/PDF.`);
    ctx.rerender();
  },
};
