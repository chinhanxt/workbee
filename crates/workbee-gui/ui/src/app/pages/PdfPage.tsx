// PDF: sang PDF, gộp, tách/xoay/xoá/trích trang, đánh số trang, nén, chữ chìm (Word + PDF).
import "../design/pages-docs.css";
import type { JSX } from "preact";
import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker, type PickedFile } from "../components/files";
import { Button, Icon, IconButton, NumberInput, PageHead, Panel, Segmented, Select, Switch, Tabs, TextInput, Notice, type TabItem } from "../components/ui";
import { errorText, tool, type FileReport } from "../lib/ipc";
import { job, runTool } from "../lib/job";
import { toast } from "../lib/store";
import { extractCommands, firstUrl, hasExtension, humanSize, parseCompressMessage, sizeToBytes, watermarkPreviewSize, type CompressInfo } from "./docs-logic";
import type { PageMeta } from "./registry";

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

const TABS: readonly TabItem<Tab>[] = [
  ["convert", "Sang PDF", "picture_as_pdf"],
  ["merge", "Gộp", "call_merge"],
  ["pages", "Tách & trang", "call_split"],
  ["number", "Số trang", "format_list_numbered"],
  ["compress", "Nén", "compress"],
  ["watermark", "Chữ chìm", "branding_watermark"],
];

const OFFICE_EXT: readonly string[] = ["doc", "docx", "docm", "dotx", "rtf", "odt", "txt", "xls", "xlsx", "xlsm", "ods", "csv", "ppt", "pptx", "odp"];
const PDF_EXT: readonly string[] = ["pdf"];
const WATERMARK_EXT: readonly string[] = ["pdf", "docx", "docm", "dotx"];
const WATERMARK_PRESETS: readonly string[] = ["MẬT", "BẢN NHÁP", "LƯU HÀNH NỘI BỘ", "KHẨN", "BẢN SAO"];

function extensionsFor(tab: Tab): readonly string[] {
  if (tab === "convert") return OFFICE_EXT;
  if (tab === "watermark") return WATERMARK_EXT;
  return PDF_EXT;
}

const tab = signal<Tab>("convert");
const engines = signal<EngineStatus | null>(null);
const engineError = signal<string | null>(null);
let enginesRequested: boolean = false;

// Tuỳ chọn từng tab: giữ nguyên khi chuyển trang.
const convertOpts = signal({ excelFitWidth: true, engine: "auto" });
const pagesOpts = signal({ ranges: "", pages: "", angle: "90" });
const numberOpts = signal({ position: "bottom_center", format: "trang_x_y", fontSize: 11, skipFirst: 0, startAt: 1 });
const compressOpts = signal({ level: "medium", useGhostscript: true });
const watermarkOpts = signal({ text: "BẢN NHÁP", opacity: "0.2", color: "#808080", fontSize: 0 });

function loadEngines(): void {
  if (enginesRequested) return;
  enginesRequested = true;
  void tool<EngineStatus>("pdf_engines", {})
    .then((status) => (engines.value = status))
    .catch((error: unknown) => (engineError.value = errorText(error)));
}

function owner(t: Tab): string {
  return `pdf:${t}`;
}

/** Tệp dùng được cho tab (đúng đuôi). */
function usable(t: Tab): string[] {
  return filesOf(`pdf-${t}`)
    .value.filter((f: PickedFile) => hasExtension(f.path, f.isDir, extensionsFor(t)))
    .map((f) => f.path);
}

/** Tách nhận một tệp mỗi lần: chạy lần lượt trong cùng một việc, kết quả từng tệp hiện dần. */
async function runSplit(paths: readonly string[], ranges: string): Promise<void> {
  job.value = { owner: owner("pages"), title: "Tách PDF", running: true, done: 0, total: paths.length, items: [], error: null, startedAt: Date.now() };
  const items: FileReport[] = [];
  for (const [index, path] of paths.entries()) {
    try {
      items.push(...(await tool<FileReport[]>("pdf_split", { path, ranges: ranges.trim() === "" ? null : ranges })));
    } catch (error: unknown) {
      items.push({ input: path, output: null, ok: false, message: errorText(error) });
    }
    if (job.value !== null) job.value = { ...job.value, done: index + 1, items: [...items] };
  }
  if (job.value !== null) job.value = { ...job.value, running: false };
}

