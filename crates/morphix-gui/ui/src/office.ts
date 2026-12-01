// Cửa sổ chính "Tiện ích văn phòng": Word, Excel, đổi mã, chữ tiếng Việt, cấu hình Office, chuyển đổi file.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import {
  buildTask,
  CASE_MODES,
  defaultValues,
  dialogExtensions,
  ENCODINGS,
  fileMatches,
  SECTIONS,
  type Action,
  type Field,
  type MarginsValue,
  type Panel,
  type Section,
  type Values,
} from "./office-spec";

interface FileReport {
  input: string;
  output: string | null;
  ok: boolean;
  message: string;
}

interface Target {
  path: string;
  isDir: boolean;
}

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

type View = "word" | "excel" | "chung" | "text" | "system" | "convert";

const NAV: readonly { id: View; title: string; icon: string }[] = [
  { id: "word", title: "Word", icon: "📜" },
  { id: "excel", title: "Excel", icon: "🧮" },
  { id: "chung", title: "Đổi mã - Macro", icon: "🔤" },
  { id: "text", title: "Chữ tiếng Việt", icon: "✍️" },
  { id: "system", title: "Office & Hệ thống", icon: "🛠️" },
  { id: "convert", title: "Chuyển đổi file", icon: "🔄" },
];

const COMMON_FONTS: readonly string[] = [
  "Times New Roman",
  "Arial",
  "Calibri",
  "Cambria",
  "Tahoma",
  "Verdana",
  "Segoe UI",
  "Roboto",
  "Liberation Serif",
  "Liberation Sans",
  ".VnTime",
  ".VnTimeH",
  ".VnArial",
  "VNI-Times",
  "VNI-Helve",
  "HP001 4 hàng",
];

let view: View = "word";
const panelChoice: Record<string, string> = {};
const panelValues: Record<string, Values> = {};
let targets: Target[] = [];
let outputMode: "new_file" | "overwrite" = "new_file";
let running: boolean = false;
let progress: { done: number; total: number } | null = null;
let results: { title: string; reports: FileReport[] } | null = null;
let banner: { kind: "error" | "info"; text: string } | null = null;
let fonts: string[] = [...COMMON_FONTS];
let capabilities: Capabilities | null = null;
let systemLog: SystemReport | null = null;
let systemBusy: string | null = null;
let textInput: string = "";
let textOutput: string = "";
let addinApp: "word" | "excel" = "word";
let addinItems: SystemItem[] = [];
let cleanFolders: string[] = [];
let tweaks = { disableProtectedView: true, disableStartScreen: true, disableSpellCheck: false };

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className: string = "", text: string = ""): HTMLElementTagNameMap[K] {
  const node: HTMLElementTagNameMap[K] = document.createElement(tag);
  if (className !== "") {
    node.className = className;
  }
  // WHY textContent: tên file là dữ liệu người dùng, không bao giờ được hiểu là HTML.
  node.textContent = text;
  return node;
}

function button(label: string, className: string, onClick: () => void, disabled: boolean = false): HTMLButtonElement {
  const b: HTMLButtonElement = el("button", className, label);
  b.type = "button";
  b.disabled = disabled;
  b.addEventListener("click", onClick);
  return b;
}

function describeError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function baseName(path: string): string {
  return path.split(/[\\/]/).filter((p) => p !== "").pop() ?? path;
}

function looksLikeDir(path: string): boolean {
  return !/\.[A-Za-z0-9]{1,5}$/.test(baseName(path));
}

function addTargets(paths: readonly string[], isDir: boolean | null): void {
  for (const path of paths) {
    if (!targets.some((t) => t.path === path)) {
      targets.push({ path, isDir: isDir ?? looksLikeDir(path) });
    }
  }
  render();
}

// ------------------------------------------------------------------ dựng biểu mẫu

