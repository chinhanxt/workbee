// Trang công cụ theo biểu mẫu khai báo (office-spec.ts): Word, Trang in Excel, Đổi mã & macro.
import type { JSX } from "preact";
import { useState } from "preact/hooks";
import { signal } from "@preact/signals";
import {
  buildTask,
  defaultValues,
  dialogExtensions,
  fileMatches,
  SECTIONS,
  type Action,
  type Field as SpecField,
  type MarginsValue,
  type Panel,
  type Section,
  type Values,
} from "../../office-spec";
import { ActionBar, JobResults } from "../components/feedback";
import { addFiles, filesOf, FilePicker, type PickedFile } from "../components/files";
import { Button, Dialog, NumberInput, PageHead, Panel as Box, Segmented, Select, Switch, Tabs, TextInput } from "../components/ui";
import type { IconName } from "../icons";
import { job, runOffice } from "../lib/job";
import { fonts } from "../lib/fonts";
import type { PageMeta } from "./registry";

/** Icon cho từng nút việc. */
const TASK_ICON: Record<string, IconName> = {
  word_format: "format_paint",
  word_page_numbers: "format_list_numbered",
  word_remove_page_numbers: "delete",
  word_remove_sections: "delete",
  word_count_sections: "numbers",
  word_orientation: "rotate_right",
  word_rotate_pages: "rotate_right",
  word_reset_orientation: "undo",
  word_header_toc: "toc",
  word_update_toc: "refresh",
  word_nd30_headings: "title",
  word_fix: "cleaning_services",
  word_quotes: "format_quote",
  word_security: "shield",
  excel_page_numbers: "format_list_numbered",
  excel_print_setup: "print",
  excel_reset_print: "undo",
  excel_normalize_dates: "calendar_month",
  excel_cleanup: "cleaning_services",
  excel_security: "shield",
  convert_encoding: "translate",
  change_case: "format_size",
  remove_macros: "shield",
};

const SECTION_FOR_PAGE: Record<string, string> = { word: "word", excel: "excel", encoding: "chung" };

/** Nhãn tab ngắn + icon (tiêu đề đầy đủ vẫn hiện ở đầu khối nội dung). */
const TAB_FOR_PANEL: Record<string, readonly [string, IconName]> = {
  "word-format": ["Định dạng", "format_paint"],
  "word-page-numbers": ["Số trang", "format_list_numbered"],
  "word-orientation": ["Hướng trang", "rotate_right"],
  "word-toc": ["Mục lục", "toc"],
  "word-nd30": ["Heading NĐ30", "title"],
  "word-fix": ["Sửa lỗi", "cleaning_services"],
  "word-security": ["Bảo mật", "shield"],
  "excel-page-numbers": ["Số trang", "format_list_numbered"],
  "excel-print": ["Trang in", "print"],
  "excel-dates": ["Ngày & dọn tệp", "calendar_month"],
  "excel-security": ["Bảo mật", "shield"],
  encoding: ["Bảng mã", "translate"],
  case: ["Hoa / thường", "format_size"],
  macros: ["Gỡ macro", "pest_control"],
};

const outputMode = signal<"new_file" | "overwrite">("new_file");
const valuesByPanel: Map<string, Values> = new Map();

function valuesOf(panel: Panel): Values {
  let values: Values | undefined = valuesByPanel.get(panel.id);
  if (values === undefined) {
    values = defaultValues(panel);
    valuesByPanel.set(panel.id, values);
  }
  return values;
}

function FieldControl({ field, values, rerender }: { field: SpecField; values: Values; rerender: () => void }): JSX.Element | null {
  const set = (value: unknown): void => {
    values[field.key] = value;
    rerender();
  };
  switch (field.kind) {
    case "select":
      return <Select label={field.label} value={String(values[field.key] ?? field.def)} options={field.options} onChange={set} />;
    case "number":
      return <NumberInput label={field.label} value={Number(values[field.key])} step={field.step} min={field.min} max={field.max} unit={field.unit} onInput={set} />;
    case "text":
      return <TextInput label={field.label} value={String(values[field.key] ?? "")} placeholder={field.placeholder} hint={field.hint} onInput={set} />;
    case "password":
      return <TextInput label={field.label} type="password" value={String(values[field.key] ?? "")} hint={field.hint} onInput={set} />;
    case "font":
      return <TextInput label={field.label} value={String(values[field.key] ?? "")} list="wb-fonts" onInput={set} />;
    case "margins": {
      const m = values[field.key] as MarginsValue;
      const side = (key: keyof MarginsValue, label: string): JSX.Element => (
        <NumberInput label={label} value={m[key]} step={0.1} min={0} unit="cm" onInput={(v) => set({ ...m, [key]: v })} />
      );
      return (
        <div class="field span-all">
          <span class="field__label">{field.label}</span>
          <div class="margins">
            {side("top", "Trên")}
            {side("bottom", "Dưới")}
            {side("left", "Trái")}
            {side("right", "Phải")}
            <div class="row">
              {(field.presets ?? []).map((p) => (
                <Button key={p.label} variant="text" small onClick={() => set({ ...p.value })}>
                  {p.label}
                </Button>
              ))}
            </div>
          </div>
        </div>
      );
    }
    case "check":
      return null;
  }
}

