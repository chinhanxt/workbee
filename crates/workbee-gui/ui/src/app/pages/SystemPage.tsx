// Office & hệ thống: font Tiểu học, add-in, macro, tuỳ chọn Office, Normal.dotm, từ điển, dọn virus macro.
// Lõi: crates/workbee-office/src/system (SystemAction, capabilities) qua lệnh office_system / office_capabilities.
import { AddonList } from "../components/addons";
import "../design/pages-excel.css";
import type { ComponentChildren, JSX } from "preact";
import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { buildTask, defaultValues, SECTIONS, type MarginsValue, type Panel as SpecPanel, type Values } from "../../office-spec";
import { FileIcon } from "../components/files";
import { Button, Dialog, IconButton, Notice, NumberInput, PageHead, Segmented, Select, Skeleton, Spinner, Switch, TextInput, ToolGlyph, Icon, Combobox } from "../components/ui";
import type { IconName } from "../icons";
import { fonts } from "../lib/fonts";
import { baseName, call, errorText, pickFiles, pickFolder, reveal } from "../lib/ipc";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

interface Capabilities {
  os: string;
  officeDetected: boolean;
  supported: string[];
}

interface SystemItem {
  name: string;
  status: string;
  path: string | null;
}

interface SystemReport {
  message: string;
  items: SystemItem[];
}

type OfficeApp = "word" | "excel";

const OS_NAME: Record<string, string> = { windows: "Windows", macos: "macOS", linux: "Linux" };

const caps = signal<Capabilities | null>(null);
const capsError = signal<string | null>(null);
const busy = signal<string | null>(null);
/** Kết quả gần nhất của từng việc, hiện ngay dưới việc đó. */
const reports = signal<Record<string, SystemReport>>({});
const tweaks = signal({ disableProtectedView: true, disableStartScreen: true, disableSpellCheck: false });
const cleanFolders = signal<string[]>([]);
const addinApp = signal<OfficeApp>("word");
const addins = signal<SystemItem[] | null>(null);
const addinsLoading = signal<boolean>(false);
const normalOpen = signal<boolean>(false);

const formatPanel: SpecPanel = SECTIONS[0]!.panels[0]!;
const normalValues: Values = defaultValues(formatPanel);

function supported(kind: string): boolean {
  return caps.value?.supported.includes(kind) ?? false;
}

async function runSystem(kind: string, action: Record<string, unknown>): Promise<SystemReport | null> {
  busy.value = kind;
  try {
    const report: SystemReport = await call<SystemReport>("office_system", { action });
    reports.value = { ...reports.value, [kind]: report };
    toast(report.message);
    return report;
  } catch (error: unknown) {
    reports.value = { ...reports.value, [kind]: { message: errorText(error), items: [] } };
    toast(errorText(error));
    return null;
  } finally {
    busy.value = null;
  }
}

async function loadAddins(): Promise<void> {
  addinsLoading.value = true;
  try {
    const report: SystemReport = await call<SystemReport>("office_system", { action: { kind: "list_addins", app: addinApp.value } });
    addins.value = report.items;
  } catch (error: unknown) {
    addins.value = [];
    toast(errorText(error));
  } finally {
    addinsLoading.value = false;
  }
}

function ReportView({ kind }: { kind: string }): JSX.Element | null {
  const report: SystemReport | undefined = reports.value[kind];
  if (report === undefined) return null;
  return (
    <div class="stack stack--sm enter-fade" style={{ marginTop: "12px" }}>
      {report.items.length === 0 ? (
        <p class="t-body-sm muted">{report.message}</p>
      ) : (
        report.items.map((item, i) => (
          <div key={`${item.name}-${i}`} class="addin-row" style={{ animationDelay: `${Math.min(i, 8) * 30}ms` }}>
            {item.path ? <FileIcon path={item.path} /> : <ToolGlyph icon="check" tone="gray" small />}
            <div style={{ minWidth: 0 }}>
              <div class="file-row__name">{item.name}</div>
              <div class="file-row__meta">{item.status}</div>
            </div>
            {item.path ? <IconButton icon="folder_open" label="Mở thư mục" small onClick={() => void reveal(item.path!)} /> : <span />}
          </div>
        ))
      )}
    </div>
  );
}