function fieldControl(panel: Panel, field: Field, values: Values): HTMLElement {
  const wrap: HTMLDivElement = el("div", `of-field of-field-${field.kind}`);
  const id: string = `${panel.id}-${field.key}`;
  if (field.kind === "check") {
    const label: HTMLLabelElement = el("label", "of-check");
    const input: HTMLInputElement = el("input");
    input.type = "checkbox";
    input.id = id;
    input.checked = values[field.key] === true;
    input.addEventListener("change", () => {
      values[field.key] = input.checked;
    });
    label.append(input, el("span", "", field.label));
    wrap.append(label);
    return wrap;
  }
  const label: HTMLLabelElement = el("label", "of-label", field.label);
  label.htmlFor = id;
  wrap.append(label);
  if (field.kind === "select") {
    const select: HTMLSelectElement = el("select", "of-input");
    select.id = id;
    for (const [value, text] of field.options) {
      const option: HTMLOptionElement = el("option", "", text);
      option.value = value;
      select.append(option);
    }
    select.value = String(values[field.key] ?? field.def);
    select.addEventListener("change", () => {
      values[field.key] = select.value;
    });
    wrap.append(select);
  } else if (field.kind === "number") {
    const row: HTMLDivElement = el("div", "of-inline");
    const input: HTMLInputElement = el("input", "of-input of-number");
    input.type = "number";
    input.id = id;
    input.step = String(field.step ?? 1);
    if (field.min !== undefined) input.min = String(field.min);
    if (field.max !== undefined) input.max = String(field.max);
    input.value = String(values[field.key] ?? field.def);
    input.addEventListener("input", () => {
      values[field.key] = input.value;
    });
    row.append(input);
    if (field.unit !== undefined) row.append(el("span", "of-unit", field.unit));
    wrap.append(row);
  } else if (field.kind === "text" || field.kind === "password" || field.kind === "font") {
    const input: HTMLInputElement = el("input", "of-input");
    input.id = id;
    input.type = field.kind === "password" ? "password" : "text";
    input.value = String(values[field.key] ?? "");
    if (field.kind === "text" && field.placeholder !== undefined) input.placeholder = field.placeholder;
    if (field.kind === "font") {
      input.setAttribute("list", "of-fonts");
      input.spellcheck = false;
    }
    input.addEventListener("input", () => {
      values[field.key] = input.value;
    });
    wrap.append(input);
    if ((field.kind === "text" || field.kind === "password") && field.hint !== undefined) {
      wrap.append(el("p", "of-hint", field.hint));
    }
  } else if (field.kind === "margins") {
    const m = values[field.key] as MarginsValue;
    const row: HTMLDivElement = el("div", "of-margins");
    const sides: readonly [keyof MarginsValue, string][] = [
      ["top", "Trên"],
      ["bottom", "Dưới"],
      ["left", "Trái"],
      ["right", "Phải"],
    ];
    for (const [side, text] of sides) {
      const cell: HTMLLabelElement = el("label", "of-margin");
      cell.append(el("span", "", text));
      const input: HTMLInputElement = el("input", "of-input of-number");
      input.type = "number";
      input.step = "0.1";
      input.min = "0";
      input.value = String(m[side]);
      input.addEventListener("input", () => {
        m[side] = Number(input.value);
      });
      cell.append(input);
      row.append(cell);
    }
    for (const preset of field.presets ?? []) {
      row.append(
        button(preset.label, "btn btn-ghost of-small", () => {
          values[field.key] = { ...preset.value };
          render();
        }),
      );
    }
    wrap.append(row);
  }
  return wrap;
}

function renderTargetBar(section: Section, panel: Panel): HTMLElement {
  const bar: HTMLDivElement = el("div", "of-targets");
  const head: HTMLDivElement = el("div", "of-targets-head");
  head.append(el("strong", "", "File hoặc thư mục cần xử lý"));
  const actions: HTMLDivElement = el("div", "of-row-gap");
  actions.append(
    button("📁 Chọn file", "btn btn-outline of-small", () => void pickFiles(panel)),
    button("🗂 Chọn thư mục", "btn btn-outline of-small", () => void pickFolder()),
  );
  if (targets.length > 0) {
    actions.append(
      button("Xoá hết", "btn btn-ghost of-small", () => {
        targets = [];
        render();
      }),
    );
  }
  head.append(actions);
  bar.append(head);
  if (targets.length === 0) {
    bar.append(el("p", "of-empty", `Kéo thả file ${section.title === "Excel" ? "Excel" : "Word/Excel"} hoặc thư mục vào đây, hoặc bấm Chọn file / Chọn thư mục.`));
  } else {
    const list: HTMLUListElement = el("ul", "of-chips");
    for (const target of targets) {
      const usable: boolean = panel.actions.some((a) => fileMatches(a.task, target.path, target.isDir));
      const chip: HTMLLIElement = el("li", usable ? "of-chip" : "of-chip is-muted");
      chip.title = target.path;
      chip.append(el("span", "", `${target.isDir ? "🗂" : "📄"} ${baseName(target.path)}`));
      chip.append(
        button("✕", "of-chip-x", () => {
          targets = targets.filter((t) => t !== target);
          render();
        }),
      );
      list.append(chip);
    }
    bar.append(list);
  }
  const mode: HTMLDivElement = el("div", "of-output");
  mode.append(el("span", "of-label", "Ghi kết quả:"));
  const seg: HTMLDivElement = el("div", "segmented");
  for (const [value, text] of [
    ["new_file", "Tạo file mới (thêm -vp)"],
    ["overwrite", "Ghi đè file gốc"],
  ] as const) {
    const b: HTMLButtonElement = button(text, "", () => {
      outputMode = value;
      render();
    });
    b.setAttribute("aria-selected", String(outputMode === value));
    seg.append(b);
  }
  mode.append(seg);
  bar.append(mode);
  return bar;
}

