// Màn hình PDF: sang PDF, gộp, tách/xoay/xoá/trích trang, đánh số trang, nén, chữ chìm (Word + PDF).
import { button, checkbox, describeError, el, labeledInput, labeledSelect, tool } from "../dom";
import { addFiles, fileListCard, progressBar, resultsCard, type FileReport } from "./file-list";
import type { ExtraView, ViewContext } from "./types";

interface EngineStatus {
  os: string;
  libreoffice: string | null;
  msOffice: { word: boolean; excel: boolean; powerpoint: boolean };
  ghostscript: string | null;
  canConvert: boolean;
  libreofficeHint: string;
  ghostscriptHint: string;
}

type Tab = "convert" | "merge" | "pages" | "number" | "compress" | "watermark";

const TABS: readonly (readonly [Tab, string])[] = [
  ["convert", "Sang PDF"],
  ["merge", "Gộp"],
  ["pages", "Tách - Trang"],
  ["number", "Số trang"],
  ["compress", "Nén"],
  ["watermark", "Chữ chìm"],
];

const OFFICE_EXT: readonly string[] = ["doc", "docx", "docm", "dotx", "rtf", "odt", "txt", "xls", "xlsx", "xlsm", "ods", "csv", "ppt", "pptx", "odp"];
const PDF_EXT: readonly string[] = ["pdf"];
const WATERMARK_EXT: readonly string[] = ["pdf", "docx", "docm", "dotx"];

const WATERMARK_PRESETS: readonly string[] = ["MẬT", "BẢN NHÁP", "LƯU HÀNH NỘI BỘ", "KHẨN", "BẢN SAO"];

const state = {
  tab: "convert" as Tab,
  files: { convert: [] as string[], merge: [] as string[], pages: [] as string[], number: [] as string[], compress: [] as string[], watermark: [] as string[] },
  engines: null as EngineStatus | null,
  enginesLoading: false,
  results: null as { title: string; reports: FileReport[] } | null,
  convert: { excelFitWidth: true, engine: "auto" },
  pages: { ranges: "", pages: "", angle: "90" },
  number: { position: "bottom_center", format: "trang_x_y", fontSize: "11", skipFirst: "0", startAt: "1" },
  compress: { level: "medium", useGhostscript: true },
  watermark: { text: "BẢN NHÁP", opacity: "0.2", color: "#808080", fontSize: "" },
};

function extensionsFor(tab: Tab): readonly string[] {
  if (tab === "convert") return OFFICE_EXT;
  if (tab === "watermark") return WATERMARK_EXT;
  return PDF_EXT;
}

function loadEngines(ctx: ViewContext): void {
  if (state.engines !== null || state.enginesLoading) return;
  state.enginesLoading = true;
  void tool<EngineStatus>("pdf_engines", {})
    .then((status) => {
      state.engines = status;
    })
    .catch((error: unknown) => ctx.banner("error", `Không dò được bộ máy PDF: ${describeError(error)}`))
    .finally(() => {
      state.enginesLoading = false;
      ctx.rerender();
    });
}

async function run(ctx: ViewContext, title: string, name: string, args: unknown): Promise<void> {
  const end = ctx.begin();
  try {
    const reports: FileReport[] = await tool<FileReport[]>(name, args);
    state.results = { title, reports };
  } catch (error: unknown) {
    ctx.banner("error", describeError(error));
  } finally {
    end();
  }
}

/** Tách nhận một file mỗi lần: chạy lần lượt cho từng file và gộp kết quả. */
async function runSplit(ctx: ViewContext, files: readonly string[]): Promise<void> {
  const end = ctx.begin();
  const all: FileReport[] = [];
  try {
    for (const path of files) {
      try {
        all.push(...(await tool<FileReport[]>("pdf_split", { path, ranges: state.pages.ranges.trim() === "" ? null : state.pages.ranges })));
      } catch (error: unknown) {
        all.push({ input: path, output: null, ok: false, message: describeError(error) });
      }
    }
    state.results = { title: "Tách PDF", reports: all };
  } finally {
    end();
  }
}