/** Một dòng việc kiểu trang Cài đặt của Google: biểu tượng, tiêu đề, mô tả, nút ở phải. */
function SettingItem(props: {
  kind: string;
  icon: IconName;
  title: string;
  description: string;
  action?: () => void;
  actionLabel?: string;
  children?: ComponentChildren;
  extraActions?: ComponentChildren;
  index: number;
}): JSX.Element {
  const ok: boolean = caps.value === null || supported(props.kind);
  const running: boolean = busy.value === props.kind;
  return (
    <>
      <div class={`set-item ${ok ? "" : "set-item--off"}`} style={{ animationDelay: `${props.index * 35}ms` }}>
        <ToolGlyph icon={props.icon} tone="gray" small />
        <div class="set-item__text">
          <span class="t-title">{props.title}</span>
          <span class="t-body-sm muted">{props.description}</span>
          {!ok && <span class="set-item__note">Không dùng được trên {OS_NAME[caps.value?.os ?? ""] ?? "hệ điều hành này"}.</span>}
        </div>
        <div class="set-item__actions">
          {props.extraActions}
          {props.action && (
            <Button variant="tonal" small disabled={!ok || caps.value === null || busy.value !== null} onClick={props.action}>
              {running ? <Spinner small /> : props.actionLabel ?? "Chạy"}
            </Button>
          )}
        </div>
      </div>
      {(props.children || reports.value[props.kind]) && ok && (
        <div class="set-item__more">
          {props.children}
          <ReportView kind={props.kind} />
        </div>
      )}
    </>
  );
}

function NormalForm(): JSX.Element {
  const [, setTick] = useState<number>(0);
  const set = (key: string, value: unknown): void => {
    normalValues[key] = value;
    setTick((t) => t + 1);
  };
  const margins = normalValues["margins"] as MarginsValue;
  const select = (key: string): JSX.Element | null => {
    const field = formatPanel.fields.find((f) => f.key === key);
    if (!field || field.kind !== "select") return null;
    return <Select label={field.label} value={String(normalValues[key])} options={field.options} onChange={(v) => set(key, v)} />;
  };
  return (
    <div class="stack enter-fade">
      <div class="form-grid">
        <Combobox label="Font chữ" value={String(normalValues["font"])} suggestions={fonts.value} onInput={(v) => set("font", v)} />
        {select("fontSize")}
        {select("paper")}
        {select("lineSpacing")}
        <NumberInput label="Cách đoạn trước" value={Number(normalValues["spaceBefore"])} min={0} unit="pt" onInput={(v) => set("spaceBefore", v)} />
        <NumberInput label="Cách đoạn sau" value={Number(normalValues["spaceAfter"])} min={0} unit="pt" onInput={(v) => set("spaceAfter", v)} />
        {select("indent")}
        <NumberInput label="Độ thụt" value={Number(normalValues["indentCm"])} step={0.01} min={0} unit="cm" onInput={(v) => set("indentCm", v)} />
      </div>
      <div class="field">
        <span class="field__label">Lề (cm)</span>
        <div class="margins">
          {(["top", "bottom", "left", "right"] as const).map((side) => (
            <NumberInput
              key={side}
              label={{ top: "Trên", bottom: "Dưới", left: "Trái", right: "Phải" }[side]}
              value={margins[side]}
              step={0.1}
              min={0}
              unit="cm"
              onInput={(v) => set("margins", { ...margins, [side]: v })}
            />
          ))}
        </div>
      </div>
      <Switch label="Tắt gạch chân chính tả / ngữ pháp" checked={normalValues["hideSpellingErrors"] === true} onChange={(v) => set("hideSpellingErrors", v)} />
      <div class="row">
        <Button
          variant="filled"
          icon="save"
          disabled={busy.value !== null}
          onClick={() => {
            const task: Values = buildTask(formatPanel, formatPanel.actions[0]!, normalValues);
            delete task["kind"];
            delete task["applyToAllText"];
            void runSystem("set_normal_template", { kind: "set_normal_template", ...task });
          }}
        >
          Lưu vào mẫu mặc định của Word
        </Button>
        <span class="t-body-sm muted">Bản cũ được sao lưu. Hãy đóng Word trước khi lưu.</span>
      </div>
    </div>
  );
}