function renderPanel(section: Section): HTMLElement {
  const box: HTMLDivElement = el("div", "of-section");
  const chosen: string = panelChoice[section.id] ?? section.panels[0]!.id;
  const panel: Panel = section.panels.find((p) => p.id === chosen) ?? section.panels[0]!;
  const tabs: HTMLDivElement = el("div", "segmented of-tabs");
  for (const p of section.panels) {
    const b: HTMLButtonElement = button(p.title, "", () => {
      panelChoice[section.id] = p.id;
      render();
    });
    b.setAttribute("aria-selected", String(p.id === panel.id));
    tabs.append(b);
  }
  box.append(tabs);
  box.append(renderTargetBar(section, panel));

  const card: HTMLDivElement = el("div", "of-card");
  card.append(el("h2", "of-card-title", panel.title), el("p", "of-card-desc", panel.description));
  const values: Values = (panelValues[panel.id] ??= defaultValues(panel));
  if (panel.fields.length > 0) {
    const grid: HTMLDivElement = el("div", "of-grid");
    for (const field of panel.fields) {
      grid.append(fieldControl(panel, field, values));
    }
    card.append(grid);
  }
  if (panel.note !== undefined) {
    card.append(el("p", "of-note", `💡 ${panel.note}`));
  }
  const actions: HTMLDivElement = el("div", "of-actions");
  for (const action of panel.actions) {
    const cls: string = action.primary === true ? "btn btn-primary" : action.danger === true ? "btn btn-outline of-danger" : "btn btn-outline";
    actions.append(button(action.label, cls, () => void runAction(panel, action, values), running));
  }
  if (running) {
    actions.append(button("⏹ Dừng", "btn btn-ghost", () => void invoke("office_cancel")));
  }
  card.append(actions);
  if (running && progress !== null) {
    const bar: HTMLDivElement = el("div", "bar-track of-progress");
    const fill: HTMLDivElement = el("div", "bar-fill");
    fill.style.width = `${progress.total === 0 ? 0 : Math.round((progress.done / progress.total) * 100)}%`;
    bar.append(fill);
    card.append(bar, el("p", "of-hint", `Đang xử lý ${Math.min(progress.done + 1, progress.total)}/${progress.total}…`));
  }
  box.append(card);
  box.append(renderResults());
  return box;
}

function renderResults(): HTMLElement {
  const wrap: HTMLDivElement = el("div", "of-results");
  if (results === null) {
    return wrap;
  }
  const ok: number = results.reports.filter((r) => r.ok).length;
  const head: HTMLDivElement = el("div", "of-results-head");
  head.append(el("strong", "", `${results.title}: ${ok}/${results.reports.length} file thành công`));
  const outputs: string[] = results.reports.filter((r) => r.ok && r.output !== null).map((r) => r.output!);
  if (outputs.length > 0 && outputMode === "new_file") {
    head.append(
      button("Dùng file kết quả làm đầu vào", "btn btn-ghost of-small", () => {
        targets = outputs.map((path) => ({ path, isDir: false }));
        results = null;
        render();
      }),
    );
  }
  wrap.append(head);
  const list: HTMLUListElement = el("ul", "of-result-list");
  for (const report of results.reports) {
    const row: HTMLLIElement = el("li", report.ok ? "of-result" : "of-result is-failed");
    const text: HTMLDivElement = el("div", "of-result-text");
    text.append(el("span", "of-result-name", `${report.ok ? "✅" : "❌"} ${baseName(report.output ?? report.input)}`));
    text.append(el("span", "of-result-msg", report.message));
    row.append(text);
    const reveal: string = report.output ?? report.input;
    row.append(button("Mở thư mục", "btn btn-ghost of-small", () => void revealPath(reveal)));
    list.append(row);
  }
  wrap.append(list);
  return wrap;
}