// ------------------------------------------------------------------ Dải trạng thái bộ máy

function EngineChip({ label, ok, hint }: { label: string; ok: boolean; hint?: string }): JSX.Element {
  return (
    <span class={`chip ${ok ? "chip--status-ok" : "chip--status-missing"}`} title={ok ? `${label}: đã có` : hint}>
      <Icon name={ok ? "check" : "remove"} />
      {label}
    </span>
  );
}

function InstallHint({ hint }: { hint: string }): JSX.Element {
  const { segments, commands } = extractCommands(hint);
  const url: string | null = firstUrl(hint);
  return (
    <div class="install-hint">
      <p class="t-body-sm muted">
        {segments.map((s, i) => (s.code ? <code key={i}>{s.text}</code> : <span key={i}>{s.text}</span>))}
      </p>
      {commands.map((c) => (
        <div key={c} class="cmd-block">
          <code>{c}</code>
          <IconButton icon="content_copy" label="Sao chép lệnh" small onClick={() => void navigator.clipboard.writeText(c).then(() => toast("Đã sao chép lệnh"))} />
        </div>
      ))}
      {commands.length === 0 && url !== null && (
        <Button variant="text" small icon="content_copy" onClick={() => void navigator.clipboard.writeText(url).then(() => toast("Đã sao chép liên kết tải về"))}>
          Sao chép liên kết tải về
        </Button>
      )}
    </div>
  );
}

function EngineStrip(): JSX.Element {
  const [open, setOpen] = useState<boolean>(false);
  const e: EngineStatus | null = engines.value;
  if (engineError.value !== null) return <Notice tone="error">Không dò được bộ máy PDF: {engineError.value}</Notice>;
  if (e === null) {
    return (
      <div class="engine-strip">
        <div class="skeleton" style={{ width: "120px", height: "32px" }} />
        <div class="skeleton" style={{ width: "150px", height: "32px" }} />
        <div class="skeleton" style={{ width: "110px", height: "32px" }} />
      </div>
    );
  }
  const office: boolean = e.msOffice.word || e.msOffice.excel || e.msOffice.powerpoint;
  const missing: boolean = e.libreoffice === null || e.ghostscript === null;
  return (
    <div class="stack stack--sm enter-fade">
      <div class="engine-strip">
        <EngineChip label="LibreOffice" ok={e.libreoffice !== null} hint={e.libreofficeHint} />
        <EngineChip label="Microsoft Office" ok={office} />
        <EngineChip label="Ghostscript" ok={e.ghostscript !== null} hint={e.ghostscriptHint} />
        {missing && (
          <Button variant="text" small icon={open ? "close" : "info"} onClick={() => setOpen(!open)}>
            {open ? "Ẩn hướng dẫn" : "Hướng dẫn cài"}
          </Button>
        )}
      </div>
      {open && (
        <div class="panel panel--soft stack stack--sm enter-fade">
          {e.libreoffice === null && (
            <div class="stack stack--sm">
              <span class="t-label">LibreOffice — chuyển Word, Excel, PowerPoint sang PDF</span>
              <InstallHint hint={e.libreofficeHint} />
            </div>
          )}
          {e.ghostscript === null && (
            <div class="stack stack--sm">
              <span class="t-label">Ghostscript — nén PDF mạnh hơn</span>
              <InstallHint hint={e.ghostscriptHint} />
            </div>
          )}
        </div>
      )}
    </div>
  );
}

// ------------------------------------------------------------------ Tuỳ chọn và nút theo tab

function ConvertOptions(): JSX.Element {
  const o = convertOpts.value;
  const e: EngineStatus | null = engines.value;
  return (
    <Panel title="Word, Excel, PowerPoint → PDF" description="Giữ nguyên bố cục, font và hình. Tệp PDF nằm cạnh tệp gốc.">
      <div class="stack">
        <div class="form-grid">
          <Select
            label="Bộ máy chuyển"
            value={o.engine}
            options={[
              ["auto", "Tự chọn (Office nếu có)"],
              ["libreoffice", "LibreOffice"],
              ["msoffice", "Microsoft Office (Windows)"],
            ]}
            onChange={(v) => (convertOpts.value = { ...o, engine: v })}
          />
        </div>
        <div class="switch-list">
          <Switch label="Excel vừa chiều ngang trang" description="Thu mọi cột của mỗi sheet vừa một trang ngang trước khi chuyển (không sửa tệp gốc)." checked={o.excelFitWidth} onChange={(v) => (convertOpts.value = { ...o, excelFitWidth: v })} />
        </div>
        {e !== null && !e.canConvert && (
          <Notice tone="warning">
            Máy chưa có bộ máy chuyển PDF. <InstallHint hint={e.libreofficeHint} />
          </Notice>
        )}
      </div>
    </Panel>
  );
}