function engineLine(): HTMLElement {
  const box: HTMLDivElement = el("div", "of-engine-line");
  const e: EngineStatus | null = state.engines;
  if (e === null) {
    box.append(el("span", "of-hint", "Đang dò LibreOffice / Microsoft Office…"));
    return box;
  }
  const office: boolean = e.msOffice.word || e.msOffice.excel || e.msOffice.powerpoint;
  const items: readonly (readonly [string, boolean])[] = [
    [`LibreOffice${e.libreoffice !== null ? "" : " (chưa có)"}`, e.libreoffice !== null],
    [`Microsoft Office${office ? "" : " (chưa có)"}`, office],
    [`Ghostscript${e.ghostscript !== null ? "" : " (chưa có)"}`, e.ghostscript !== null],
  ];
  for (const [label, ok] of items) {
    box.append(el("span", ok ? "of-badge is-ok" : "of-badge", `${ok ? "✓" : "•"} ${label}`));
  }
  return box;
}

function optionsFor(ctx: ViewContext, tab: Tab): HTMLElement {
  const card: HTMLDivElement = el("div", "of-card");
  const grid: HTMLDivElement = el("div", "of-grid");
  const actions: HTMLDivElement = el("div", "of-actions");
  const files: string[] = state.files[tab];
  const busy: boolean = ctx.running();
  const needFiles = (min: number = 1): boolean => {
    if (files.length >= min) return true;
    ctx.banner("error", min > 1 ? `Cần ít nhất ${min} file.` : "Chưa chọn file nào.");
    return false;
  };
  switch (tab) {
    case "convert": {
      card.append(el("h2", "of-card-title", "Word, Excel, PowerPoint → PDF"), el("p", "of-card-desc", "Giữ nguyên bố cục, font và hình. File PDF nằm cạnh file gốc."));
      grid.append(
        labeledSelect("Bộ máy", [["auto", "Tự chọn (Office nếu có, không thì LibreOffice)"], ["libreoffice", "LibreOffice"], ["msoffice", "Microsoft Office (Windows)"]], state.convert.engine, (v) => (state.convert.engine = v)),
      );
      card.append(grid, checkbox("Excel: thu mọi cột của mỗi sheet vừa chiều ngang trang", state.convert.excelFitWidth, (v) => (state.convert.excelFitWidth = v)));
      if (state.engines !== null && !state.engines.canConvert) {
        card.append(el("p", "of-note", `⚠️ ${state.engines.libreofficeHint}`));
      }
      actions.append(
        button("📕 Chuyển sang PDF", "btn btn-primary", () => {
          if (needFiles()) void run(ctx, "Sang PDF", "pdf_convert", { paths: files, excelFitWidth: state.convert.excelFitWidth, engine: state.convert.engine });
        }, busy),
      );
      break;
    }
    case "merge": {
      card.append(el("h2", "of-card-title", "Gộp nhiều PDF thành một"), el("p", "of-card-desc", "Dùng ↑ ↓ trong danh sách để sắp thứ tự. File gộp nằm cạnh file đầu tiên (thêm -gop)."));
      actions.append(
        button("📎 Gộp thành 1 PDF", "btn btn-primary", () => {
          if (needFiles(2)) void run(ctx, "Gộp PDF", "pdf_merge", { paths: files });
        }, busy),
      );
      break;
    }
    case "pages": {
      card.append(el("h2", "of-card-title", "Tách, xoay, xoá, trích trang"), el("p", "of-card-desc", "Cách nhập trang: 3 · 3,5,8 · 7-10 · 3,5,7-10. Mỗi việc tạo file mới, không sửa file gốc."));
      grid.append(
        labeledInput("Tách theo khoảng (mỗi phần một file)", state.pages.ranges, (v) => (state.pages.ranges = v), "text", "Để trống = mỗi trang một file"),
        labeledInput("Trang cần xoay / xoá / trích", state.pages.pages, (v) => (state.pages.pages = v), "text", "Ví dụ: 2,4-6"),
        labeledSelect("Góc xoay", [["90", "90° theo chiều kim đồng hồ"], ["180", "180°"], ["270", "90° ngược chiều"]], state.pages.angle, (v) => (state.pages.angle = v)),
      );
      card.append(grid);
      const pagesOp = (op: string, title: string): void => {
        if (!needFiles()) return;
        void run(ctx, title, "pdf_pages", { paths: files, op, pages: state.pages.pages, angle: Number(state.pages.angle) });
      };
      actions.append(
        button("✂ Tách", "btn btn-primary", () => {
          if (needFiles()) void runSplit(ctx, files);
        }, busy),
        button("🔄 Xoay trang", "btn btn-outline", () => pagesOp("rotate", "Xoay trang"), busy),
        button("🗑 Xoá trang", "btn btn-outline of-danger", () => pagesOp("delete", "Xoá trang"), busy),
        button("📄 Trích trang", "btn btn-outline", () => pagesOp("extract", "Trích trang"), busy),
      );
      card.append(el("p", "of-hint", "Xoay để trống ô trang = xoay mọi trang. Trích giữ đúng thứ tự bạn nhập (nhập 3,1 thì trang 3 đứng trước)."));
      break;
    }
    case "number": {
      card.append(el("h2", "of-card-title", "Đánh số trang PDF"), el("p", "of-card-desc", "Thêm số trang lên mọi trang; trang xoay ngang vẫn đặt đúng chỗ."));
      grid.append(
        labeledSelect("Vị trí", [["bottom_center", "Cuối trang - Giữa"], ["bottom_right", "Cuối trang - Phải"], ["bottom_left", "Cuối trang - Trái"], ["top_center", "Đầu trang - Giữa"], ["top_right", "Đầu trang - Phải"], ["top_left", "Đầu trang - Trái"]], state.number.position, (v) => (state.number.position = v)),
        labeledSelect("Định dạng", [["trang_x_y", "Trang 1/10"], ["trang_x", "Trang 1"], ["x_y", "1/10"], ["x", "1"]], state.number.format, (v) => (state.number.format = v)),
        labeledInput("Cỡ chữ", state.number.fontSize, (v) => (state.number.fontSize = v), "number"),
        labeledInput("Bỏ qua (trang bìa)", state.number.skipFirst, (v) => (state.number.skipFirst = v), "number"),
        labeledInput("Bắt đầu từ số", state.number.startAt, (v) => (state.number.startAt = v), "number"),
      );
      card.append(grid);
      actions.append(
        button("🔢 Đánh số trang", "btn btn-primary", () => {
          if (!needFiles()) return;
          void run(ctx, "Đánh số trang", "pdf_number", {
            paths: files,
            position: state.number.position,
            format: state.number.format,
            fontSize: Number(state.number.fontSize) || 11,
            skipFirst: Math.max(0, Math.floor(Number(state.number.skipFirst) || 0)),
            startAt: Math.max(1, Math.floor(Number(state.number.startAt) || 1)),
          });
        }, busy),
      );
      break;
    }
    case "compress": {
      card.append(el("h2", "of-card-title", "Nén PDF"), el("p", "of-card-desc", "Giảm dung lượng để gửi email/Zalo. Chỉ ghi file mới khi thật sự nhỏ hơn."));
      grid.append(
        labeledSelect("Mức nén", [["light", "Nhẹ: giữ nguyên ảnh"], ["medium", "Vừa: ảnh ≤ 2000 px (đọc và in tốt)"], ["strong", "Mạnh: ảnh ≤ 1400 px (gửi nhanh)"]], state.compress.level, (v) => (state.compress.level = v)),
      );
      card.append(grid);
      const hasGs: boolean = state.engines !== null && state.engines.ghostscript !== null;
      card.append(checkbox("Thử thêm Ghostscript và lấy bản nhỏ hơn", state.compress.useGhostscript && hasGs, (v) => (state.compress.useGhostscript = v)));
      if (state.engines !== null && !hasGs) card.append(el("p", "of-hint", state.engines.ghostscriptHint));
      actions.append(
        button("🗜 Nén", "btn btn-primary", () => {
          if (needFiles()) void run(ctx, "Nén PDF", "pdf_compress", { paths: files, level: state.compress.level, useGhostscript: state.compress.useGhostscript && hasGs });
        }, busy),
      );
      break;
    }
    case "watermark": {
      card.append(el("h2", "of-card-title", "Chữ chìm cho Word và PDF"), el("p", "of-card-desc", "Chữ chéo mờ giữa mọi trang. Word dùng đúng kiểu Watermark của Word (gỡ được trong Word)."));
      const presets: HTMLDivElement = el("div", "of-row-gap");
      for (const preset of WATERMARK_PRESETS) {
        presets.append(
          button(preset, state.watermark.text === preset ? "btn btn-outline of-small is-active" : "btn btn-ghost of-small", () => {
            state.watermark.text = preset;
            ctx.rerender();
          }),
        );
      }
      grid.append(
        labeledInput("Chữ chìm (hoặc tên đơn vị)", state.watermark.text, (v) => (state.watermark.text = v), "text", "Ví dụ: UBND XÃ AN BÌNH"),
        labeledSelect("Độ đậm", [["0.1", "Rất nhạt"], ["0.2", "Nhạt"], ["0.35", "Vừa"], ["0.5", "Đậm"]], state.watermark.opacity, (v) => (state.watermark.opacity = v)),
        labeledInput("Màu", state.watermark.color, (v) => (state.watermark.color = v), "color"),
        labeledInput("Cỡ chữ (pt)", state.watermark.fontSize, (v) => (state.watermark.fontSize = v), "number", "Trống = tự vừa trang"),
      );
      card.append(presets, grid);
      actions.append(
        button("💧 Chèn chữ chìm", "btn btn-primary", () => {
          if (!needFiles()) return;
          const size: number = Number(state.watermark.fontSize);
          void run(ctx, "Chèn chữ chìm", "watermark_add", {
            paths: files,
            text: state.watermark.text,
            opacity: Number(state.watermark.opacity),
            color: state.watermark.color,
            fontSize: state.watermark.fontSize.trim() !== "" && size > 0 ? size : null,
          });
        }, busy),
        button("Gỡ chữ chìm", "btn btn-outline", () => {
          if (needFiles()) void run(ctx, "Gỡ chữ chìm", "watermark_remove", { paths: files });
        }, busy),
      );
      break;
    }
  }
  card.append(actions);
  const bar: HTMLElement | null = progressBar(ctx);
  if (bar !== null) card.append(bar);
  return card;
}