// ------------------------------------------------------------------ chữ tiếng Việt

function encodingSelect(id: string, value: string): HTMLSelectElement {
  const select: HTMLSelectElement = el("select", "of-input");
  select.id = id;
  for (const [v, t] of ENCODINGS) {
    const o: HTMLOptionElement = el("option", "", t);
    o.value = v;
    select.append(o);
  }
  select.value = value;
  return select;
}

function renderTextTools(): HTMLElement {
  const box: HTMLDivElement = el("div", "of-section");
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "Chữ tiếng Việt"),
    el("p", "of-card-desc", "Dán chữ vào ô bên trái, chọn việc, kết quả hiện bên phải. Mỗi dòng xử lý riêng với đọc số, họ tên, ngày tháng."),
  );
  const panes: HTMLDivElement = el("div", "of-text-panes");
  const input: HTMLTextAreaElement = el("textarea", "of-textarea");
  input.placeholder = "Dán chữ vào đây…";
  input.value = textInput;
  input.addEventListener("input", () => {
    textInput = input.value;
  });
  const output: HTMLTextAreaElement = el("textarea", "of-textarea");
  output.readOnly = true;
  output.placeholder = "Kết quả";
  output.value = textOutput;
  panes.append(input, output);
  card.append(panes);

  const tools: HTMLDivElement = el("div", "of-tool-groups");
  const group = (title: string, ...children: HTMLElement[]): HTMLDivElement => {
    const g: HTMLDivElement = el("div", "of-tool-group");
    g.append(el("span", "of-label", title));
    const row: HTMLDivElement = el("div", "of-row-gap");
    row.append(...children);
    g.append(row);
    return g;
  };
  const from: HTMLSelectElement = encodingSelect("tt-from", "tcvn3");
  const to: HTMLSelectElement = encodingSelect("tt-to", "unicode");
  tools.append(
    group(
      "Bảng mã",
      from,
      el("span", "of-unit", "→"),
      to,
      button("Đổi", "btn btn-primary of-small", () => void runText({ kind: "convert", from: from.value, to: to.value })),
      button("Tự nhận → Unicode", "btn btn-outline of-small", () => void runText({ kind: "auto_to_unicode" })),
    ),
  );
  tools.append(group("Chữ hoa/thường", ...CASE_MODES.map(([mode, label]) => button(label, "btn btn-outline of-small", () => void runText({ kind: "case", mode })))));
  const currency: HTMLInputElement = el("input");
  currency.type = "checkbox";
  currency.checked = true;
  const chan: HTMLInputElement = el("input");
  chan.type = "checkbox";
  chan.checked = false;
  const lblCurrency: HTMLLabelElement = el("label", "of-check");
  lblCurrency.append(currency, el("span", "", "thêm “đồng”"));
  const lblChan: HTMLLabelElement = el("label", "of-check");
  lblChan.append(chan, el("span", "", "thêm “chẵn”"));
  tools.append(
    group(
      "Số và ngày",
      button("Đọc số thành chữ", "btn btn-outline of-small", () => void runText({ kind: "number_to_words", currency: currency.checked, chan: chan.checked })),
      lblCurrency,
      lblChan,
      button("Ngày tháng năm", "btn btn-outline of-small", () => void runText({ kind: "date_text" })),
    ),
  );
  tools.append(
    group(
      "Họ tên và làm sạch",
      button("Tách Họ | Đệm | Tên", "btn btn-outline of-small", () => void runText({ kind: "split_names" })),
      button("Sắp xếp tên A→Z", "btn btn-outline of-small", () => void runText({ kind: "sort_names", descending: false })),
      button("Z→A", "btn btn-outline of-small", () => void runText({ kind: "sort_names", descending: true })),
      button("Bỏ dấu", "btn btn-outline of-small", () => void runText({ kind: "remove_diacritics" })),
      button("Xoá khoảng trắng thừa", "btn btn-outline of-small", () => void runText({ kind: "clean_spaces" })),
    ),
  );
  card.append(tools);
  const footer: HTMLDivElement = el("div", "of-actions");
  footer.append(
    button("📋 Sao chép kết quả", "btn btn-outline", () => {
      void navigator.clipboard.writeText(textOutput).then(
        () => showBanner("info", "Đã sao chép kết quả."),
        (error: unknown) => showBanner("error", `Không sao chép được: ${describeError(error)}`),
      );
    }),
    button("⬅ Đưa kết quả sang ô nhập", "btn btn-ghost", () => {
      textInput = textOutput;
      render();
    }),
  );
  card.append(footer);
  box.append(card);
  return box;
}

