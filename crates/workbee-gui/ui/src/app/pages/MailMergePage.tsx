// Trộn thư: danh sách Excel/CSV + mẫu Word → mỗi dòng một tệp hoặc một tệp gộp. Ba bước nối tiếp.
import "../design/pages-admin.css";
import type { ComponentChildren, JSX } from "preact";
import { useEffect } from "preact/hooks";
import { signal } from "@preact/signals";
import { DATA_EXTENSIONS, defaultPattern, dirName, extensionOf, FILTER_LABELS, joinPath, missingFields, WORD_EXTENSIONS, type FieldInfo } from "../lib/admin-logic";
import { ActionBar } from "../components/feedback";
import { SingleFile, useDrop } from "../components/files";
import { Button, Icon, IconButton, NumberInput, Notice, PageHead, Panel, Segmented, Select, Skeleton, TextInput } from "../components/ui";
import { baseName, errorText, reveal, tool } from "../lib/ipc";
import { job, runTool } from "../lib/job";
import { toast } from "../lib/store";
import { previewFileName } from "./admin-preview";
import type { PageMeta } from "./registry";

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

const OWNER = "mail-merge";

// Trạng thái giữ khi chuyển trang rồi quay lại.
const data = signal<string | null>(null);
const sheet = signal<string>("");
const headerRow = signal<number>(1);
const inspect = signal<Inspect | null>(null);
const inspecting = signal<boolean>(false);
const template = signal<string | null>(null);
const fields = signal<FieldInfo[] | null>(null);
const loadingFields = signal<boolean>(false);
const mode = signal<"files" | "single">("files");
const pattern = signal<string>("");
const rows = signal<string>("");
const outDir = signal<string | null>(null);
const result = signal<MergeResult | null>(null);
const error = signal<string | null>(null);

async function loadData(): Promise<void> {
  if (data.value === null) return;
  inspecting.value = true;
  error.value = null;
  try {
    const info: Inspect = await tool<Inspect>("merge_inspect", {
      data: data.value,
      sheet: sheet.value === "" ? null : sheet.value,
      headerRow: Math.max(1, headerRow.value || 1),
    });
    inspect.value = info;
    sheet.value = info.sheet;
    if (pattern.value === "") pattern.value = defaultPattern(info.columns);
    if (outDir.value === null) outDir.value = joinPath(dirName(data.value), "tron-thu");
  } catch (e: unknown) {
    inspect.value = null;
    error.value = errorText(e);
  } finally {
    inspecting.value = false;
  }
  await loadFields();
}

async function loadFields(): Promise<void> {
  if (template.value === null) {
    fields.value = null;
    return;
  }
  loadingFields.value = true;
  try {
    const res = await tool<{ fields: FieldInfo[] }>("merge_fields", { template: template.value, columns: inspect.value?.columns ?? null });
    fields.value = res.fields;
  } catch (e: unknown) {
    fields.value = null;
    error.value = errorText(e);
  } finally {
    loadingFields.value = false;
  }
}

function setData(path: string | null): void {
  data.value = path;
  sheet.value = "";
  inspect.value = null;
  result.value = null;
  if (path !== null) void loadData();
}

function setTemplate(path: string | null): void {
  template.value = path;
  result.value = null;
  void loadFields();
}

async function runMerge(): Promise<void> {
  result.value = null;
  const res: MergeResult | null = await runTool<MergeResult>(OWNER, "Trộn thư", "merge_run", {
    data: data.value,
    sheet: sheet.value === "" ? null : sheet.value,
    headerRow: Math.max(1, headerRow.value || 1),
    template: template.value,
    mode: mode.value,
    outDir: outDir.value,
    fileNamePattern: pattern.value,
    rows: rows.value.trim() === "" ? null : rows.value,
  });
  if (res !== null) {
    result.value = res;
    const first: string | undefined = res.outputs[0];
    toast(mode.value === "single" ? `Đã gộp ${res.count} bản ghi vào một tệp` : `Đã tạo ${res.outputs.length} tệp`, first ? { label: "Mở thư mục", run: () => void reveal(first) } : undefined);
  }
}

function Step(props: { n: number; title: string; summary?: string; state: "active" | "done" | "locked"; children?: ComponentChildren }): JSX.Element {
  return (
    <section class={`step step--${props.state}`}>
      <span class="step__num">{props.state === "done" ? <Icon name="check" /> : props.n}</span>
      <div class="step__head">
        <h2 class="t-title">{props.title}</h2>
        {props.summary && <p class="t-body-sm muted">{props.summary}</p>}
      </div>
      {props.state !== "locked" && props.children && <div class="step__body">{props.children}</div>}
    </section>
  );
}