function AddinManager(): JSX.Element {
  const [remove, setRemove] = useState<SystemItem | null>(null);
  const ok: boolean = supported("list_addins");
  useEffect(() => {
    if (ok) void loadAddins();
  }, [ok, addinApp.value]);
  const add = async (): Promise<void> => {
    const exts: string[] = addinApp.value === "word" ? ["dotm", "dot", "wll"] : ["xlam", "xla", "xll"];
    const [path] = await pickFiles(exts, false, "Tiện ích gắn thêm");
    if (path === undefined) return;
    if ((await runSystem("add_addin", { kind: "add_addin", app: addinApp.value, path })) !== null) void loadAddins();
  };
  return (
    <div class="stack">
      <div class="row row--between">
        <Segmented
          label="Ứng dụng"
          value={addinApp.value}
          options={[
            ["word", "Word"],
            ["excel", "Excel"],
          ]}
          onChange={(v) => (addinApp.value = v)}
        />
        <div class="row">
          <IconButton icon="refresh" label="Tải lại danh sách" disabled={!ok || addinsLoading.value} onClick={() => void loadAddins()} />
          <Button variant="tonal" icon="add" small disabled={!supported("add_addin") || busy.value !== null} onClick={() => void add()}>
            Thêm tiện ích
          </Button>
        </div>
      </div>
      {addinsLoading.value ? (
        <Skeleton rows={3} />
      ) : addins.value === null || addins.value.length === 0 ? (
        <p class="t-body-sm muted">{addins.value === null ? "Chưa tải danh sách." : `Chưa có tiện ích gắn thêm nào cho ${addinApp.value === "word" ? "Word" : "Excel"}.`}</p>
      ) : (
        <div>
          {addins.value.map((item, i) => (
            <div key={`${item.name}-${i}`} class="addin-row" style={{ animationDelay: `${Math.min(i, 8) * 30}ms` }}>
              <FileIcon path={item.path ?? item.name} />
              <div style={{ minWidth: 0 }}>
                <div class="file-row__name">{item.name}</div>
                <div class="file-row__meta">
                  {item.status}
                  {item.path ? ` · ${item.path}` : ""}
                </div>
              </div>
              <IconButton icon="delete" label={`Gỡ ${item.name}`} small disabled={!supported("remove_addin") || busy.value !== null} onClick={() => setRemove(item)} />
            </div>
          ))}
        </div>
      )}
      <Dialog
        open={remove !== null}
        title="Gỡ tiện ích gắn thêm?"
        onClose={() => setRemove(null)}
        actions={
          <>
            <Button onClick={() => setRemove(null)}>Huỷ</Button>
            <Button
              variant="filled"
              onClick={() => {
                const item: SystemItem | null = remove;
                setRemove(null);
                if (item) void runSystem("remove_addin", { kind: "remove_addin", app: addinApp.value, name: item.name }).then(() => loadAddins());
              }}
            >
              Gỡ
            </Button>
          </>
        }
      >
        “{remove?.name}” sẽ bị tắt và gỡ khỏi {addinApp.value === "word" ? "Word" : "Excel"}.
      </Dialog>
    </div>
  );
}

function CleanerForm(): JSX.Element {
  return (
    <div class="stack">
      {cleanFolders.value.length > 0 && (
        <div>
          {cleanFolders.value.map((folder) => (
            <div key={folder} class="addin-row">
              <FileIcon path={folder} isDir />
              <div style={{ minWidth: 0 }}>
                <div class="file-row__name">{baseName(folder)}</div>
                <div class="file-row__meta">{folder}</div>
              </div>
              <IconButton icon="close" label="Bỏ thư mục" small onClick={() => (cleanFolders.value = cleanFolders.value.filter((f) => f !== folder))} />
            </div>
          ))}
        </div>
      )}
      <div class="row">
        <Button
          variant="outlined"
          icon="folder_open"
          small
          onClick={() =>
            void pickFolder().then((p) => {
              if (p && !cleanFolders.value.includes(p)) cleanFolders.value = [...cleanFolders.value, p];
            })
          }
        >
          Thêm thư mục quét
        </Button>
        <span class="t-body-sm muted">Thư mục khởi động của Office luôn được quét.</span>
      </div>
    </div>
  );
}