async function runText(tool: Values): Promise<void> {
  try {
    textOutput = await invoke<string>("office_text_tool", { tool, input: textInput });
    banner = null;
  } catch (error: unknown) {
    showBanner("error", describeError(error));
    return;
  }
  render();
}

// ------------------------------------------------------------------ Office & hệ thống

function supported(kind: string): boolean {
  return capabilities?.supported.includes(kind) ?? false;
}

function systemCard(title: string, desc: string, kind: string, body: HTMLElement[], run: () => Values): HTMLElement {
  const card: HTMLDivElement = el("div", "of-card of-sys-card");
  card.append(el("h3", "of-card-title", title), el("p", "of-card-desc", desc));
  card.append(...body);
  const ok: boolean = supported(kind);
  const actions: HTMLDivElement = el("div", "of-actions");
  if (ok) {
    actions.append(button(systemBusy === kind ? "Đang chạy…" : "Chạy", "btn btn-primary of-small", () => void runSystem(kind, run()), systemBusy !== null));
  } else {
    actions.append(el("span", "of-hint", capabilities === null ? "Đang kiểm tra máy…" : "Không dùng được trên hệ điều hành này."));
  }
  card.append(actions);
  return card;
}

function checkbox(label: string, checked: boolean, onChange: (v: boolean) => void): HTMLLabelElement {
  const wrap: HTMLLabelElement = el("label", "of-check");
  const input: HTMLInputElement = el("input");
  input.type = "checkbox";
  input.checked = checked;
  input.addEventListener("change", () => onChange(input.checked));
  wrap.append(input, el("span", "", label));
  return wrap;
}

