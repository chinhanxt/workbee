// Excel nâng cao: xử lý theo cột, gộp/tách workbook, hiện phần ẩn, nén ảnh trong file Office.
// Lõi: crates/workbee-office/src/excel_tools và media_compress.rs (công cụ xl_*, media_compress).
import "../design/pages-excel.css";
import type { JSX } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker, SingleFile, useDrop } from "../components/files";
import { Button, Icon, IconButton, Notice, NumberInput, PageHead, Panel, Segmented, Select, Skeleton, Switch, Tabs, TextInput, ToolGlyph, ripple } from "../components/ui";
import {
  COLUMN_OPS,
  columnArgs,
  EXCEL_EXT,
  firstNamedColumn,
  suggestColumn,
  humanSize,
  OFFICE_EXT,
  savedPercent,
  type ColumnOp,
  type ColumnResult,
  type OutputMode,
  type SheetSummary,
} from "../lib/excel";
import { baseName, errorText, extensionOf, pickFolder, pickSave, reveal, tool, type FileReport } from "../lib/ipc";
import { job, runTool } from "../lib/job";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

type Tab = "columns" | "combine" | "media";

const OWNER = "excel-tools";
const tab = signal<Tab>("columns");
const output = signal<OutputMode>("new_file");

/** Đưa danh sách kết quả vào khung kết quả chung (hiện dần như mọi việc khác). */
function publish(title: string, items: FileReport[]): void {
  job.value = { owner: OWNER, title, running: false, done: items.length, total: items.length, items, error: null, startedAt: Date.now() };
}

function OutputChoice(): JSX.Element {
  return (
    <div class="row">
      <span class="field__label" style={{ marginRight: "8px" }}>
        Ghi kết quả
      </span>
      <Segmented
        label="Ghi kết quả"
        value={output.value}
        options={[
          ["new_file", "Tạo tệp mới (-vp)"],
          ["overwrite", "Ghi đè tệp gốc"],
        ]}
        onChange={(v) => (output.value = v)}
      />
    </div>
  );
}

// ------------------------------------------------------------------ Theo cột

const col = {
  file: signal<string | null>(null),
  sheets: signal<SheetSummary[] | null>(null),
  loading: signal<boolean>(false),
  sheet: signal<string>(""),
  headerRow: signal<number>(1),
  column: signal<string>(""),
  op: signal<string>("split_name"),
  joinColumns: signal<string[]>([]),
  separator: signal<string>(" "),
  currency: signal<boolean>(true),
  chan: signal<boolean>(false),
  at: signal<string>(""),
  header: signal<string>(""),
  result: signal<ColumnResult | null>(null),
  error: signal<string | null>(null),
};

async function inspect(path: string): Promise<void> {
  col.file.value = path;
  col.loading.value = true;
  col.error.value = null;
  col.result.value = null;
  try {
    const result = await tool<{ sheets: SheetSummary[] }>("xl_inspect", { path, headerRow: col.headerRow.value });
    col.sheets.value = result.sheets;
    const keep: SheetSummary | undefined = result.sheets.find((s) => s.name === col.sheet.value);
    const chosen: SheetSummary | undefined = keep ?? result.sheets.find((s) => !s.hidden) ?? result.sheets[0];
    col.sheet.value = chosen?.name ?? "";
    if (!chosen?.columns.some((c) => c.letter === col.column.value) || keep === undefined) col.column.value = suggestColumn(chosen, col.op.value);
    col.joinColumns.value = col.joinColumns.value.filter((l) => chosen?.columns.some((c) => c.letter === l));
  } catch (error: unknown) {
    col.sheets.value = null;
    col.error.value = errorText(error);
  } finally {
    col.loading.value = false;
  }
}