export function SystemPage({ meta }: { meta: PageMeta }): JSX.Element {
  useEffect(() => {
    if (caps.value !== null) return;
    void call<Capabilities>("office_capabilities")
      .then((c) => (caps.value = c))
      .catch((error: unknown) => (capsError.value = errorText(error)));
  }, []);
  const c: Capabilities | null = caps.value;
  let index: number = 0;
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      {capsError.value ? (
        <Notice tone="error">Không đọc được thông tin máy: {capsError.value}</Notice>
      ) : c === null ? (
        <Skeleton rows={1} kind="line" />
      ) : (
        <div class="sys-banner enter-fade">
          <span class="chip">
            <Icon name="computer" />
            {OS_NAME[c.os] ?? c.os}
          </span>
          <span class={`chip ${c.officeDetected ? "chip--status-ok" : ""}`}>
            <span class={`status-dot ${c.officeDetected ? "status-dot--ok" : ""}`} />
            {c.officeDetected ? "Đã có Microsoft Office" : "Chưa thấy Microsoft Office"}
          </span>
        </div>
      )}
      <section class="stack stack--sm">
        <h2 class="section-title">Thành phần bổ sung</h2>
        <p class="t-body-sm muted">Một số việc cần chương trình miễn phí bên ngoài. Bấm Cài đặt, Workbee tự tải và cài đúng cách cho máy này.</p>
        <AddonList />
      </section>

      <section class="stack stack--sm">
        <h2 class="section-title">Cài đặt cho máy</h2>
        <div class="set-list">
          <SettingItem
            index={index++}
            kind="install_fonts"
            icon="font_download"
            title="Font chữ Tiểu học"
            description="Cài 8 font HP001 (4 hàng, 5 hàng, ô ly) và Học Trò cho người dùng hiện tại, không cần quyền quản trị."
            actionLabel="Cài font"
            action={() => void runSystem("install_fonts", { kind: "install_fonts" })}
          />
          <SettingItem
            index={index++}
            kind="install_dictionary"
            icon="spellcheck"
            title="Từ điển chính tả tiếng Việt"
            description="Khoảng 75.000 từ, làm từ điển tự tạo cho Microsoft Office hoặc trình soạn văn bản khác trên máy."
            actionLabel="Cài từ điển"
            action={() => void runSystem("install_dictionary", { kind: "install_dictionary" })}
          />
          <SettingItem
            index={index++}
            kind="install_addins"
            icon="extension"
            title="Tiện ích nâng cao cho Word và Excel"
            description="Chép bộ Tiện ích Word (.dotm) và VnTools Excel (.xlam) vào thư mục khởi động của Office."
            actionLabel="Cài tiện ích"
            action={() => void runSystem("install_addins", { kind: "install_addins" })}
          />
        </div>
      </section>
      <section class="stack stack--sm">
        <h2 class="section-title">Microsoft Office</h2>
        <div class="set-list">
          <SettingItem
            index={index++}
            kind="enable_macros"
            icon="lock_open"
            title="Cho phép mã lệnh tự động"
            description="Cho phép mã lệnh tự động chạy trong Word, Excel, PowerPoint và cho mã lệnh tự động điều khiển Word, Excel."
            actionLabel="Cho phép"
            action={() => void runSystem("enable_macros", { kind: "enable_macros" })}
          />
          <SettingItem
            index={index++}
            kind="office_tweaks"
            icon="tune"
            title="Tuỳ chọn Office"
            description="Tắt chế độ xem an toàn, bỏ màn hình chào, tắt kiểm tra chính tả."
            actionLabel="Áp dụng"
            action={() => void runSystem("office_tweaks", { kind: "office_tweaks", ...tweaks.value })}
          >
            <div class="switch-list">
              <Switch label="Tắt chế độ xem an toàn" description="Mở tệp tải về mà không qua chế độ chỉ xem." checked={tweaks.value.disableProtectedView} onChange={(v) => (tweaks.value = { ...tweaks.value, disableProtectedView: v })} />
              <Switch label="Bỏ màn hình chào" description="Mở Word/Excel vào thẳng tài liệu trống." checked={tweaks.value.disableStartScreen} onChange={(v) => (tweaks.value = { ...tweaks.value, disableStartScreen: v })} />
              <Switch label="Tắt kiểm tra chính tả, ngữ pháp" checked={tweaks.value.disableSpellCheck} onChange={(v) => (tweaks.value = { ...tweaks.value, disableSpellCheck: v })} />
            </div>
          </SettingItem>
          <SettingItem
            index={index++}
            kind="set_normal_template"
            icon="description"
            title="Mặc định văn bản Word mới"
            description="Font, khổ giấy, lề, giãn dòng cho mọi văn bản Word tạo mới."
            extraActions={
              <Button variant="text" small icon={normalOpen.value ? "close" : "edit"} disabled={!supported("set_normal_template")} onClick={() => (normalOpen.value = !normalOpen.value)}>
                {normalOpen.value ? "Thu gọn" : "Thiết lập"}
              </Button>
            }
          >
            {normalOpen.value && <NormalForm />}
          </SettingItem>
          <SettingItem index={index++} kind="list_addins" icon="extension" title="Tiện ích gắn thêm của Word, Excel" description="Xem, thêm, gỡ tiện ích gắn thêm của Word và Excel.">
            <AddinManager />
          </SettingItem>
        </div>
      </section>
      <section class="stack stack--sm">
        <h2 class="section-title">An toàn</h2>
        <div class="set-list">
          <SettingItem
            index={index++}
            kind="clean_macro_viruses"
            icon="pest_control"
            title="Dọn virus ẩn trong tệp Office"
            description="Tệp lạ có mã lệnh tự động trong thư mục khởi động được cách ly; tệp nhiễm trong thư mục bạn chọn được gỡ mã lệnh tự động ra bản sạch."
            actionLabel="Quét và dọn"
            action={() => void runSystem("clean_macro_viruses", { kind: "clean_macro_viruses", folders: cleanFolders.value })}
          >
            <CleanerForm />
          </SettingItem>
        </div>
      </section>
    </div>
  );
}