function renderSystem(): HTMLElement {
  const box: HTMLDivElement = el("div", "of-section");
  const osName: string =
    capabilities === null ? "đang kiểm tra…" : ({ windows: "Windows", macos: "macOS", linux: "Linux" } as Record<string, string>)[capabilities.os] ?? capabilities.os;
  const head: HTMLDivElement = el("div", "of-card");
  head.append(
    el("h2", "of-card-title", "Office & Hệ thống"),
    el(
      "p",
      "of-card-desc",
      `Hệ điều hành: ${osName}${capabilities?.officeDetected === true ? " · đã thấy Microsoft Office" : capabilities === null ? "" : " · chưa thấy Microsoft Office"}. Các việc cấu hình Office trên Windows tương đương bản Tiện ích văn phòng gốc.`,
    ),
  );
  box.append(head);
  const grid: HTMLDivElement = el("div", "of-sys-grid");
  grid.append(
    systemCard("✏️ Font chữ Tiểu học", "Cài 8 font HP001 (4 hàng, 5 hàng, ô ly) và Học Trò cho người dùng hiện tại.", "install_fonts", [], () => ({ kind: "install_fonts" })),
    systemCard("🚀 Cài tiện ích nâng cao", "Chép add-in Tiện ích Word (.dotm) và VnTools Excel (.xlam) vào thư mục khởi động của Office.", "install_addins", [], () => ({ kind: "install_addins" })),
    systemCard("🔓 Bật Macro và VBA", "Bật macro và cấp quyền Trust Access VBA cho Word, Excel, PowerPoint.", "enable_macros", [], () => ({ kind: "enable_macros" })),
    systemCard(
      "⚙ Tuỳ chọn Office",
      "Tắt Protected View, màn hình Start, kiểm tra chính tả.",
      "office_tweaks",
      [
        checkbox("Tắt Protected View", tweaks.disableProtectedView, (v) => (tweaks.disableProtectedView = v)),
        checkbox("Bỏ màn hình Start", tweaks.disableStartScreen, (v) => (tweaks.disableStartScreen = v)),
        checkbox("Tắt kiểm tra chính tả/ngữ pháp", tweaks.disableSpellCheck, (v) => (tweaks.disableSpellCheck = v)),
      ],
      () => ({ kind: "office_tweaks", ...tweaks }),
    ),
    systemCard("📖 Từ điển chính tả tiếng Việt", "Cài từ điển tiếng Việt (≈ 75.000 từ) làm từ điển tự tạo cho Office/LibreOffice.", "install_dictionary", [], () => ({ kind: "install_dictionary" })),
  );
  // Normal.dotm dùng lại biểu mẫu định dạng Word.
  const formatPanel: Panel = SECTIONS[0]!.panels[0]!;
  const normalValues: Values = (panelValues["normal-template"] ??= defaultValues(formatPanel));
  const normalGrid: HTMLDivElement = el("div", "of-grid");
  for (const field of formatPanel.fields.filter((f) => f.key !== "applyToAllText")) {
    normalGrid.append(fieldControl({ ...formatPanel, id: "normal-template" }, field, normalValues));
  }
  grid.append(
    systemCard("📄 Đặt mặc định Normal.dotm", "Mọi văn bản Word mới sẽ dùng font, khổ giấy, lề và giãn dòng này (sao lưu Normal.dotm.bak trước).", "set_normal_template", [normalGrid], () => {
      const task: Values = buildTask(formatPanel, formatPanel.actions[0]!, normalValues);
      delete task["kind"];
      return { kind: "set_normal_template", ...task };
    }),
  );
  // Quản lý add-in.
  const appSelect: HTMLSelectElement = el("select", "of-input");
  for (const [v, t] of [
    ["word", "Word"],
    ["excel", "Excel"],
  ] as const) {
    const o: HTMLOptionElement = el("option", "", t);
    o.value = v;
    appSelect.append(o);
  }
  appSelect.value = addinApp;
  appSelect.addEventListener("change", () => {
    addinApp = appSelect.value === "excel" ? "excel" : "word";
    addinItems = [];
    render();
  });
  const addinList: HTMLUListElement = el("ul", "of-result-list");
  for (const item of addinItems) {
    const row: HTMLLIElement = el("li", "of-result");
    const text: HTMLDivElement = el("div", "of-result-text");
    text.append(el("span", "of-result-name", item.name), el("span", "of-result-msg", `${item.status}${item.path !== null ? ` · ${item.path}` : ""}`));
    row.append(text, button("🗑 Xoá/Tắt", "btn btn-ghost of-small", () => void runSystem("remove_addin", { kind: "remove_addin", app: addinApp, name: item.name }, true)));
    addinList.append(row);
  }
  const addinCard: HTMLDivElement = el("div", "of-card of-sys-card of-wide");
  addinCard.append(el("h3", "of-card-title", "📋 Quản lý Add-in"), el("p", "of-card-desc", "Xem, thêm, gỡ add-in của Word/Excel."));
  const addinRow: HTMLDivElement = el("div", "of-row-gap");
  const canAddins: boolean = supported("list_addins");
  addinRow.append(
    appSelect,
    button("🔄 Tải danh sách", "btn btn-outline of-small", () => void loadAddins(), !canAddins || systemBusy !== null),
    button("➕ Thêm Add-in", "btn btn-outline of-small", () => void addAddin(), !supported("add_addin") || systemBusy !== null),
  );
  addinCard.append(addinRow, addinList);
  if (!canAddins && capabilities !== null) addinCard.append(el("p", "of-hint", "Không dùng được trên máy này."));
  grid.append(addinCard);
  // Dọn virus macro.
  const folderList: HTMLUListElement = el("ul", "of-chips");
  for (const folder of cleanFolders) {
    const chip: HTMLLIElement = el("li", "of-chip");
    chip.append(el("span", "", `🗂 ${baseName(folder)}`));
    chip.append(
      button("✕", "of-chip-x", () => {
        cleanFolders = cleanFolders.filter((f) => f !== folder);
        render();
      }),
    );
    folderList.append(chip);
  }
  grid.append(
    systemCard(
      "🛡️ Dọn virus macro Office",
      "Quét thư mục khởi động của Office và các thư mục bạn chọn; file lạ có macro bị cách ly, file nhiễm được gỡ macro ra bản sạch.",
      "clean_macro_viruses",
      [folderList, button("🗂 Thêm thư mục quét", "btn btn-outline of-small", () => void pickCleanFolder())],
      () => ({ kind: "clean_macro_viruses", folders: cleanFolders }),
    ),
  );
  box.append(grid);
  if (systemLog !== null) {
    const log: HTMLDivElement = el("div", "of-results");
    log.append(el("strong", "", systemLog.message));
    const list: HTMLUListElement = el("ul", "of-result-list");
    for (const item of systemLog.items) {
      const row: HTMLLIElement = el("li", "of-result");
      const text: HTMLDivElement = el("div", "of-result-text");
      text.append(el("span", "of-result-name", item.name), el("span", "of-result-msg", item.status));
      row.append(text);
      if (item.path !== null) {
        const path: string = item.path;
        row.append(button("Mở thư mục", "btn btn-ghost of-small", () => void revealPath(path)));
      }
      list.append(row);
    }
    log.append(list);
    box.append(log);
  }
  return box;
}