function ColumnCards({ sheet, op }: { sheet: SheetSummary; op: ColumnOp }): JSX.Element {
  const multi: boolean = op.id === "join";
  const picked: string[] = col.joinColumns.value;
  return (
    <div class="xl-col-grid" role="listbox" aria-multiselectable={multi}>
      {sheet.columns.map((c, i) => {
        const order: number = picked.indexOf(c.letter);
        const selected: boolean = multi ? order >= 0 : col.column.value === c.letter;
        return (
          <button
            key={c.letter}
            type="button"
            role="option"
            aria-selected={selected}
            class="xl-col-card interactive"
            style={{ animationDelay: `${Math.min(i, 10) * 20}ms` }}
            onPointerDown={ripple}
            onClick={() => {
              if (multi) col.joinColumns.value = order >= 0 ? picked.filter((l) => l !== c.letter) : [...picked, c.letter];
              else col.column.value = c.letter;
            }}
          >
            <span class="xl-col-card__letter">{multi && order >= 0 ? order + 1 : c.letter}</span>
            <span class="xl-col-card__text">
              <span class="xl-col-card__head">{c.header !== "" ? c.header : `Cột ${c.letter}`}</span>
              <span class="xl-col-card__sample">{c.sample.slice(0, 3).filter((v) => v !== "").join(" · ") || "Trống"}</span>
            </span>
          </button>
        );
      })}
    </div>
  );
}

function OpOptions({ op }: { op: ColumnOp }): JSX.Element | null {
  const fields: JSX.Element[] = [];
  if (op.newColumn) {
    const placeholder: string = op.id === "age" ? "Tuổi" : op.id === "join" ? "Ghép" : "Bằng chữ";
    fields.push(<TextInput key="h" label="Tiêu đề cột mới" value={col.header.value} placeholder={placeholder} hint="Để trống thì dùng tên mặc định." onInput={(v) => (col.header.value = v)} />);
  }
  if (op.id === "join") fields.push(<TextInput key="s" label="Dấu nối giữa các cột" value={col.separator.value} onInput={(v) => (col.separator.value = v)} />);
  if (op.id === "age") fields.push(<TextInput key="a" label="Tính đến ngày" value={col.at.value} placeholder="dd/mm/yyyy" hint="Để trống là hôm nay." onInput={(v) => (col.at.value = v)} />);
  const switches: JSX.Element[] = [];
  if (op.id === "number_words") {
    switches.push(<Switch key="c" label="Thêm “đồng”" checked={col.currency.value} onChange={(v) => (col.currency.value = v)} />);
    switches.push(<Switch key="ch" label="Thêm “chẵn” khi số tròn" checked={col.chan.value} onChange={(v) => (col.chan.value = v)} />);
  }
  if (fields.length === 0 && switches.length === 0) return null;
  return (
    <div class="stack enter-fade" key={op.id}>
      {fields.length > 0 && <div class="form-grid">{fields}</div>}
      {switches.length > 0 && <div class="switch-list">{switches}</div>}
    </div>
  );
}