export const PDF_VIEW: ExtraView = {
  id: "pdf",
  title: "PDF",
  icon: "📕",
  render(ctx: ViewContext): HTMLElement {
    loadEngines(ctx);
    const box: HTMLDivElement = el("div", "of-section");
    const head: HTMLDivElement = el("div", "of-card");
    head.append(el("h2", "of-card-title", "PDF"), el("p", "of-card-desc", "Chuyển văn bản sang PDF và xử lý PDF ngay trên máy."), engineLine());
    box.append(head);
    const tabs: HTMLDivElement = el("div", "segmented of-tabs");
    for (const [id, label] of TABS) {
      const b: HTMLButtonElement = button(label, "", () => {
        state.tab = id;
        state.results = null;
        ctx.rerender();
      });
      b.setAttribute("aria-selected", String(state.tab === id));
      tabs.append(b);
    }
    box.append(tabs);
    const tab: Tab = state.tab;
    const empty: string =
      tab === "convert"
        ? "Kéo thả file Word, Excel, PowerPoint vào đây hoặc bấm Chọn file."
        : tab === "watermark"
          ? "Kéo thả file Word (.docx) hoặc PDF vào đây."
          : "Kéo thả file PDF vào đây hoặc bấm Chọn file.";
    box.append(fileListCard(ctx, state.files[tab], extensionsFor(tab), { title: "File cần xử lý", empty, ordered: tab === "merge" }));
    box.append(optionsFor(ctx, tab));
    const results: HTMLElement | null = resultsCard(ctx, state.results?.title ?? "", state.results?.reports ?? null);
    if (results !== null) box.append(results);
    return box;
  },
  onDrop(paths: string[], ctx: ViewContext): void {
    const rejected: number = addFiles(state.files[state.tab], paths, extensionsFor(state.tab));
    if (rejected > 0) ctx.banner("info", `Bỏ qua ${rejected} file không đúng loại cho mục này.`);
    ctx.rerender();
  },
};