function PagesOptions(): JSX.Element {
  const o = pagesOpts.value;
  return (
    <Panel title="Tách, xoay, xoá, trích trang" description="Cách nhập trang: 3 · 3,5,8 · 7-10 · 3,5,7-10. Mỗi việc tạo tệp mới, không sửa tệp gốc.">
      <div class="form-grid form-grid--wide">
        <TextInput label="Tách theo khoảng (mỗi phần một tệp)" value={o.ranges} placeholder="Để trống = mỗi trang một tệp" onInput={(v) => (pagesOpts.value = { ...o, ranges: v })} />
        <TextInput label="Trang cần xoay / xoá / trích" value={o.pages} placeholder="Ví dụ: 2,4-6" hint="Xoay mà để trống = xoay mọi trang. Trích giữ đúng thứ tự bạn nhập." onInput={(v) => (pagesOpts.value = { ...o, pages: v })} />
        <div class="field">
          <span class="field__label">Góc xoay</span>
          <Segmented
            label="Góc xoay"
            value={o.angle}
            options={[
              ["90", "90°"],
              ["180", "180°"],
              ["270", "−90°"],
            ]}
            onChange={(v) => (pagesOpts.value = { ...o, angle: v })}
          />
        </div>
      </div>
    </Panel>
  );
}

const POSITIONS: readonly (readonly [string, string])[] = [
  ["top_left", "Trái"],
  ["top_center", "Giữa"],
  ["top_right", "Phải"],
  ["bottom_left", "Trái"],
  ["bottom_center", "Giữa"],
  ["bottom_right", "Phải"],
];

function NumberOptions(): JSX.Element {
  const o = numberOpts.value;
  const sample: string = { trang_x_y: "Trang 1/10", trang_x: "Trang 1", x_y: "1/10", x: "1" }[o.format] ?? "1";
  return (
    <Panel title="Đánh số trang PDF" description="Thêm số trang lên mọi trang; trang xoay ngang vẫn đặt đúng chỗ.">
      <div class="number-layout">
        <div class="stack">
          <div class="field">
            <span class="field__label">Định dạng</span>
            <Segmented
              label="Định dạng"
              value={o.format}
              options={[
                ["trang_x_y", "Trang 1/10"],
                ["trang_x", "Trang 1"],
                ["x_y", "1/10"],
                ["x", "1"],
              ]}
              onChange={(v) => (numberOpts.value = { ...o, format: v })}
            />
          </div>
          <div class="form-grid">
            <NumberInput label="Cỡ chữ" value={o.fontSize} min={6} max={36} unit="pt" onInput={(v) => (numberOpts.value = { ...o, fontSize: v })} />
            <NumberInput label="Bỏ qua trang bìa" value={o.skipFirst} min={0} unit="trang" onInput={(v) => (numberOpts.value = { ...o, skipFirst: v })} />
            <NumberInput label="Bắt đầu từ số" value={o.startAt} min={1} onInput={(v) => (numberOpts.value = { ...o, startAt: v })} />
          </div>
        </div>
        <div class="field">
          <span class="field__label">Vị trí (bấm lên trang)</span>
          <div class="page-picker" role="radiogroup" aria-label="Vị trí số trang">
            {POSITIONS.map(([value, label]) => (
              <button
                key={value}
                type="button"
                role="radio"
                aria-checked={o.position === value}
                class={`page-picker__slot page-picker__slot--${value}`}
                title={`${value.startsWith("top") ? "Đầu" : "Cuối"} trang - ${label}`}
                onClick={() => (numberOpts.value = { ...o, position: value })}
              >
                {o.position === value ? sample : ""}
              </button>
            ))}
            <div class="page-picker__lines" aria-hidden="true">
              <span />
              <span />
              <span />
              <span />
              <span />
            </div>
          </div>
        </div>
      </div>
    </Panel>
  );
}