function ColumnResultView({ result }: { result: ColumnResult }): JSX.Element {
  const target: string | null = result.output ?? col.file.value;
  return (
    <section class="stack enter-rise" aria-live="polite">
      <Notice tone="success" action={target ? <Button variant="text" icon="folder_open" onClick={() => void reveal(target)}>Mở thư mục</Button> : undefined}>
        {result.message}
      </Notice>
      {result.warnings.map((w) => (
        <Notice key={w} tone="warning">
          {w}
        </Notice>
      ))}
      {result.duplicates.length > 0 && (
        <Panel title={`Giá trị trùng (${result.duplicates.length})`} description="Các ô trùng đã được tô nền vàng trong tệp kết quả.">
          <div class="xl-table-wrap">
            <table class="xl-table">
              <thead>
                <tr>
                  <th>Giá trị</th>
                  <th>Số lần</th>
                  <th>Các dòng</th>
                </tr>
              </thead>
              <tbody>
                {result.duplicates.map((d) => (
                  <tr key={d.value}>
                    <td class="xl-table__value">{d.value}</td>
                    <td>{d.rows.length}</td>
                    <td class="muted">{d.rows.join(", ")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Panel>
      )}
      {result.invalid.length > 0 && (
        <Panel title={`Ô không hợp lệ (${result.invalid.length})`}>
          <ul class="xl-invalid">
            {result.invalid.slice(0, 100).map((i) => (
              <li key={i}>{i}</li>
            ))}
          </ul>
          {result.invalid.length > 100 && <p class="t-body-sm muted">… và {result.invalid.length - 100} ô khác.</p>}
        </Panel>
      )}
    </section>
  );
}

function ColumnsTab(): JSX.Element {
  const headerTimer = useRef<number>(0);
  useDrop((paths) => {
    const first: string | undefined = paths.find((p) => EXCEL_EXT.includes(extensionOf(p)));
    if (first) void inspect(first);
    else toast("Kéo thả một tệp Excel (.xlsx).");
  });
  const sheets: SheetSummary[] | null = col.sheets.value;
  const sheet: SheetSummary | undefined = sheets?.find((s) => s.name === col.sheet.value);
  const op: ColumnOp = COLUMN_OPS.find((o) => o.id === col.op.value) ?? COLUMN_OPS[0]!;
  const busy: boolean = job.value?.running === true;
  const ready: boolean = col.file.value !== null && sheet !== undefined && (op.id !== "join" || col.joinColumns.value.length >= 2);

  const run = async (): Promise<void> => {
    if (col.file.value === null) return;
    col.result.value = null;
    const result: ColumnResult | null = await runTool<ColumnResult>(OWNER, op.title, "xl_column", {
      ...columnArgs({
        file: col.file.value,
        sheet: col.sheet.value,
        column: col.column.value,
        headerRow: col.headerRow.value,
        op: op.id,
        joinColumns: col.joinColumns.value,
        separator: col.separator.value,
        currency: col.currency.value,
        chan: col.chan.value,
        at: col.at.value,
        header: col.header.value,
        output: output.value,
      }),
    });
    if (result !== null) {
      col.result.value = result;
      // Ghi đè thì đọc lại cấu trúc để thấy cột mới.
      if (output.value === "overwrite") void inspect(col.file.value);
    }
  };

  return (
    <>
      <Panel title="Bảng tính" description="Chọn một tệp Excel; Workbee đọc các sheet và cột để bạn chọn.">
        <SingleFile
          label="Tệp Excel"
          value={col.file.value}
          extensions={EXCEL_EXT}
          onChange={(p) => {
            if (p === null) {
              col.file.value = null;
              col.sheets.value = null;
              col.result.value = null;
            } else void inspect(p);
          }}
        />
      </Panel>
      {col.error.value && (
        <Notice tone="error" onClose={() => (col.error.value = null)}>
          {col.error.value}
        </Notice>
      )}
      {col.loading.value && sheets === null && (
        <Panel title="Đang đọc bảng tính…">
          <Skeleton rows={4} />
        </Panel>
      )}
      {sheets !== null && (
        <Panel
          title="Sheet và cột"
          description={op.noColumn ? "Việc này xét cả vùng dữ liệu của sheet." : op.id === "join" ? "Bấm các cột theo thứ tự muốn ghép." : "Bấm chọn cột cần xử lý."}
          actions={col.loading.value ? <span class="spinner spinner--sm" /> : undefined}
        >
          <div class="stack">
            <div class="row xl-sheet-row">
              {sheets.map((s) => (
                <button
                  key={s.name}
                  type="button"
                  class={`chip interactive ${s.name === col.sheet.value ? "chip--selected" : ""}`}
                  onPointerDown={ripple}
                  onClick={() => {
                    col.sheet.value = s.name;
                    col.column.value = suggestColumn(s, col.op.value);
                    col.joinColumns.value = [];
                  }}
                >
                  {s.name === col.sheet.value ? <Icon name="check" /> : s.hidden ? <Icon name="visibility_off" /> : <Icon name="table_chart" />}
                  {s.name}
                  <span class="xl-chip-meta">{s.hidden ? "ẩn · " : ""}{s.rows} dòng</span>
                </button>
              ))}
            </div>
            <div class="form-grid">
              <NumberInput
                label="Dòng tiêu đề"
                value={col.headerRow.value}
                min={0}
                hint="0 nếu bảng không có dòng tiêu đề."
                onInput={(v) => {
                  const n: number = Math.max(0, Math.floor(v || 0));
                  col.headerRow.value = n;
                  window.clearTimeout(headerTimer.current);
                  headerTimer.current = window.setTimeout(() => col.file.value && void inspect(col.file.value), 450);
                }}
              />
            </div>
            {!op.noColumn && sheet && <ColumnCards sheet={sheet} op={op} />}
          </div>
        </Panel>
      )}
      <Panel title="Việc cần làm">
        <div class="stack stack--lg">
          <div class="xl-op-grid" role="radiogroup" aria-label="Việc cần làm">
            {COLUMN_OPS.map((o) => (
              <button
                key={o.id}
                type="button"
                role="radio"
                aria-checked={o.id === op.id}
                class="xl-op-card interactive"
                onPointerDown={ripple}
                onClick={() => {
                  col.op.value = o.id;
                  col.column.value = suggestColumn(col.sheets.value?.find((x) => x.name === col.sheet.value), o.id);
                  col.header.value = "";
                }}
              >
                <ToolGlyph icon={o.icon} tone={o.id === op.id ? "blue" : "gray"} small />
                <span class="xl-op-card__text">
                  <span class="t-label">{o.title}</span>
                  <span class="t-body-sm muted">{o.description}</span>
                </span>
              </button>
            ))}
          </div>
          <OpOptions op={op} />
          <OutputChoice />
        </div>
      </Panel>
      {col.result.value && <ColumnResultView result={col.result.value} />}
      <JobResults owner={OWNER} />
      <ActionBar owner={OWNER} note={col.file.value === null ? "Chọn tệp Excel để bắt đầu." : op.id === "join" && col.joinColumns.value.length < 2 ? "Chọn ít nhất hai cột để ghép." : null}>
        <Button variant="filled" icon={op.icon} disabled={busy || !ready} onClick={() => void run()}>
          {op.title}
        </Button>
      </ActionBar>
    </>
  );
}

// ------------------------------------------------------------------ Gộp & tách

const books = filesOf("xl-books");
const combine = {
  sheet: signal<string>(""),
  headerRow: signal<number>(1),
  addSource: signal<boolean>(true),
  rowsCols: signal<boolean>(true),
};

interface CombineAction {
  id: string;
  title: string;
  description: string;
  icon: "call_merge" | "stacks" | "call_split" | "visibility";
  min: number;
  run: () => Promise<void>;
}

async function stack(): Promise<void> {
  const out: string | null = await pickSave("Gop-du-lieu.xlsx", ["xlsx"], "Excel");
  if (out === null) return;
  const r = await runTool<{ output: string; files: number; rows: number; warnings: string[] }>(OWNER, "Gộp dữ liệu", "xl_stack", {
    paths: books.value.map((b) => b.path),
    sheet: combine.sheet.value,
    headerRow: combine.headerRow.value,
    addSourceColumn: combine.addSource.value,
    out,
  });
  if (r === null) return;
  publish("Gộp dữ liệu", [
    { input: r.output, output: r.output, ok: true, message: `Gộp ${r.files} tệp, ${r.rows} dòng dữ liệu` },
    ...r.warnings.map((w) => ({ input: r.output, output: null, ok: false, message: w })),
  ]);
}

async function combineSheets(): Promise<void> {
  const out: string | null = await pickSave("Gop-sheet.xlsx", ["xlsx"], "Excel");
  if (out === null) return;
  const r = await runTool<{ output: string; sheets: string[]; warnings: string[] }>(OWNER, "Gộp sheet", "xl_combine_sheets", { paths: books.value.map((b) => b.path), out });
  if (r === null) return;
  publish("Gộp sheet", [
    { input: r.output, output: r.output, ok: true, message: `${r.sheets.length} sheet: ${r.sheets.join(", ")}` },
    ...r.warnings.map((w) => ({ input: r.output, output: null, ok: false, message: w })),
  ]);
}

async function splitSheets(): Promise<void> {
  const dir: string | null = await pickFolder();
  if (dir === null) return;
  const items: FileReport[] = [];
  for (const book of books.value) {
    const r = await runTool<{ outputs: { sheet: string; path: string }[]; warnings: string[] }>(OWNER, `Tách ${baseName(book.path)}`, "xl_split_sheets", { path: book.path, outDir: dir });
    if (r === null) {
      items.push({ input: book.path, output: null, ok: false, message: job.value?.error ?? "Không tách được." });
      continue;
    }
    items.push(...r.outputs.map((o) => ({ input: book.path, output: o.path, ok: true, message: `Sheet “${o.sheet}”` })));
    items.push(...r.warnings.map((w) => ({ input: book.path, output: null, ok: false, message: w })));
    publish("Tách sheet", [...items]);
  }
  publish("Tách sheet", items);
}

async function unhide(): Promise<void> {
  const r = await runTool<{ files: FileReport[] }>(OWNER, "Hiện phần bị ẩn", "xl_unhide", {
    paths: books.value.map((b) => b.path),
    rowsCols: combine.rowsCols.value,
    output: output.value,
  });
  if (r !== null) publish("Hiện phần bị ẩn", r.files);
}

const COMBINE_ACTIONS: readonly CombineAction[] = [
  { id: "stack", title: "Gộp dữ liệu thành một bảng", description: "Nối các bảng cùng cấu trúc (báo cáo các đơn vị) vào một sheet, khớp cột theo tiêu đề.", icon: "call_merge", min: 2, run: stack },
  { id: "combine", title: "Gộp mọi sheet vào một tệp", description: "Mỗi sheet của mỗi tệp thành một sheet trong tệp mới.", icon: "stacks", min: 1, run: combineSheets },
  { id: "split", title: "Tách từng sheet ra tệp riêng", description: "Mỗi sheet thành một tệp, giữ nguyên định dạng.", icon: "call_split", min: 1, run: splitSheets },
  { id: "unhide", title: "Hiện sheet, hàng, cột bị ẩn", description: "Hiện mọi sheet ẩn (cả sheet ẩn sâu) và tuỳ chọn hàng/cột ẩn.", icon: "visibility", min: 1, run: unhide },
];

function CombineTab(): JSX.Element {
  const busy: boolean = job.value?.running === true;
  const count: number = books.value.length;
  return (
    <>
      <Panel title="Tệp Excel" description="Chọn các tệp cần gộp, tách hoặc hiện phần ẩn.">
        <FilePicker list={books} extensions={EXCEL_EXT} folders={false} />
      </Panel>
      <Panel title="Tuỳ chọn">
        <div class="stack stack--lg">
          <div class="form-grid">
            <TextInput label="Sheet lấy dữ liệu khi gộp" value={combine.sheet.value} placeholder="Trống = sheet đầu tiên" onInput={(v) => (combine.sheet.value = v)} />
            <NumberInput label="Dòng tiêu đề" value={combine.headerRow.value} min={0} onInput={(v) => (combine.headerRow.value = Math.max(0, Math.floor(v || 0)))} />
          </div>
          <div class="switch-list">
            <Switch label="Thêm cột “Nguồn”" description="Ghi tên tệp gốc của từng dòng khi gộp dữ liệu." checked={combine.addSource.value} onChange={(v) => (combine.addSource.value = v)} />
            <Switch label="Hiện cả hàng và cột ẩn" description="Dùng cho việc hiện phần bị ẩn." checked={combine.rowsCols.value} onChange={(v) => (combine.rowsCols.value = v)} />
          </div>
          <OutputChoice />
        </div>
      </Panel>
      <div class="xl-action-grid">
        {COMBINE_ACTIONS.map((a, i) => (
          <div key={a.id} class="xl-action-card" style={{ animationDelay: `${i * 40}ms` }}>
            <ToolGlyph icon={a.icon} tone="green" small />
            <div class="stack stack--sm" style={{ flex: 1, minWidth: 0 }}>
              <span class="t-title">{a.title}</span>
              <span class="t-body-sm muted">{a.description}</span>
            </div>
            <Button variant={a.id === "stack" ? "filled" : "tonal"} small disabled={busy || count < a.min} title={count < a.min ? `Cần ít nhất ${a.min} tệp` : undefined} onClick={() => void a.run()}>
              Chạy
            </Button>
          </div>
        ))}
      </div>
      <JobResults owner={OWNER} />
    </>
  );
}

// ------------------------------------------------------------------ Nén ảnh

interface MediaFile extends FileReport {
  before: number;
  after: number;
}

const media = filesOf("xl-media");
const maxPixels = signal<string>("1920");
const quality = signal<number>(80);
const mediaResult = signal<{ files: MediaFile[]; totalBefore: number; totalAfter: number } | null>(null);

function SizeBar({ before, after }: { before: number; after: number }): JSX.Element {
  const [width, setWidth] = useState<number>(100);
  const ratio: number = before > 0 ? Math.min(100, (after / before) * 100) : 100;
  // WHY rAF: vẽ trước ở 100% rồi co về tỉ lệ thật để thanh "rút lại" có chuyển động.
  useEffect(() => {
    const id: number = window.requestAnimationFrame(() => setWidth(ratio));
    return () => window.cancelAnimationFrame(id);
  }, [ratio]);
  return (
    <div class="xl-size-bar" aria-hidden="true">
      <div class="xl-size-bar__fill" style={{ width: `${width}%` }} />
    </div>
  );
}

function MediaTab(): JSX.Element {
  const busy: boolean = job.value?.running === true;
  const result = mediaResult.value;
  const run = async (): Promise<void> => {
    mediaResult.value = null;
    const r = await runTool<{ files: MediaFile[]; totalBefore: number; totalAfter: number }>(OWNER, "Nén ảnh", "media_compress", {
      paths: media.value.map((m) => m.path),
      maxPixels: Number(maxPixels.value),
      quality: quality.value,
      output: output.value,
    });
    if (r !== null) mediaResult.value = r;
  };
  return (
    <>
      <Panel title="Tệp Office" description="Word, Excel, PowerPoint có ảnh chèn bên trong. Ảnh nền trong suốt giữ nguyên trong suốt; chỉ thay khi bản mới nhỏ hơn.">
        <FilePicker list={media} extensions={OFFICE_EXT} />
      </Panel>
      <Panel title="Mức nén">
        <div class="stack stack--lg">
          <div class="form-grid form-grid--wide">
            <Select
              label="Cạnh dài tối đa của ảnh"
              value={maxPixels.value}
              options={[
                ["1280", "1280 px — gửi Zalo, email"],
                ["1600", "1600 px"],
                ["1920", "1920 px — Full HD (mặc định)"],
                ["2560", "2560 px — in ấn đẹp"],
                ["3840", "3840 px — gần như nguyên bản"],
              ]}
              onChange={(v) => (maxPixels.value = v)}
            />
            <div class="field">
              <label class="field__label" for="xl-quality">
                Chất lượng JPEG
              </label>
              <div class="xl-range">
                <input id="xl-quality" type="range" class="range" min={40} max={95} step={1} value={quality.value} onInput={(e) => (quality.value = Number(e.currentTarget.value))} />
                <span class="xl-range__value">{quality.value}</span>
              </div>
              <span class="field__hint">Thấp hơn: tệp nhỏ hơn, ảnh kém nét hơn.</span>
            </div>
          </div>
          <OutputChoice />
        </div>
      </Panel>
      {result && (
        <section class="results enter-rise" aria-live="polite">
          <div class="results__summary">
            <h2 class="t-title">
              Tổng: {humanSize(result.totalBefore)} → {humanSize(result.totalAfter)}
              <span class="muted t-body" style={{ marginLeft: "8px" }}>
                giảm {savedPercent(result.totalBefore, result.totalAfter)}%
              </span>
            </h2>
          </div>
          {result.files.map((f, i) => {
            const target: string = f.output ?? f.input;
            return (
              <div key={`${f.input}-${i}`} class={`result-row ${f.ok ? "" : "result-row--err"}`} style={{ animationDelay: `${Math.min(i, 6) * 40}ms` }}>
                <span class={`result-row__status ${f.ok ? "result-row__status--ok" : "result-row__status--err"}`}>
                  <Icon name={f.ok ? "compress" : "error"} />
                </span>
                <div style={{ minWidth: 0 }} class="stack stack--sm">
                  <div class="row row--between">
                    <span class="result-row__name" title={target}>
                      {baseName(target)}
                    </span>
                    {f.ok && (
                      <span class="t-body-sm muted">
                        {humanSize(f.before)} → <strong style={{ color: "var(--on-surface)" }}>{humanSize(f.after)}</strong>
                      </span>
                    )}
                  </div>
                  {f.ok && <SizeBar before={f.before} after={f.after} />}
                  <span class="result-row__msg">{f.message}</span>
                </div>
                <IconButton icon="folder_open" label="Mở thư mục chứa tệp" small onClick={() => void reveal(target)} />
              </div>
            );
          })}
        </section>
      )}
      <JobResults owner={OWNER} />
      <ActionBar owner={OWNER} note={media.value.length === 0 ? "Chọn tệp để bắt đầu." : null}>
        <Button variant="filled" icon="compress" disabled={busy || media.value.length === 0} onClick={() => void run()}>
          Nén ảnh
        </Button>
      </ActionBar>
    </>
  );
}

// ------------------------------------------------------------------ Trang

export function ExcelToolsPage({ meta }: { meta: PageMeta }): JSX.Element {
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <Tabs
        value={tab.value}
        tabs={[
          ["columns", "Theo cột", "view_column"],
          ["combine", "Gộp & tách", "call_merge"],
          ["media", "Nén ảnh", "image"],
        ]}
        onChange={(t) => {
          tab.value = t;
          if (job.value?.owner === OWNER && !job.value.running) job.value = null;
        }}
      />
      <div class="stack stack--lg enter-fade" key={tab.value}>
        {tab.value === "columns" ? <ColumnsTab /> : tab.value === "combine" ? <CombineTab /> : <MediaTab />}
      </div>
    </div>
  );
}