async function runSystem(kind: string, action: Values, reloadAddins: boolean = false): Promise<void> {
  systemBusy = kind;
  render();
  try {
    systemLog = await invoke<SystemReport>("office_system", { action });
    banner = null;
  } catch (error: unknown) {
    showBanner("error", describeError(error));
  } finally {
    systemBusy = null;
  }
  if (reloadAddins) {
    await loadAddins();
    return;
  }
  render();
}

async function loadAddins(): Promise<void> {
  try {
    const report: SystemReport = await invoke<SystemReport>("office_system", { action: { kind: "list_addins", app: addinApp } });
    addinItems = report.items;
    if (addinItems.length === 0) showBanner("info", report.message);
  } catch (error: unknown) {
    showBanner("error", describeError(error));
  }
  render();
}

async function addAddin(): Promise<void> {
  const picked: string | string[] | null = await open({
    multiple: false,
    directory: false,
    filters: [{ name: "Add-in", extensions: addinApp === "word" ? ["dotm", "dot", "wll"] : ["xlam", "xla", "xll"] }],
  });
  if (typeof picked === "string") {
    await runSystem("add_addin", { kind: "add_addin", app: addinApp, path: picked }, true);
  }
}

async function pickCleanFolder(): Promise<void> {
  const picked: string | string[] | null = await open({ directory: true, multiple: false });
  if (typeof picked === "string" && !cleanFolders.includes(picked)) {
    cleanFolders.push(picked);
    render();
  }
}

// ------------------------------------------------------------------ chuyển đổi file (Morphix)

function renderConvert(): HTMLElement {
  const box: HTMLDivElement = el("div", "of-section");
  const card: HTMLDivElement = el("div", "of-card");
  card.append(
    el("h2", "of-card-title", "Chuyển đổi file"),
    el(
      "p",
      "of-card-desc",
      "Đổi định dạng, nén, đổi cỡ: ảnh (JPG, PNG, WebP, AVIF, sang PDF), âm thanh/video (MP3, MP4, MKV, WebM...), văn bản (DOCX ↔ Markdown/HTML/TXT, CSV, phụ đề), PDF sang TXT/MD, nén/giải nén ZIP, 7Z, TAR.GZ. Mọi thứ chạy ngay trên máy, không gửi ra ngoài.",
    ),
  );
  const actions: HTMLDivElement = el("div", "of-actions");
  actions.append(
    button("🔄 Mở Khay chuyển đổi", "btn btn-primary", () => {
      void invoke("office_open_khay").catch((error: unknown) => showBanner("error", describeError(error)));
    }),
  );
  card.append(actions);
  card.append(el("p", "of-note", "💡 Cũng có thể bấm chuột phải lên file trong trình quản lý file → Morphix → chọn việc."));
  box.append(card);
  return box;
}

// ------------------------------------------------------------------ chạy việc

async function runAction(panel: Panel, action: Action, values: Values): Promise<void> {
  const task: Values = buildTask(panel, action, values);
  const usable: Target[] = targets.filter((t) => fileMatches(action.task, t.path, t.isDir));
  if (usable.length === 0) {
    showBanner("error", targets.length === 0 ? "Chưa chọn file hoặc thư mục nào." : "Không có file nào hợp với việc này trong danh sách đã chọn.");
    return;
  }
  if (outputMode === "overwrite" && action.readOnly !== true && !window.confirm(`Ghi đè ${usable.length} mục đã chọn? File gốc sẽ bị thay bằng kết quả.`)) {
    return;
  }
  running = true;
  progress = null;
  banner = null;
  render();
  try {
    const reports: FileReport[] = await invoke<FileReport[]>("office_run", {
      request: { task, targets: usable.map((t) => t.path), output: outputMode },
    });
    results = { title: action.label.replace(/^[^\p{L}\p{N}]+/u, ""), reports };
  } catch (error: unknown) {
    showBanner("error", describeError(error));
  } finally {
    running = false;
    progress = null;
  }
  render();
}

