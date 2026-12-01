// Thể thức NĐ30: soát văn bản Word theo Nghị định 30/2020/NĐ-CP, nhóm lỗi theo mức, sửa tự động.
import "../design/pages-admin.css";
import type { JSX } from "preact";
import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { extensionOf, groupIssues, WORD_EXTENSIONS, type Issue, type Level } from "../../views/admin-logic";
import { ActionBar, JobResults } from "../components/feedback";
import { FileIcon, filesOf, FilePicker, type PickedFile } from "../components/files";
import { Button, Checkbox, Dialog, EmptyState, Icon, IconButton, Notice, PageHead, Panel, Segmented, Skeleton } from "../components/ui";
import type { IconName } from "../icons";
import { baseName, dirName, errorText, reveal, tool, type FileReport } from "../lib/ipc";
import { job, runTool } from "../lib/job";
import type { PageMeta } from "./registry";

interface CheckResult {
  path: string;
  issues: Issue[];
  summary: { errors: number; warnings: number; hints: number; fixable: number; text: string };
}

type Entry = { kind: "loading" } | { kind: "done"; result: CheckResult } | { kind: "error"; message: string };

const OWNER = "nd30";
const files = filesOf(OWNER);
const checks = signal<Map<string, Entry>>(new Map());
const output = signal<"new_file" | "overwrite">("new_file");
/** Mã lỗi được chọn để sửa; `null` = sửa mọi lỗi sửa được. */
const pickedCodes = signal<Set<string> | null>(null);

const LEVEL: Record<Level, { label: string; icon: IconName; cls: string }> = {
  lỗi: { label: "Lỗi", icon: "error", cls: "error" },
  "cảnh báo": { label: "Cảnh báo", icon: "warning", cls: "warning" },
  "gợi ý": { label: "Gợi ý", icon: "info", cls: "hint" },
};

function setEntry(path: string, entry: Entry): void {
  const next: Map<string, Entry> = new Map(checks.value);
  next.set(path, entry);
  checks.value = next;
}

async function check(path: string): Promise<void> {
  setEntry(path, { kind: "loading" });
  try {
    setEntry(path, { kind: "done", result: await tool<CheckResult>("nd30_check", { path }) });
  } catch (e: unknown) {
    setEntry(path, { kind: "error", message: errorText(e) });
  }
}

function checkAll(force: boolean): void {
  for (const f of files.value) {
    if (force || !checks.value.has(f.path)) void check(f.path);
  }
}

function results(): CheckResult[] {
  return files.value
    .map((f) => checks.value.get(f.path))
    .filter((e): e is { kind: "done"; result: CheckResult } => e?.kind === "done")
    .map((e) => e.result);
}

async function fix(paths: string[], codes: string[] | null): Promise<void> {
  const reports: FileReport[] | null = await runTool<FileReport[]>(OWNER, "Sửa thể thức", "nd30_fix", { paths, codes, output: output.value });
  if (reports === null) return;
  // Thay tệp gốc bằng bản đã sửa trong danh sách rồi kiểm lại để thấy còn gì.
  const replaced: Map<string, string> = new Map(reports.filter((r) => r.ok && r.output !== null).map((r) => [r.input, r.output!]));
  files.value = files.value.map((f) => ({ ...f, path: replaced.get(f.path) ?? f.path }));
  for (const path of new Set(replaced.values())) void check(path);
}

function IssueRow({ issue, index }: { issue: Issue; index: number }): JSX.Element {
  const level = LEVEL[issue.level];
  return (
    <div class={`issue-row issue-row--${level.cls}`} style={{ animationDelay: `${Math.min(index, 10) * 25}ms` }}>
      <Icon name={level.icon} label={level.label} />
      <div style={{ minWidth: 0 }}>
        <div class="t-body">{issue.message}</div>
        <div class="issue-row__where">{issue.location}</div>
      </div>
      {issue.fixable && <span class="tag">Tự sửa được</span>}
    </div>
  );
}

function DocumentCard({ file }: { file: PickedFile }): JSX.Element {
  const entry: Entry | undefined = checks.value.get(file.path);
  const remove = (): void => {
    files.value = files.value.filter((f) => f.path !== file.path);
  };
  return (
    <Panel>
      <div class="stack">
        <div class="doc-head">
          <FileIcon path={file.path} />
          <div style={{ minWidth: 0 }}>
            <div class="file-row__name">{baseName(file.path)}</div>
            <div class="file-row__meta">
              {entry?.kind === "done" ? entry.result.summary.text : entry?.kind === "loading" ? "Đang kiểm tra…" : dirName(file.path)}
            </div>
          </div>
          <div class="row" style={{ gap: 0 }}>
            <IconButton icon="refresh" label="Kiểm lại" small onClick={() => void check(file.path)} />
            <IconButton icon="folder_open" label="Mở thư mục" small onClick={() => void reveal(file.path)} />
            <IconButton icon="close" label="Bỏ khỏi danh sách" small onClick={remove} />
          </div>
        </div>
        {(entry === undefined || entry.kind === "loading") && <Skeleton rows={3} />}
        {entry?.kind === "error" && <Notice tone="error">{entry.message}</Notice>}
        {entry?.kind === "done" && entry.result.issues.length === 0 && (
          <EmptyState icon="task_alt" title="Đúng thể thức">
            Không còn lỗi nào theo Nghị định 30.
          </EmptyState>
        )}
        {entry?.kind === "done" &&
          groupIssues(entry.result.issues).map(([level, list]) => (
            <div key={level} class="issue-group">
              <h3 class="t-label-sm muted">
                {LEVEL[level].label} · {list.length}
              </h3>
              {list.map((issue, i) => (
                <IssueRow key={`${issue.code}-${i}`} issue={issue} index={i} />
              ))}
            </div>
          ))}
      </div>
    </Panel>
  );
}