function CompressOptions(): JSX.Element {
  const o = compressOpts.value;
  const hasGs: boolean = engines.value?.ghostscript != null;
  return (
    <Panel title="Nén PDF" description="Giảm dung lượng để gửi email, Zalo. Chỉ ghi tệp mới khi thật sự nhỏ hơn.">
      <div class="stack">
        <div class="field">
          <span class="field__label">Mức nén</span>
          <Segmented
            label="Mức nén"
            value={o.level}
            options={[
              ["light", "Nhẹ — giữ ảnh"],
              ["medium", "Vừa — ảnh ≤ 2000 px"],
              ["strong", "Mạnh — ảnh ≤ 1400 px"],
            ]}
            onChange={(v) => (compressOpts.value = { ...o, level: v })}
          />
        </div>
        <div class="switch-list">
          <Switch
            label="Thử thêm Ghostscript"
            description={hasGs ? "Lấy bản nhỏ hơn giữa Workbee và Ghostscript." : "Máy chưa có Ghostscript (xem Hướng dẫn cài ở đầu trang)."}
            checked={o.useGhostscript && hasGs}
            onChange={(v) => (compressOpts.value = { ...o, useGhostscript: v })}
          />
        </div>
      </div>
    </Panel>
  );
}

function WatermarkPreview({ text, opacity, color, fontSize }: { text: string; opacity: number; color: string; fontSize: number }): JSX.Element {
  const width: number = 168;
  const size: number = watermarkPreviewSize(text, fontSize > 0 ? fontSize : null, width);
  return (
    <div class="wm-page" aria-label="Xem trước chữ chìm">
      <div class="wm-page__lines" aria-hidden="true">
        {Array.from({ length: 14 }, (_, i) => (
          <span key={i} style={{ width: `${i % 5 === 4 ? 55 : 92 - (i % 3) * 6}%` }} />
        ))}
      </div>
      <span class="wm-page__text" style={{ color, opacity, fontSize: `${size}px` }}>
        {text.trim() === "" ? "BẢN NHÁP" : text}
      </span>
    </div>
  );
}

function WatermarkOptions(): JSX.Element {
  const o = watermarkOpts.value;
  return (
    <Panel title="Chữ chìm cho Word và PDF" description="Chữ chéo mờ giữa mọi trang. Word dùng đúng kiểu Watermark của Word nên gỡ được ngay trong Word.">
      <div class="wm-layout">
        <div class="stack">
          <div class="row">
            {WATERMARK_PRESETS.map((p) => (
              <button key={p} type="button" class={`chip interactive ${o.text === p ? "chip--selected" : ""}`} onClick={() => (watermarkOpts.value = { ...o, text: p })}>
                {o.text === p && <Icon name="check" />}
                {p}
              </button>
            ))}
          </div>
          <TextInput label="Chữ chìm (hoặc tên đơn vị)" value={o.text} placeholder="Ví dụ: UBND XÃ AN BÌNH" onInput={(v) => (watermarkOpts.value = { ...o, text: v })} />
          <div class="field">
            <span class="field__label">Độ đậm</span>
            <Segmented
              label="Độ đậm"
              value={o.opacity}
              options={[
                ["0.1", "Rất nhạt"],
                ["0.2", "Nhạt"],
                ["0.35", "Vừa"],
                ["0.5", "Đậm"],
              ]}
              onChange={(v) => (watermarkOpts.value = { ...o, opacity: v })}
            />
          </div>
          <div class="form-grid">
            <div class="field">
              <label class="field__label" for="wm-color">
                Màu
              </label>
              <div class="row">
                <input id="wm-color" class="input wm-color" type="color" value={o.color} onInput={(e) => (watermarkOpts.value = { ...o, color: e.currentTarget.value })} />
                {["#808080", "#c5221f", "#0b57d0"].map((c) => (
                  <button key={c} type="button" class={`wm-swatch ${o.color === c ? "wm-swatch--on" : ""}`} style={{ background: c }} aria-label={`Màu ${c}`} onClick={() => (watermarkOpts.value = { ...o, color: c })} />
                ))}
              </div>
            </div>
            <NumberInput label="Cỡ chữ (0 = tự vừa trang)" value={o.fontSize} min={0} unit="pt" onInput={(v) => (watermarkOpts.value = { ...o, fontSize: v })} />
          </div>
        </div>
        <WatermarkPreview text={o.text} opacity={Number(o.opacity)} color={o.color} fontSize={o.fontSize} />
      </div>
    </Panel>
  );
}

