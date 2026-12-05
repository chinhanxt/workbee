// Soát & đối chiếu Excel: soát lỗi dữ liệu một bảng, đối chiếu hai bảng theo mã, tổng hợp báo cáo từ nhiều tệp.
// Lõi: crates/workbee-office/src/excel_tools/{audit,reconcile,summary}.rs (xl_audit, xl_reconcile, xl_summary).
import "../design/pages-excel.css";
import "../design/pages-docs.css";
import "../design/pages-admin.css";
import type { JSX } from "preact";
import { signal } from "@preact/signals";
import { ActionBar } from "../components/feedback";
import { filesOf, FilePicker, SingleFile } from "../components/files";
import { Button, Icon, Notice, PageHead, Panel, Select, Tabs } from "../components/ui";
import { EXCEL_EXT, type SheetSummary } from "../lib/excel";
import { baseName, errorText, reveal, tool } from "../lib/ipc";
import { job, runTool } from "../lib/job";
import type { PageMeta } from "./registry";

type Tab = "audit" | "reconcile" | "summary";
const OWNER = "excel-check";
const tab = signal<Tab>("audit");

interface InspectReply {
  sheets: SheetSummary[];
}

/** Đọc danh sách sheet + cột của một tệp. */
async function inspect(path: string): Promise<SheetSummary[]> {
  const r = await tool<InspectReply>("xl_inspect", { path, headerRow: 1 });
  return r.sheets.filter((s) => !s.hidden);
}

const fmt = (n: number): string => n.toLocaleString("vi-VN", { maximumFractionDigits: 2 });
/** Giá trị ô: số thuần thì thêm dấu chấm hàng nghìn cho dễ đọc, còn lại giữ nguyên. */
const cellText = (v: string): string => (/^-?\d+(\.\d+)?$/.test(v) && Math.abs(Number(v)) >= 1000 ? fmt(Number(v)) : v);

function Stat({ value, label, tone }: { value: number | string; label: string; tone?: "error" | "warning" }): JSX.Element {
  return (
    <div class={`stat-tile ${tone ? `stat-tile--${tone}` : ""}`}>
      <span class="stat-tile__value">{typeof value === "number" ? fmt(value) : value}</span>
      <span class="t-body-sm muted">{label}</span>
    </div>
  );
}

function OpenButtons({ files }: { files: readonly (readonly [string | null, string])[] }): JSX.Element {
  return (
    <div class="row">
      {files
        .filter(([p]) => p !== null)
        .map(([p, label]) => (
          <Button key={p!} variant="tonal" small icon="folder_open" onClick={() => void reveal(p!)}>
            {label}
          </Button>
        ))}
    </div>
  );
}

// ------------------------------------------------------------------ Soát lỗi

interface Issue {
  cell: string;
  row: number;
  column: string;
  header: string;
  value: string;
  problem: string;
  hint: string;
}

interface AuditResult {
  marked: string | null;
  report: string | null;
  sheet: string;
  rows: number;
  columns: { letter: string; header: string; kindLabel: string; filled: number; issues: number }[];
  total: number;
  issues: Issue[];
  message: string;
}

const audit = {
  file: signal<string | null>(null),
  sheets: signal<SheetSummary[]>([]),
  sheet: signal<string>(""),
  result: signal<AuditResult | null>(null),
  error: signal<string | null>(null),
};

async function pickAudit(path: string | null): Promise<void> {
  audit.file.value = path;
  audit.result.value = null;
  audit.error.value = null;
  audit.sheets.value = [];
  if (path === null) return;
  try {
    audit.sheets.value = await inspect(path);
    audit.sheet.value = audit.sheets.value[0]?.name ?? "";
  } catch (e: unknown) {
    audit.error.value = errorText(e);
  }
}

