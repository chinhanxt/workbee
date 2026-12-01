// Đổi tên hàng loạt: mẫu tên có biến, số thứ tự, tìm/thay, bỏ dấu, hoa/thường; xem trước từng tên, hoàn tác.
import "../design/pages-docs.css";
import type { JSX } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { filesOf, FilePicker, type PickedFile } from "../components/files";
import { Button, Icon, Notice, NumberInput, PageHead, Panel, Segmented, Select, Skeleton, Switch, useId } from "../components/ui";
import { errorText, tool } from "../lib/ipc";
import { toast } from "../lib/store";
import { DEFAULT_RULES, insertToken, toCount, type RenameRules } from "./docs-logic";
import type { PageMeta } from "./registry";

interface RenameItem {
  from: string;
  to: string;
  oldName: string;
  newName: string;
  status: "ok" | "unchanged" | "duplicate" | "empty" | "invalid" | "exists" | "missing";
  message: string;
}

interface PreviewReply {
  items: RenameItem[];
  problems: number;
  changes: number;
}

const VARIABLES: readonly (readonly [string, string])[] = [
  ["{ten}", "Tên cũ"],
  ["{stt}", "Số thứ tự"],
  ["{ngay}", "Ngày sửa"],
  ["{thumuc}", "Thư mục"],
  ["{ext}", "Đuôi cũ"],
];

const STATUS_LABEL: Record<RenameItem["status"], string> = {
  ok: "",
  unchanged: "Giữ nguyên",
  duplicate: "Trùng tên",
  empty: "Tên rỗng",
  invalid: "Tên không hợp lệ",
  exists: "Đã có tệp này",
  missing: "Không thấy tệp",
};

const rules = signal<RenameRules>({ ...DEFAULT_RULES });
const preview = signal<PreviewReply | null>(null);
const previewError = signal<string | null>(null);
const loading = signal<boolean>(false);
/** Lần đổi gần nhất trong phiên: tên mới → tên cũ, để Hoàn tác trả danh sách về đúng tệp. */
let lastMoves: Map<string, string> = new Map();
let requestSeq: number = 0;

function setRule<K extends keyof RenameRules>(key: K, value: RenameRules[K]): void {
  rules.value = { ...rules.value, [key]: value };
}

async function refresh(paths: readonly string[]): Promise<void> {
  const id: number = ++requestSeq;
  if (paths.length === 0) {
    preview.value = null;
    previewError.value = null;
    loading.value = false;
    return;
  }
  loading.value = true;
  try {
    const reply: PreviewReply = await tool<PreviewReply>("rename_preview", { paths, rules: rules.value });
    if (id !== requestSeq) return;
    preview.value = reply;
    previewError.value = null;
  } catch (error: unknown) {
    if (id !== requestSeq) return;
    previewError.value = errorText(error);
  } finally {
    if (id === requestSeq) loading.value = false;
  }
}

/** Ô mẫu tên: chip chèn biến tại vị trí con trỏ, không mất tiêu điểm. */
function TemplateField(): JSX.Element {
  const id: string = useId("tpl");
  const input = useRef<HTMLInputElement>(null);
  const insert = (token: string): void => {
    const el: HTMLInputElement | null = input.current;
    const text: string = rules.value.template;
    const at: number = el?.selectionStart ?? text.length;
    const next = insertToken(text, token, at, el?.selectionEnd ?? at);
    setRule("template", next.text);
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(next.caret, next.caret);
    });
  };
  return (
    <div class="field span-all">
      <label class="field__label" for={id}>
        Mẫu tên mới
      </label>
      <input
        id={id}
        ref={input}
        class="input rn-template"
        value={rules.value.template}
        placeholder="{ten}"
        spellcheck={false}
        onInput={(e) => setRule("template", e.currentTarget.value)}
      />
      <div class="row">
        {VARIABLES.map(([token, label]) => (
          <button key={token} type="button" class="chip interactive" title={`Chèn ${token}`} onMouseDown={(e) => e.preventDefault()} onClick={() => insert(token)}>
            <Icon name="add" />
            <code class="rn-token">{token}</code>
            {label}
          </button>
        ))}
      </div>
    </div>
  );
}