async function revealPath(path: string): Promise<void> {
  try {
    await invoke("office_reveal", { path });
  } catch (error: unknown) {
    showBanner("error", describeError(error));
  }
}

async function pickFiles(panel: Panel): Promise<void> {
  const picked: string | string[] | null = await open({
    multiple: true,
    directory: false,
    filters: [{ name: "Tài liệu", extensions: dialogExtensions(panel.family) }],
  });
  if (picked === null) return;
  addTargets(Array.isArray(picked) ? picked : [picked], false);
}

async function pickFolder(): Promise<void> {
  const picked: string | string[] | null = await open({ directory: true, multiple: true });
  if (picked === null) return;
  addTargets(Array.isArray(picked) ? picked : [picked], true);
}

function showBanner(kind: "error" | "info", text: string): void {
  banner = { kind, text };
  render();
}

// ------------------------------------------------------------------ khung

function render(): void {
  const root: HTMLElement | null = document.getElementById("app");
  if (root === null) return;
  const active: Element | null = document.activeElement;
  const focusId: string | null = active instanceof HTMLElement && active.id !== "" ? active.id : null;
  const scroll: number = document.querySelector(".of-main")?.scrollTop ?? 0;

  const shell: HTMLDivElement = el("div", "of-shell");
  const side: HTMLElement = el("nav", "of-side");
  const brand: HTMLDivElement = el("div", "of-brand");
  brand.append(el("strong", "", "Morphix"), el("span", "", "Tiện ích văn phòng"));
  side.append(brand);
  for (const item of NAV) {
    const b: HTMLButtonElement = button(`${item.icon}  ${item.title}`, "of-nav", () => {
      view = item.id;
      banner = null;
      render();
    });
    b.setAttribute("aria-current", String(view === item.id));
    side.append(b);
  }
  side.append(el("p", "of-side-foot", "Xử lý ngay trên máy · không cần cài Microsoft Office cho Word/Excel."));

  const main: HTMLElement = el("main", "of-main");
  if (banner !== null) {
    const b: HTMLDivElement = el("div", banner.kind === "error" ? "banner-error" : "of-banner-info", banner.text);
    b.append(
      button("✕", "of-chip-x", () => {
        banner = null;
        render();
      }),
    );
    main.append(b);
  }
  const section: Section | undefined = SECTIONS.find((s) => s.id === view);
  if (section !== undefined) {
    main.append(renderPanel(section));
  } else if (view === "text") {
    main.append(renderTextTools());
  } else if (view === "system") {
    main.append(renderSystem());
  } else {
    main.append(renderConvert());
  }
  shell.append(side, main);

  const datalist: HTMLDataListElement = el("datalist");
  datalist.id = "of-fonts";
  for (const font of fonts) {
    const o: HTMLOptionElement = el("option");
    o.value = font;
    datalist.append(o);
  }
  shell.append(datalist);
  root.replaceChildren(shell);
  const newMain: Element | null = document.querySelector(".of-main");
  if (newMain !== null) newMain.scrollTop = scroll;
  if (focusId !== null) document.getElementById(focusId)?.focus();
}

async function init(): Promise<void> {
  render();
  void listen<{ done: number; total: number }>("office-progress", (event) => {
    progress = event.payload;
    if (running) render();
  });
  void getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type === "drop") {
      const paths: string[] = event.payload.paths;
      if (view === "system") {
        for (const p of paths) {
          if (looksLikeDir(p) && !cleanFolders.includes(p)) cleanFolders.push(p);
        }
        render();
      } else if (view === "word" || view === "excel" || view === "chung") {
        addTargets(paths, null);
      } else if (view === "text") {
        showBanner("info", "Mục Chữ tiếng Việt nhận chữ dán vào; muốn đổi mã cả file hãy dùng mục Đổi mã - Macro.");
      }
    }
  });
  try {
    capabilities = await invoke<Capabilities>("office_capabilities");
  } catch (error: unknown) {
    showBanner("error", `Không đọc được thông tin hệ thống: ${describeError(error)}`);
  }
  try {
    const installed: string[] = await invoke<string[]>("office_fonts");
    fonts = [...new Set([...COMMON_FONTS, ...installed])];
  } catch {
    // Danh sách font phổ biến vẫn dùng được.
  }
  render();
}

void init();