export function Nd30Page({ meta }: { meta: PageMeta }): JSX.Element {
  const [confirm, setConfirm] = useState<boolean>(false);
  useEffect(() => checkAll(false), [files.value]);

  const all: CheckResult[] = results();
  const totals = all.reduce((t, r) => ({ errors: t.errors + r.summary.errors, warnings: t.warnings + r.summary.warnings, hints: t.hints + r.summary.hints }), {
    errors: 0,
    warnings: 0,
    hints: 0,
  });
  // Mã sửa được (kèm mô tả đầu tiên gặp) trên mọi tệp.
  const fixable: Map<string, string> = new Map();
  for (const r of all) for (const i of r.issues) if (i.fixable && !fixable.has(i.code)) fixable.set(i.code, i.message);
  const codes: Set<string> | null = pickedCodes.value;
  const chosen: string[] | null = codes === null ? null : [...codes].filter((c) => fixable.has(c));
  const paths: string[] = all.filter((r) => r.issues.some((i) => i.fixable && (chosen === null || chosen.includes(i.code)))).map((r) => r.path);
  const busy: boolean = job.value?.running === true;
  const checking: boolean = files.value.some((f) => checks.value.get(f.path)?.kind === "loading");

  const run = (): void => {
    if (output.value === "overwrite") setConfirm(true);
    else void fix(paths, chosen);
  };

  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <Panel title="Văn bản cần soát" description="Khổ giấy, lề, phông, cỡ chữ, giãn dòng, Quốc hiệu, Tiêu ngữ, số ký hiệu, địa danh ngày tháng, số trang, Nơi nhận.">
        <FilePicker
          list={files}
          extensions={WORD_EXTENSIONS}
          folders={false}
          accepts={(f) => WORD_EXTENSIONS.includes(extensionOf(f.path))}
          title="Kéo thả văn bản Word vào đây"
        />
      </Panel>
      {files.value.length > 0 && (
        <div class="stat-tiles">
          {(
            [
              ["error", "Lỗi", totals.errors],
              ["warning", "Cảnh báo", totals.warnings],
              ["hint", "Gợi ý", totals.hints],
            ] as const
          ).map(([cls, label, value], i) => (
            <div key={cls} class={`stat-tile stat-tile--${cls}`} style={{ animationDelay: `${i * 40}ms` }}>
              <span class="stat-tile__value">{checking && all.length === 0 ? "–" : value}</span>
              <span class="t-body-sm muted">{label}</span>
            </div>
          ))}
        </div>
      )}
      {fixable.size > 0 && (
        <Panel title="Sửa tự động" description="Chọn lỗi cần sửa; bỏ chọn để giữ nguyên chỗ đó.">
          <div class="stack">
            <Checkbox label="Sửa mọi lỗi sửa được" checked={codes === null} onChange={(v) => (pickedCodes.value = v ? null : new Set(fixable.keys()))} />
            {codes !== null && (
              <div class="stack stack--sm enter-fade" style={{ paddingLeft: "28px" }}>
                {[...fixable.entries()].map(([code, message]) => (
                  <Checkbox
                    key={code}
                    label={message}
                    checked={codes.has(code)}
                    onChange={(v) => {
                      const next: Set<string> = new Set(codes);
                      if (v) next.add(code);
                      else next.delete(code);
                      pickedCodes.value = next;
                    }}
                  />
                ))}
              </div>
            )}
            <div class="row">
              <span class="field__label" style={{ marginRight: "8px" }}>
                Ghi bản đã sửa
              </span>
              <Segmented
                label="Ghi bản đã sửa"
                value={output.value}
                options={[
                  ["new_file", "Tạo tệp mới (-vp)"],
                  ["overwrite", "Ghi đè tệp gốc"],
                ]}
                onChange={(v) => (output.value = v)}
              />
            </div>
          </div>
        </Panel>
      )}
      <JobResults owner={OWNER} />
      {files.value.map((f) => (
        <DocumentCard key={f.path} file={f} />
      ))}
      <ActionBar owner={OWNER} note={files.value.length === 0 ? "Chọn văn bản Word để kiểm tra." : fixable.size === 0 && !checking ? "Không có lỗi nào sửa tự động được." : null}>
        <Button variant="outlined" icon="refresh" disabled={files.value.length === 0 || checking || busy} onClick={() => checkAll(true)}>
          Kiểm tra lại
        </Button>
        <Button variant="filled" icon="healing" disabled={paths.length === 0 || busy} onClick={run}>
          Sửa tự động
        </Button>
      </ActionBar>
      <Dialog
        open={confirm}
        title="Ghi đè tệp gốc?"
        onClose={() => setConfirm(false)}
        actions={
          <>
            <Button onClick={() => setConfirm(false)}>Huỷ</Button>
            <Button
              variant="filled"
              onClick={() => {
                setConfirm(false);
                void fix(paths, chosen);
              }}
            >
              Ghi đè
            </Button>
          </>
        }
      >
        {paths.length} văn bản gốc sẽ được thay bằng bản đã sửa. Không hoàn tác được.
      </Dialog>
    </div>
  );
}