function RulesPanel(): JSX.Element {
  const r: RenameRules = rules.value;
  return (
    <div class="rn-rules">
      <Panel title="Tên mới" description="Biến được thay theo từng tệp; đuôi tệp luôn giữ nguyên.">
        <div class="form-grid">
          <TemplateField />
          <NumberInput label="Số bắt đầu" value={r.start} min={0} onInput={(v) => setRule("start", toCount(v, 1))} />
          <NumberInput label="Bước" value={r.step} min={0} onInput={(v) => setRule("step", toCount(v, 1))} />
          <NumberInput label="Độ dài số (đệm 0)" value={r.pad} min={0} max={8} hint="2 → 01, 02…" onInput={(v) => setRule("pad", toCount(v, 0))} />
          <div class="field">
            <span class="field__label">Kiểu ngày</span>
            <Segmented
              label="Kiểu ngày"
              value={r.dateFormat}
              options={[
                ["ymd", "2026-12-01"],
                ["dmy", "01-12-2026"],
              ]}
              onChange={(v) => setRule("dateFormat", v)}
            />
          </div>
        </div>
      </Panel>
      <Panel title="Tìm và thay">
        <div class="stack">
          <div class="form-grid">
            <div class="field">
              <label class="field__label" for="rn-find">
                Tìm
              </label>
              <input id="rn-find" class="input" value={r.find} spellcheck={false} onInput={(e) => setRule("find", e.currentTarget.value)} />
            </div>
            <div class="field">
              <label class="field__label" for="rn-replace">
                Thay bằng
              </label>
              <input id="rn-replace" class="input" value={r.replace} spellcheck={false} onInput={(e) => setRule("replace", e.currentTarget.value)} />
            </div>
          </div>
          <div class="switch-list">
            <Switch label="Biểu thức chính quy (regex)" checked={r.regex} onChange={(v) => setRule("regex", v)} />
            <Switch label="Không phân biệt hoa, thường khi tìm" checked={r.ignoreCase} onChange={(v) => setRule("ignoreCase", v)} />
          </div>
        </div>
      </Panel>
      <Panel title="Chữ và thứ tự">
        <div class="stack">
          <div class="form-grid">
            <Select
              label="Khoảng trắng"
              value={r.spaces}
              options={[
                ["keep", "Giữ nguyên"],
                ["dash", "Thành dấu -"],
                ["underscore", "Thành dấu _"],
                ["remove", "Bỏ hẳn"],
              ]}
              onChange={(v) => setRule("spaces", v as RenameRules["spaces"])}
            />
            <Select
              label="Chữ hoa, thường"
              value={r.case}
              options={[
                ["keep", "Giữ nguyên"],
                ["lower", "chữ thường"],
                ["upper", "CHỮ HOA"],
                ["title", "Hoa Đầu Từ"],
                ["sentence", "Hoa đầu câu"],
              ]}
              onChange={(v) => setRule("case", v as RenameRules["case"])}
            />
            <Select
              label="Thứ tự đánh số"
              value={r.sort}
              options={[
                ["name", "Theo tên (2 trước 10)"],
                ["date", "Theo ngày sửa, cũ trước"],
                ["none", "Theo thứ tự đã thêm"],
              ]}
              onChange={(v) => setRule("sort", v as RenameRules["sort"])}
            />
          </div>
          <div class="switch-list">
            <Switch label="Bỏ dấu tiếng Việt" description="Nguyễn Văn Đức → Nguyen Van Duc" checked={r.removeDiacritics} onChange={(v) => setRule("removeDiacritics", v)} />
          </div>
        </div>
      </Panel>
    </div>
  );
}