function DataTable({ info }: { info: Inspect }): JSX.Element {
  return (
    <div class="data-table-wrap">
      <table class="merge-table">
        <thead>
          <tr>
            <th class="data-table__index">#</th>
            {info.columns.map((c, i) => (
              <th key={i}>{c}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {info.rows.map((row, i) => (
            <tr key={i}>
              <td class="data-table__index">{i + 1}</td>
              {info.columns.map((_, j) => (
                <td key={j} title={row[j] ?? ""}>
                  {row[j] ?? ""}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function FieldChips({ list }: { list: FieldInfo[] }): JSX.Element {
  return (
    <div class="chip-list">
      {list.map((f, i) => (
        <span
          key={`${f.name}-${f.filter ?? ""}`}
          class={`chip ${f.matched === false ? "chip--status-missing" : "chip--status-ok"}`}
          style={{ animationDelay: `${Math.min(i, 10) * 30}ms` }}
          title={f.matched === false ? "Không có cột cùng tên: trường sẽ để trống" : "Khớp cột dữ liệu"}
        >
          <Icon name={f.matched === false ? "warning" : "check"} />
          {f.name}
          {f.filter !== null && <span class="muted">· {FILTER_LABELS[f.filter] ?? f.filter}</span>}
        </span>
      ))}
    </div>
  );
}

export function MailMergePage({ meta }: { meta: PageMeta }): JSX.Element {
  // Kéo thả: tệp Excel/CSV vào bước 1, tệp Word vào bước 2.
  useDrop((paths) => {
    for (const p of paths) {
      const ext: string = extensionOf(p);
      if (DATA_EXTENSIONS.includes(ext)) setData(p);
      else if (WORD_EXTENSIONS.includes(ext)) setTemplate(p);
    }
  });
  useEffect(() => {
    if (data.value !== null && inspect.value === null && !inspecting.value) void loadData();
  }, []);

  const info: Inspect | null = inspect.value;
  const dataDone: boolean = info !== null;
  const templateDone: boolean = dataDone && template.value !== null && fields.value !== null;
  const missing: string[] = fields.value ? missingFields(fields.value) : [];
  const busy: boolean = job.value?.running === true;
  const firstName: string = info && info.rows[0] ? previewFileName(pattern.value, info.columns, info.rows[0]) : "";
  const canRun: boolean = templateDone && outDir.value !== null && !busy;

  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      {error.value && (
        <Notice tone="error" onClose={() => (error.value = null)}>
          {error.value}
        </Notice>
      )}
      <Panel>
        <div class="stepper">
          <Step
            n={1}
            title="Dữ liệu"
            state={dataDone ? "done" : "active"}
            summary={info ? `${baseName(data.value ?? "")} · ${info.total} dòng · ${info.columns.length} cột` : "Tệp Excel hoặc CSV, mỗi dòng là một bản ghi"}
          >
            <div class="stack">
              <SingleFile label="Tệp dữ liệu" value={data.value} extensions={DATA_EXTENSIONS} onChange={setData} />
              {data.value !== null && (
                <div class="form-grid" style={{ alignItems: "end" }}>
                  {info && info.sheets.length > 1 && (
                    <Select
                      label="Sheet"
                      value={sheet.value}
                      options={info.sheets.map((s) => [s, s] as const)}
                      onChange={(v) => {
                        sheet.value = v;
                        void loadData();
                      }}
                    />
                  )}
                  <NumberInput label="Dòng tiêu đề" value={headerRow.value} min={1} onInput={(v) => (headerRow.value = v)} />
                  <div class="row">
                    <Button variant="outlined" icon="refresh" small onClick={() => void loadData()}>
                      Đọc lại
                    </Button>
                  </div>
                </div>
              )}
              {inspecting.value && <Skeleton rows={4} />}
              {info && !inspecting.value && (
                <div class="stack stack--sm enter-fade">
                  <DataTable info={info} />
                  {info.total > info.rows.length && <p class="t-body-sm muted">Xem trước {info.rows.length} dòng đầu.</p>}
                </div>
              )}
            </div>
          </Step>
          <Step
            n={2}
            title="Mẫu Word"
            state={!dataDone ? "locked" : templateDone ? "done" : "active"}
            summary={template.value ? `${baseName(template.value)}${fields.value ? ` · ${fields.value.length} trường` : ""}` : "Văn bản có chỗ cần điền: «Tên cột», {{Tên cột}} hoặc trường trộn thư có sẵn trong Word"}
          >
            <div class="stack">
              <SingleFile label="Mẫu Word" value={template.value} extensions={WORD_EXTENSIONS} onChange={setTemplate} />
              {loadingFields.value && <Skeleton rows={1} kind="line" />}
              {fields.value && fields.value.length === 0 && (
                <Notice tone="warning">Mẫu chưa có trường nào. Gõ «Tên cột» hoặc {"{{Tên cột}}"} vào chỗ cần điền rồi chọn lại.</Notice>
              )}
              {fields.value && fields.value.length > 0 && <FieldChips list={fields.value} />}
              {missing.length > 0 && <Notice tone="warning">Trường không có cột tương ứng, sẽ để trống: {missing.join(", ")}.</Notice>}
              <p class="t-body-sm muted">
                Bộ lọc: <span class="syntax">{"{{Số tiền|chu}}"}</span> đọc số thành chữ · <span class="syntax">{"{{Ngày|ngay}}"}</span> “ngày 05 tháng 02 năm 2026” ·{" "}
                <span class="syntax">{"{{Số tiền|so}}"}</span> “1.500.000” · <span class="syntax">{"{{Tên|hoa}}"}</span> chữ hoa · <span class="syntax">{"{{Tên|thuong}}"}</span> chữ thường.
              </p>
            </div>
          </Step>
          <Step n={3} title="Xuất kết quả" state={!templateDone ? "locked" : "active"} summary="Chọn cách ghi và nơi lưu">
            <div class="stack stack--lg">
              <Segmented
                label="Cách xuất"
                value={mode.value}
                options={[
                  ["files", "Mỗi dòng một tệp"],
                  ["single", "Gộp thành một tệp"],
                ]}
                onChange={(v) => (mode.value = v)}
              />
              <div class="form-grid form-grid--wide">
                {mode.value === "files" && (
                  <TextInput
                    label="Tên tệp"
                    value={pattern.value}
                    placeholder="{{STT}} - {{Họ tên}}"
                    hint={firstName !== "" ? `Tệp đầu tiên: ${firstName}.docx` : undefined}
                    onInput={(v) => (pattern.value = v)}
                  />
                )}
                <TextInput label="Chỉ trộn các dòng" value={rows.value} placeholder="Trống = tất cả; ví dụ 2-15 hoặc 1,3,5" onInput={(v) => (rows.value = v)} />
              </div>
              <SingleFile label="Thư mục lưu" value={outDir.value} extensions={[]} folder onChange={(p) => (outDir.value = p)} />
            </div>
          </Step>
        </div>
      </Panel>
      {result.value && !busy && (
        <Panel
          title={mode.value === "single" ? `Đã gộp ${result.value.count} bản ghi` : `Đã tạo ${result.value.outputs.length} tệp`}
          actions={
            result.value.outputs[0] && (
              <Button variant="text" icon="folder_open" onClick={() => void reveal(result.value!.outputs[0]!)}>
                Mở thư mục
              </Button>
            )
          }
        >
          <div class="stack stack--sm">
            {result.value.warnings.map((w) => (
              <Notice key={w} tone="warning">
                {w}
              </Notice>
            ))}
            <ul class="file-list">
              {result.value.outputs.slice(0, 50).map((path, i) => (
                <li key={path} class="file-row" style={{ animationDelay: `${Math.min(i, 10) * 30}ms` }}>
                  <span class="result-row__status result-row__status--ok">
                    <Icon name="check" />
                  </span>
                  <div style={{ minWidth: 0 }}>
                    <div class="file-row__name">{baseName(path)}</div>
                  </div>
                  <IconButton icon="folder_open" label="Mở thư mục chứa tệp" small onClick={() => void reveal(path)} />
                </li>
              ))}
            </ul>
            {result.value.outputs.length > 50 && <p class="t-body-sm muted">và {result.value.outputs.length - 50} tệp khác.</p>}
          </div>
        </Panel>
      )}
      {job.value?.owner === OWNER && job.value.error && <Notice tone="error">{job.value.error}</Notice>}
      <ActionBar owner={OWNER} note={!dataDone ? "Chọn tệp dữ liệu để bắt đầu." : !templateDone ? "Chọn mẫu Word." : outDir.value === null ? "Chọn thư mục lưu." : null}>
        <Button variant="filled" icon="mail" disabled={!canRun} onClick={() => void runMerge()}>
          Trộn thư
        </Button>
      </ActionBar>
    </div>
  );
}