/** Tổng hợp nén: tổng dung lượng trước → sau và mức giảm từng tệp. */
function CompressSummary(): JSX.Element | null {
  const state = job.value;
  if (state === null || state.owner !== owner("compress") || state.items.length === 0) return null;
  const rows: { name: string; info: CompressInfo }[] = state.items
    .map((r) => ({ name: r.input, info: parseCompressMessage(r.message) }))
    .filter((r): r is { name: string; info: CompressInfo } => r.info !== null);
  if (rows.length === 0) return null;
  const before: number = rows.reduce((s, r) => s + sizeToBytes(r.info.before), 0);
  const after: number = rows.reduce((s, r) => s + sizeToBytes(r.info.after), 0);
  const percent: number = before > 0 ? Math.round((100 * (before - after)) / before) : 0;
  return (
    <div class="stat-row enter-rise">
      <div class="stat">
        <span class="stat__value">{humanSize(before)}</span>
        <span class="stat__label">Trước</span>
      </div>
      <Icon name="arrow_forward" />
      <div class="stat">
        <span class="stat__value">{humanSize(after)}</span>
        <span class="stat__label">Sau</span>
      </div>
      <div class="stat stat--good">
        <span class="stat__value">−{percent}%</span>
        <span class="stat__label">Giảm</span>
      </div>
      <div class="compress-bars">
        {rows.map((r, i) => (
          <div key={r.name} class="compress-bar" style={{ animationDelay: `${i * 40}ms` }} title={`${r.info.before} → ${r.info.after}`}>
            <span class="compress-bar__fill" style={{ width: `${100 - r.info.percent}%` }} />
          </div>
        ))}
      </div>
    </div>
  );
}