function PreviewTable(): JSX.Element {
  const p: PreviewReply | null = preview.value;
  if (previewError.value !== null) return <Notice tone="error">{previewError.value}</Notice>;
  if (p === null) return loading.value ? <Skeleton rows={4} /> : <p class="t-body muted">Thêm tệp hoặc thư mục để xem tên mới.</p>;
  return (
    <div class="stack stack--sm">
      <div class="row t-body">
        {p.problems > 0 ? (
          <span class="rn-summary rn-summary--bad">
            <Icon name="warning" /> {p.problems} tên cần sửa trước khi đổi
          </span>
        ) : (
          <span class="rn-summary">
            {p.changes} tệp sẽ đổi tên, {p.items.length - p.changes} giữ nguyên
          </span>
        )}
        {loading.value && <span class="spinner spinner--sm" aria-label="Đang cập nhật" />}
      </div>
      <div class="table-scroll">
        <table class="data-table rn-table">
          <thead>
            <tr>
              <th class="num">#</th>
              <th>Tên cũ</th>
              <th aria-label="thành" />
              <th>Tên mới</th>
            </tr>
          </thead>
          <tbody>
            {p.items.map((item, index) => {
              const bad: boolean = item.status !== "ok" && item.status !== "unchanged";
              return (
                <tr key={item.from} class={bad ? "is-failed" : item.status === "unchanged" ? "is-muted" : ""}>
                  <td class="num">{index + 1}</td>
                  <td title={item.from}>{item.oldName}</td>
                  <td class="rn-arrow">
                    <Icon name="arrow_forward" />
                  </td>
                  <td>
                    <span class="rn-new" key={item.newName}>
                      {bad && <Icon name="warning" label={STATUS_LABEL[item.status]} />}
                      {item.newName}
                    </span>
                    {item.status !== "ok" && (
                      <span class="rn-status" title={item.message}>
                        {STATUS_LABEL[item.status]}
                        {bad && item.message !== "" ? ` — ${item.message}` : ""}
                      </span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}

export function RenamePage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf("rename");
  const paths: string[] = files.value.map((f) => f.path);
  const [busy, setBusy] = useState<boolean>(false);
  const key: string = JSON.stringify([paths, rules.value]);
  // WHY debounce: gõ mẫu tên gọi lõi mỗi phím thì giật; 150 ms vẫn thấy "tức thì".
  useEffect(() => {
    const timer: number = window.setTimeout(() => void refresh(paths), 150);
    return () => window.clearTimeout(timer);
  }, [key]);

  const replacePaths = (map: Map<string, string>): void => {
    files.value = files.value.map((f: PickedFile) => ({ ...f, path: map.get(f.path) ?? f.path }));
  };
  const undo = async (): Promise<void> => {
    try {
      const reply = await tool<{ restored: number; message: string }>("rename_undo", {});
      replacePaths(lastMoves);
      lastMoves = new Map();
      // WHY làm mới: chọn cả thư mục thì danh sách không đổi, nhưng tên tệp trong đó đã đổi trên đĩa.
      void refresh(files.value.map((f) => f.path));
      toast(reply.message);
    } catch (error: unknown) {
      toast(errorText(error));
    }
  };
  const apply = async (): Promise<void> => {
    setBusy(true);
    try {
      const reply = await tool<{ renamed: number }>("rename_apply", { paths, rules: rules.value });
      const moved: Map<string, string> = new Map((preview.value?.items ?? []).filter((i) => i.status === "ok").map((i) => [i.from, i.to]));
      replacePaths(moved);
      lastMoves = new Map([...moved].map(([from, to]) => [to, from]));
      void refresh(files.value.map((f) => f.path));
      toast(`Đã đổi tên ${reply.renamed} tệp`, { label: "Hoàn tác", run: () => void undo() }, 8000);
    } catch (error: unknown) {
      toast(errorText(error));
    } finally {
      setBusy(false);
    }
  };
  const p: PreviewReply | null = preview.value;
  const canApply: boolean = !busy && p !== null && p.problems === 0 && p.changes > 0 && previewError.value === null && !loading.value;
  return (
    <div class="page">
      <PageHead
        icon={meta.icon}
        tone={meta.tone}
        title={meta.title}
        description={meta.description}
        actions={
          <Button variant="text" icon="undo" onClick={() => void undo()}>
            Hoàn tác lần trước
          </Button>
        }
      />
      <Panel title="Tệp cần đổi tên" description="Thư mục sẽ lấy mọi tệp ở cấp đầu.">
        <FilePicker list={files} extensions={[]} title="Kéo thả tệp hoặc thư mục vào đây" hint="Mọi loại tệp: ảnh scan, PDF, tài liệu…" />
      </Panel>
      <RulesPanel />
      <Panel
        title="Xem trước"
        actions={
          <Button variant="text" small icon="refresh" onClick={() => (rules.value = { ...DEFAULT_RULES })}>
            Đặt lại quy tắc
          </Button>
        }
      >
        <PreviewTable />
      </Panel>
      <div class="action-bar">
        <div class="action-bar__row">
          <span class="t-body-sm muted">{p === null ? "Chưa có tệp." : p.problems > 0 ? "Sửa các tên bị đánh dấu để đổi được." : `${p.changes} tệp sẽ đổi tên.`}</span>
          <span class="action-bar__spacer" />
          <Button variant="filled" icon="drive_file_rename" disabled={!canApply} onClick={() => void apply()}>
            {p !== null && p.changes > 0 ? `Đổi tên ${p.changes} tệp` : "Đổi tên"}
          </Button>
        </div>
      </div>
    </div>
  );
}