function AuditTab(): JSX.Element {
  const busy: boolean = job.value?.running === true;
  const r: AuditResult | null = audit.result.value;
  const run = async (): Promise<void> => {
    audit.result.value = null;
    const out = await runTool<AuditResult>(OWNER, "Soát lỗi dữ liệu", "xl_audit", { path: audit.file.value, sheet: audit.sheet.value, headerRow: 1 });
    if (out) audit.result.value = out;
  };
  return (
    <>
      <Panel title="Bảng cần soát" description="Danh sách nhân sự, khách hàng, học sinh, bảng lương… Dòng 1 là tiêu đề. Tệp gốc giữ nguyên.">
        <div class="stack">
          <SingleFile label="Tệp Excel" value={audit.file.value} extensions={EXCEL_EXT} onChange={(p) => void pickAudit(p)} />
          {audit.sheets.value.length > 1 && (
            <Select label="Sheet" value={audit.sheet.value} options={audit.sheets.value.map((s) => [s.name, `${s.name} · ${s.rows} dòng`] as const)} onChange={(v) => (audit.sheet.value = v)} />
          )}
          <p class="t-body-sm muted">
            Tự nhận kiểu từng cột (SĐT, email, CCCD, mã số thuế, ngày, số) rồi bắt: sai định dạng, mất số 0 đầu, số hoặc ngày lưu dạng chữ, thừa khoảng trắng, ô trống, mã trùng, dòng trùng.
          </p>
        </div>
      </Panel>
      {audit.error.value && <Notice tone="error">{audit.error.value}</Notice>}
      {r && (
        <div class="stack enter-fade">
          <div class="stat-tiles">
            <Stat value={r.rows} label={`dòng dữ liệu · sheet ${r.sheet}`} />
            <Stat value={r.total} label="lỗi tìm thấy" tone={r.total > 0 ? "error" : undefined} />
            <Stat value={`${r.columns.filter((c) => c.issues > 0).length}/${r.columns.length}`} label="cột có lỗi" tone={r.total > 0 ? "warning" : undefined} />
          </div>
          <Notice tone={r.total > 0 ? "warning" : "success"} action={<OpenButtons files={[[r.marked, "Bản tô vàng"], [r.report, "Danh sách lỗi"]]} />}>
            {r.message}
          </Notice>
          <Panel title="Các cột" description="Kiểu Workbee nhận ra cho từng cột.">
            <div class="xc-chips">
              {r.columns.map((c) => (
                <span key={c.letter} class={`chip ${c.issues > 0 ? "chip--warn" : ""}`} title={`${c.filled} ô có dữ liệu`}>
                  <b>{c.letter}</b> {c.header}
                  {c.header.toLowerCase() !== c.kindLabel.toLowerCase() && <span class="subtle"> · {c.kindLabel}</span>}
                  {c.issues > 0 && <span class="xc-badge">{c.issues}</span>}
                </span>
              ))}
            </div>
          </Panel>
          {r.issues.length > 0 && (
            <Panel title="Lỗi từng ô" description={r.total > r.issues.length ? `Hiện ${r.issues.length}/${r.total} lỗi đầu; đủ cả trong tệp Danh sách lỗi.` : "Các ô này đã được tô vàng trong bản sao."}>
              <div class="table-scroll xc-scroll">
                <table class="data-table">
                  <thead>
                    <tr>
                      <th>Ô</th>
                      <th>Cột</th>
                      <th>Giá trị</th>
                      <th>Lỗi</th>
                      <th>Gợi ý sửa</th>
                    </tr>
                  </thead>
                  <tbody>
                    {r.issues.map((i) => (
                      <tr key={`${i.cell}-${i.problem}`}>
                        <td class="xc-mono">{i.cell}</td>
                        <td>{i.header}</td>
                        <td class="xc-mono">{i.value || <span class="subtle">(trống)</span>}</td>
                        <td>{i.problem}</td>
                        <td class="xc-mono xc-hint">{i.hint}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </Panel>
          )}
        </div>
      )}
      <ActionBar owner={OWNER} note={audit.file.value === null ? "Chọn tệp Excel." : null}>
        <Button variant="filled" icon="fact_check" disabled={busy || audit.file.value === null || audit.sheet.value === ""} onClick={() => void run()}>
          Soát lỗi
        </Button>
      </ActionBar>
    </>
  );
}

// ------------------------------------------------------------------ Đối chiếu

interface Change {
  key: string;
  column: string;
  a: string;
  b: string;
  delta: number | null;
}

interface ReconcileResult {
  output: string;
  key: string;
  compared: string[];
  matched: number;
  changedRows: number;
  onlyA: number;
  onlyB: number;
  duplicateKeys: number;
  changes: Change[];
  message: string;
}

const rec = {
  a: signal<string | null>(null),
  b: signal<string | null>(null),
  aCols: signal<string[]>([]),
  bCols: signal<string[]>([]),
  key: signal<string>(""),
  result: signal<ReconcileResult | null>(null),
  error: signal<string | null>(null),
};

async function pickSide(side: "a" | "b", path: string | null): Promise<void> {
  rec[side].value = path;
  rec.result.value = null;
  rec.error.value = null;
  rec.key.value = "";
  const cols = side === "a" ? rec.aCols : rec.bCols;
  cols.value = [];
  if (path === null) return;
  try {
    const sheets = await inspect(path);
    cols.value = (sheets[0]?.columns ?? []).map((c) => c.header).filter((h) => h !== "");
  } catch (e: unknown) {
    rec.error.value = errorText(e);
  }
}

const norm = (s: string): string => s.normalize("NFC").trim().toLowerCase();

function ReconcileTab(): JSX.Element {
  const busy: boolean = job.value?.running === true;
  const r: ReconcileResult | null = rec.result.value;
  const common: string[] = rec.aCols.value.filter((h) => rec.bCols.value.some((x) => norm(x) === norm(h)));
  const run = async (): Promise<void> => {
    rec.result.value = null;
    const out = await runTool<ReconcileResult>(OWNER, "Đối chiếu hai bảng", "xl_reconcile", { a: { path: rec.a.value }, b: { path: rec.b.value }, key: rec.key.value });
    if (out) rec.result.value = out;
  };
  return (
    <>
      <Panel title="Hai bảng cần đối chiếu" description="Bảng giá cũ ↔ mới, sổ kho ↔ kiểm kê, danh sách tháng trước ↔ tháng này. Sheet đầu, dòng 1 là tiêu đề; cột cùng tên được so với nhau.">
        <div class="xc-two">
          <SingleFile label="Bảng A (cũ / gốc)" value={rec.a.value} extensions={EXCEL_EXT} onChange={(p) => void pickSide("a", p)} />
          <SingleFile label="Bảng B (mới / cần so)" value={rec.b.value} extensions={EXCEL_EXT} onChange={(p) => void pickSide("b", p)} />
        </div>
        {common.length > 0 && (
          <div style={{ marginTop: "12px" }}>
            <Select
              label="Cột mã để ghép dòng"
              value={rec.key.value}
              options={[["", "Tự chọn (cột mã không trùng)"] as const, ...common.map((h) => [h, h] as const)]}
              hint={`${common.length} cột trùng tên ở cả hai bảng.`}
              onChange={(v) => (rec.key.value = v)}
            />
          </div>
        )}
      </Panel>
      {rec.error.value && <Notice tone="error">{rec.error.value}</Notice>}
      {r && (
        <div class="stack enter-fade">
          <div class="stat-tiles xc-tiles-5">
            <Stat value={r.matched} label="mã có ở cả hai" />
            <Stat value={r.changedRows} label="mã có thay đổi" tone={r.changedRows > 0 ? "warning" : undefined} />
            <Stat value={r.onlyA} label="chỉ có ở A (mất đi)" tone={r.onlyA > 0 ? "error" : undefined} />
            <Stat value={r.onlyB} label="chỉ có ở B (mới thêm)" />
            <Stat value={r.duplicateKeys} label="mã bị trùng" tone={r.duplicateKeys > 0 ? "error" : undefined} />
          </div>
          <Notice tone="info" action={<OpenButtons files={[[r.output, "Mở tệp đối chiếu"]]} />}>
            Ghép theo cột <b>{r.key}</b>; so {r.compared.join(", ")}. {r.message}
          </Notice>
          {r.changes.length > 0 && (
            <Panel title="Khác nhau" description="Chênh lệch = B − A. Danh sách Chỉ có ở A/B nằm trong tệp đối chiếu.">
              <div class="table-scroll xc-scroll">
                <table class="data-table">
                  <thead>
                    <tr>
                      <th>{r.key}</th>
                      <th>Cột</th>
                      <th>Bảng A</th>
                      <th>Bảng B</th>
                      <th class="xc-num">Chênh lệch</th>
                    </tr>
                  </thead>
                  <tbody>
                    {r.changes.map((c) => (
                      <tr key={`${c.key}-${c.column}`}>
                        <td class="xc-mono">{c.key}</td>
                        <td>{c.column}</td>
                        <td class={c.delta === null ? "" : "xc-num"}>{c.a ? cellText(c.a) : <span class="subtle">(trống)</span>}</td>
                        <td class={c.delta === null ? "" : "xc-num"}>{c.b ? cellText(c.b) : <span class="subtle">(trống)</span>}</td>
                        <td class={`xc-num ${c.delta === null ? "" : c.delta > 0 ? "xc-up" : "xc-down"}`}>{c.delta === null ? "—" : `${c.delta > 0 ? "+" : ""}${fmt(c.delta)}`}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </Panel>
          )}
        </div>
      )}
      <ActionBar owner={OWNER} note={rec.a.value === null || rec.b.value === null ? "Chọn đủ hai tệp." : common.length === 0 && rec.aCols.value.length > 0 && rec.bCols.value.length > 0 ? "Hai bảng không có cột nào trùng tên." : null}>
        <Button variant="filled" icon="compare_arrows" disabled={busy || rec.a.value === null || rec.b.value === null} onClick={() => void run()}>
          Đối chiếu
        </Button>
      </ActionBar>
    </>
  );
}

// ------------------------------------------------------------------ Tổng hợp

interface SummaryResult {
  output: string;
  files: number;
  rows: number;
  sumColumns: string[];
  table: { group: string[]; count: number; sums: number[] }[];
  totals: number[];
  shareIndex: number | null;
  warnings: string[];
  message: string;
}

const sum = {
  headers: signal<string[]>([]),
  groupBy: signal<string>(""),
  thenBy: signal<string>(""),
  picked: signal<string[]>([]),
  result: signal<SummaryResult | null>(null),
  loadedFor: signal<string>(""),
  error: signal<string | null>(null),
};

async function loadHeaders(path: string): Promise<void> {
  if (sum.loadedFor.value === path) return;
  sum.loadedFor.value = path;
  sum.error.value = null;
  try {
    const sheets = await inspect(path);
    sum.headers.value = (sheets[0]?.columns ?? []).map((c) => c.header).filter((h) => h !== "");
    sum.groupBy.value = "";
    sum.thenBy.value = "";
    sum.picked.value = [];
  } catch (e: unknown) {
    sum.error.value = errorText(e);
  }
}

function SummaryTab(): JSX.Element {
  const files = filesOf(`${OWNER}-sum`);
  const paths: string[] = files.value.filter((f) => EXCEL_EXT.some((e) => f.path.toLowerCase().endsWith(`.${e}`))).map((f) => f.path);
  if (paths[0]) void loadHeaders(paths[0]);
  const busy: boolean = job.value?.running === true;
  const r: SummaryResult | null = sum.result.value;
  const headerOptions = sum.headers.value.map((h) => [h, h] as const);
  const toggle = (h: string): void => {
    sum.picked.value = sum.picked.value.includes(h) ? sum.picked.value.filter((x) => x !== h) : [...sum.picked.value, h];
  };
  const run = async (): Promise<void> => {
    sum.result.value = null;
    const out = await runTool<SummaryResult>(OWNER, "Tổng hợp báo cáo", "xl_summary", { paths, groupBy: sum.groupBy.value, thenBy: sum.thenBy.value, sum: sum.picked.value });
    if (out) sum.result.value = out;
  };
  const si: number | null = r?.shareIndex ?? null;
  const first: number = si === null ? 0 : (r?.totals[si] ?? 0);
  const shareName: string | null = si === null ? null : (r?.sumColumns[si] ?? null);
  return (
    <>
      <Panel title="Tệp dữ liệu" description="Một hoặc nhiều tệp cùng mẫu (đơn hàng từng tháng, báo cáo từng chi nhánh…). Sheet đầu, dòng 1 là tiêu đề.">
        <FilePicker list={files} extensions={EXCEL_EXT} folders={false} title="Kéo thả các tệp Excel vào đây" />
      </Panel>
      {sum.error.value && <Notice tone="error">{sum.error.value}</Notice>}
      {sum.headers.value.length > 0 && (
        <Panel title="Cách tổng hợp" description="Cột ngày tự gom theo tháng.">
          <div class="stack">
            <div class="form-grid">
              <Select label="Gom theo" value={sum.groupBy.value} options={[["", "Chọn cột…"] as const, ...headerOptions]} onChange={(v) => (sum.groupBy.value = v)} />
              <Select label="Rồi theo (không bắt buộc)" value={sum.thenBy.value} options={[["", "Không"] as const, ...headerOptions.filter(([h]) => h !== sum.groupBy.value)]} onChange={(v) => (sum.thenBy.value = v)} />
            </div>
            <div class="field">
              <span class="field__label">Cột cần cộng {sum.picked.value.length === 0 && <span class="subtle">— để trống: tự lấy mọi cột số</span>}</span>
              <div class="xc-chips">
                {sum.headers.value
                  .filter((h) => h !== sum.groupBy.value && h !== sum.thenBy.value)
                  .map((h) => (
                    <button key={h} type="button" class={`chip interactive ${sum.picked.value.includes(h) ? "chip--selected" : ""}`} onClick={() => toggle(h)}>
                      {sum.picked.value.includes(h) && <Icon name="check" />}
                      {h}
                    </button>
                  ))}
              </div>
            </div>
          </div>
        </Panel>
      )}
      {r && (
        <div class="stack enter-fade">
          <Notice tone="success" action={<OpenButtons files={[[r.output, "Mở báo cáo"]]} />}>
            {r.message}
          </Notice>
          {r.warnings.map((w) => (
            <Notice key={w} tone="warning">
              {w}
            </Notice>
          ))}
          <div class="table-scroll xc-scroll">
            <table class="data-table">
              <thead>
                <tr>
                  <th>{sum.groupBy.value}</th>
                  {sum.thenBy.value && <th>{sum.thenBy.value}</th>}
                  <th class="xc-num">Số dòng</th>
                  {r.sumColumns.map((c) => (
                    <th key={c} class="xc-num">
                      Tổng {c}
                    </th>
                  ))}
                  {shareName && <th>Tỉ trọng {shareName}</th>}
                </tr>
              </thead>
              <tbody>
                {r.table.map((row) => (
                  <tr key={row.group.join("|")}>
                    {row.group.map((g, i) => (
                      <td key={i}>{g}</td>
                    ))}
                    <td class="xc-num">{fmt(row.count)}</td>
                    {row.sums.map((s, i) => (
                      <td key={i} class="xc-num">
                        {fmt(s)}
                      </td>
                    ))}
                    {r.sumColumns[0] && (
                      <td>
                        <div class="xc-share">
                          <span style={{ width: `${first ? Math.max(1, (row.sums[si ?? 0]! / first) * 100) : 0}%` }} />
                          <em>{first ? fmt(Math.round((row.sums[si ?? 0]! / first) * 1000) / 10) : 0}%</em>
                        </div>
                      </td>
                    )}
                  </tr>
                ))}
                <tr class="xc-total">
                  <td>Tổng cộng</td>
                  {sum.thenBy.value && <td />}
                  <td class="xc-num">{fmt(r.rows)}</td>
                  {r.totals.map((t, i) => (
                    <td key={i} class="xc-num">
                      {fmt(t)}
                    </td>
                  ))}
                  {shareName && <td>100%</td>}
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      )}
      <ActionBar owner={OWNER} note={paths.length === 0 ? "Chọn tệp Excel." : sum.groupBy.value === "" ? "Chọn cột để gom." : `${paths.length} tệp: ${paths.map(baseName).slice(0, 3).join(", ")}${paths.length > 3 ? "…" : ""}`}>
        <Button variant="filled" icon="summarize" disabled={busy || paths.length === 0 || sum.groupBy.value === ""} onClick={() => void run()}>
          Tổng hợp
        </Button>
      </ActionBar>
    </>
  );
}

// ------------------------------------------------------------------ Trang

export function ExcelCheckPage({ meta }: { meta: PageMeta }): JSX.Element {
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <Tabs
        value={tab.value}
        tabs={[
          ["audit", "Soát lỗi dữ liệu", "fact_check"],
          ["reconcile", "Đối chiếu hai bảng", "compare_arrows"],
          ["summary", "Tổng hợp báo cáo", "summarize"],
        ]}
        onChange={(t) => {
          tab.value = t;
          if (job.value?.owner === OWNER && !job.value.running) job.value = null;
        }}
      />
      <div class="stack stack--lg enter-fade" key={tab.value}>
        {tab.value === "audit" ? <AuditTab /> : tab.value === "reconcile" ? <ReconcileTab /> : <SummaryTab />}
      </div>
    </div>
  );
}