function Actions({ t }: { t: Tab }): JSX.Element {
  const files: string[] = usable(t);
  const busy: boolean = job.value?.running === true;
  const none: boolean = files.length === 0;
  const o: string = owner(t);
  switch (t) {
    case "convert": {
      const c = convertOpts.value;
      return (
        <ActionBar owner={o} note={none ? "Chọn tệp Word, Excel hoặc PowerPoint." : `${files.length} tệp`}>
          <Button variant="filled" icon="picture_as_pdf" disabled={busy || none} onClick={() => void runTool(o, "Sang PDF", "pdf_convert", { paths: files, excelFitWidth: c.excelFitWidth, engine: c.engine })}>
            Chuyển sang PDF
          </Button>
        </ActionBar>
      );
    }
    case "merge":
      return (
        <ActionBar owner={o} note={files.length < 2 ? "Cần ít nhất 2 tệp PDF. Dùng mũi tên để sắp thứ tự." : `Gộp ${files.length} tệp theo thứ tự trên; tệp gộp nằm cạnh tệp đầu tiên.`}>
          <Button variant="filled" icon="call_merge" disabled={busy || files.length < 2} onClick={() => void runTool(o, "Gộp PDF", "pdf_merge", { paths: files })}>
            Gộp thành một PDF
          </Button>
        </ActionBar>
      );
    case "pages": {
      const p = pagesOpts.value;
      const pagesOp = (op: string, title: string): void => void runTool(o, title, "pdf_pages", { paths: files, op, pages: p.pages, angle: Number(p.angle) });
      return (
        <ActionBar owner={o} note={none ? "Chọn tệp PDF." : null}>
          <Button variant="text" danger icon="delete" disabled={busy || none || p.pages.trim() === ""} onClick={() => pagesOp("delete", "Xoá trang")}>
            Xoá trang
          </Button>
          <Button variant="outlined" icon="file_copy" disabled={busy || none || p.pages.trim() === ""} onClick={() => pagesOp("extract", "Trích trang")}>
            Trích trang
          </Button>
          <Button variant="outlined" icon="rotate_right" disabled={busy || none} onClick={() => pagesOp("rotate", "Xoay trang")}>
            Xoay
          </Button>
          <Button variant="filled" icon="content_cut" disabled={busy || none} onClick={() => void runSplit(files, p.ranges)}>
            Tách
          </Button>
        </ActionBar>
      );
    }
    case "number": {
      const n = numberOpts.value;
      return (
        <ActionBar owner={o} note={none ? "Chọn tệp PDF." : null}>
          <Button
            variant="filled"
            icon="format_list_numbered"
            disabled={busy || none}
            onClick={() =>
              void runTool(o, "Đánh số trang", "pdf_number", {
                paths: files,
                position: n.position,
                format: n.format,
                fontSize: n.fontSize > 0 ? n.fontSize : 11,
                skipFirst: Math.max(0, Math.floor(n.skipFirst || 0)),
                startAt: Math.max(1, Math.floor(n.startAt || 1)),
              })
            }
          >
            Đánh số trang
          </Button>
        </ActionBar>
      );
    }
    case "compress": {
      const c = compressOpts.value;
      const hasGs: boolean = engines.value?.ghostscript != null;
      return (
        <ActionBar owner={o} note={none ? "Chọn tệp PDF." : null}>
          <Button variant="filled" icon="compress" disabled={busy || none} onClick={() => void runTool(o, "Nén PDF", "pdf_compress", { paths: files, level: c.level, useGhostscript: c.useGhostscript && hasGs })}>
            Nén
          </Button>
        </ActionBar>
      );
    }
    case "watermark": {
      const w = watermarkOpts.value;
      return (
        <ActionBar owner={o} note={none ? "Chọn tệp Word (.docx) hoặc PDF." : null}>
          <Button variant="outlined" icon="close" disabled={busy || none} onClick={() => void runTool(o, "Gỡ chữ chìm", "watermark_remove", { paths: files })}>
            Gỡ chữ chìm
          </Button>
          <Button
            variant="filled"
            icon="branding_watermark"
            disabled={busy || none || w.text.trim() === ""}
            onClick={() =>
              void runTool(o, "Chèn chữ chìm", "watermark_add", {
                paths: files,
                text: w.text,
                opacity: Number(w.opacity),
                color: w.color,
                fontSize: w.fontSize > 0 ? w.fontSize : null,
              })
            }
          >
            Chèn chữ chìm
          </Button>
        </ActionBar>
      );
    }
  }
}

const OPTIONS: Record<Tab, () => JSX.Element | null> = {
  convert: ConvertOptions,
  merge: () => null,
  pages: PagesOptions,
  number: NumberOptions,
  compress: CompressOptions,
  watermark: WatermarkOptions,
};

const PICKER_TITLE: Record<Tab, string> = {
  convert: "Kéo thả tệp Word, Excel, PowerPoint vào đây",
  merge: "Kéo thả các tệp PDF cần gộp",
  pages: "Kéo thả tệp PDF vào đây",
  number: "Kéo thả tệp PDF vào đây",
  compress: "Kéo thả tệp PDF cần nén",
  watermark: "Kéo thả tệp Word hoặc PDF vào đây",
};

export function PdfPage({ meta }: { meta: PageMeta }): JSX.Element {
  useEffect(loadEngines, []);
  const t: Tab = tab.value;
  const Options = OPTIONS[t];
  const exts: readonly string[] = extensionsFor(t);
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <EngineStrip />
      <Tabs value={t} tabs={TABS} onChange={(v) => (tab.value = v)} />
      <div class="stack stack--lg enter-fade" key={t}>
        <Panel title={t === "merge" ? "Tệp cần gộp" : "Tệp cần xử lý"} description={t === "merge" ? "Thứ tự trong danh sách là thứ tự trang trong tệp gộp." : undefined}>
          <FilePicker
            list={filesOf(`pdf-${t}`)}
            extensions={exts}
            folders={t !== "merge"}
            orderable={t === "merge"}
            title={PICKER_TITLE[t]}
            accepts={(f) => hasExtension(f.path, f.isDir, exts)}
          />
        </Panel>
        <Options />
        <JobResults owner={owner(t)} extra={t === "compress" ? <CompressSummary /> : undefined} />
        <Actions t={t} />
      </div>
    </div>
  );
}