function PanelForm({ panel, owner }: { panel: Panel; owner: string }): JSX.Element {
  const [, setTick] = useState<number>(0);
  const [confirm, setConfirm] = useState<Action | null>(null);
  const rerender = (): void => setTick((t) => t + 1);
  const values: Values = valuesOf(panel);
  const files = filesOf(`spec-${SECTION_FOR_PAGE[owner] ?? owner}`);
  const inputs: SpecField[] = panel.fields.filter((f) => f.kind !== "check");
  const switches: SpecField[] = panel.fields.filter((f) => f.kind === "check");
  const busy: boolean = job.value?.running === true;
  const usable = (action: Action): PickedFile[] => files.value.filter((f) => fileMatches(action.task, f.path, f.isDir));

  const run = async (action: Action): Promise<void> => {
    const targets: PickedFile[] = usable(action);
    const task: Values = buildTask(panel, action, values);
    await runOffice(owner, action.label, { task, targets: targets.map((t) => t.path), output: outputMode.value });
  };
  const request = (action: Action): void => {
    if (outputMode.value === "overwrite" && action.readOnly !== true) setConfirm(action);
    else void run(action);
  };

  const primary: Action[] = panel.actions.filter((a) => a.primary);
  const others: Action[] = panel.actions.filter((a) => !a.primary);
  const anyUsable: boolean = panel.actions.some((a) => usable(a).length > 0);

  return (
    <>
      <Box title="Tệp cần xử lý" description="Chọn tệp hoặc cả thư mục; thư mục sẽ lấy các tệp phù hợp ở cấp đầu.">
        <FilePicker list={files} extensions={dialogExtensions(panel.family)} accepts={(f) => panel.actions.some((a) => fileMatches(a.task, f.path, f.isDir))} />
      </Box>
      <Box title={panel.title} description={panel.description}>
        <div class="stack stack--lg">
          {inputs.length > 0 && (
            <div class="form-grid">
              {inputs.map((f) => (
                <FieldControl key={f.key} field={f} values={values} rerender={rerender} />
              ))}
            </div>
          )}
          {switches.length > 0 && (
            <div class="switch-list">
              {switches.map((f) => (
                <Switch
                  key={f.key}
                  label={f.label}
                  checked={values[f.key] === true}
                  onChange={(v) => {
                    values[f.key] = v;
                    rerender();
                  }}
                />
              ))}
            </div>
          )}
          {panel.note && <p class="t-body-sm muted">{panel.note}</p>}
          <div class="row">
            <span class="field__label" style={{ marginRight: "8px" }}>
              Ghi kết quả
            </span>
            <Segmented
              label="Ghi kết quả"
              value={outputMode.value}
              options={[
                ["new_file", "Tạo tệp mới (-vp)"],
                ["overwrite", "Ghi đè tệp gốc"],
              ]}
              onChange={(v) => (outputMode.value = v)}
            />
          </div>
        </div>
      </Box>
      <JobResults owner={owner} onUseOutputs={(paths) => ((files.value = []), addFiles(files, paths, false))} />
      <ActionBar owner={owner} note={anyUsable ? null : "Chọn tệp phù hợp để bắt đầu."}>
        {others.map((a) => (
          <Button key={a.label} variant={a.danger ? "text" : "outlined"} danger={a.danger} icon={TASK_ICON[a.task]} disabled={busy || usable(a).length === 0} onClick={() => request(a)}>
            {a.label}
          </Button>
        ))}
        {primary.map((a) => (
          <Button key={a.label} variant="filled" icon={TASK_ICON[a.task] ?? "play_arrow"} disabled={busy || usable(a).length === 0} onClick={() => request(a)}>
            {a.label}
          </Button>
        ))}
      </ActionBar>
      <Dialog
        open={confirm !== null}
        title="Ghi đè tệp gốc?"
        onClose={() => setConfirm(null)}
        actions={
          <>
            <Button onClick={() => setConfirm(null)}>Huỷ</Button>
            <Button
              variant="filled"
              onClick={() => {
                const action: Action | null = confirm;
                setConfirm(null);
                if (action) void run(action);
              }}
            >
              Ghi đè
            </Button>
          </>
        }
      >
        Tệp gốc sẽ được thay bằng kết quả “{confirm?.label}”. Không hoàn tác được.
      </Dialog>
    </>
  );
}

const tabByPage: Map<string, string> = new Map();

export function SpecPage({ meta }: { meta: PageMeta }): JSX.Element {
  const section: Section = SECTIONS.find((s) => s.id === SECTION_FOR_PAGE[meta.id])!;
  const [tab, setTab] = useState<string>(tabByPage.get(meta.id) ?? section.panels[0]!.id);
  const panel: Panel = section.panels.find((p) => p.id === tab) ?? section.panels[0]!;
  return (
    <div class="page" key={meta.id}>
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <Tabs
        value={panel.id}
        tabs={section.panels.map((p) => {
          const short = TAB_FOR_PANEL[p.id];
          return short ? ([p.id, short[0], short[1]] as const) : ([p.id, p.title] as const);
        })}
        onChange={(id) => {
          tabByPage.set(meta.id, id);
          setTab(id);
        }}
      />
      <div class="stack stack--lg enter-fade" key={panel.id}>
        <PanelForm panel={panel} owner={meta.id} />
      </div>
      <datalist id="wb-fonts">
        {fonts.value.map((f) => (
          <option key={f} value={f} />
        ))}
      </datalist>
    </div>
  );
}
