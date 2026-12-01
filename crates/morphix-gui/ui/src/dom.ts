// Tiện ích DOM dùng chung cho cửa sổ văn phòng và các màn hình mở rộng (ui/src/views).
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, className: string = "", text: string = ""): HTMLElementTagNameMap[K] {
  const node: HTMLElementTagNameMap[K] = document.createElement(tag);
  if (className !== "") {
    node.className = className;
  }
  // WHY textContent: tên file là dữ liệu người dùng, không bao giờ được hiểu là HTML.
  node.textContent = text;
  return node;
}

export function button(label: string, className: string, onClick: () => void, disabled: boolean = false): HTMLButtonElement {
  const b: HTMLButtonElement = el("button", className, label);
  b.type = "button";
  b.disabled = disabled;
  b.addEventListener("click", onClick);
  return b;
}

export function describeError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function baseName(path: string): string {
  return path.split(/[\\/]/).filter((p) => p !== "").pop() ?? path;
}

/** Ô chọn có nhãn; trả về phần tử bọc và ô chọn. */
export function labeledSelect(label: string, options: readonly (readonly [string, string])[], value: string, onChange: (v: string) => void): HTMLDivElement {
  const wrap: HTMLDivElement = el("div", "of-field");
  wrap.append(el("span", "of-label", label));
  const select: HTMLSelectElement = el("select", "of-input");
  for (const [v, t] of options) {
    const o: HTMLOptionElement = el("option", "", t);
    o.value = v;
    select.append(o);
  }
  select.value = value;
  select.addEventListener("change", () => onChange(select.value));
  wrap.append(select);
  return wrap;
}

/** Ô nhập chữ/số có nhãn. */
export function labeledInput(label: string, value: string, onInput: (v: string) => void, type: string = "text", placeholder: string = ""): HTMLDivElement {
  const wrap: HTMLDivElement = el("div", "of-field");
  wrap.append(el("span", "of-label", label));
  const input: HTMLInputElement = el("input", type === "number" ? "of-input of-number" : "of-input");
  input.type = type;
  input.value = value;
  input.placeholder = placeholder;
  input.addEventListener("input", () => onInput(input.value));
  wrap.append(input);
  return wrap;
}

export function checkbox(label: string, checked: boolean, onChange: (v: boolean) => void): HTMLLabelElement {
  const wrap: HTMLLabelElement = el("label", "of-check");
  const input: HTMLInputElement = el("input");
  input.type = "checkbox";
  input.checked = checked;
  input.addEventListener("change", () => onChange(input.checked));
  wrap.append(input, el("span", "", label));
  return wrap;
}

/** Hộp chọn file theo đuôi; trả danh sách đường dẫn (rỗng nếu huỷ). */
export async function pickFiles(extensions: readonly string[], multiple: boolean = true, name: string = "Tài liệu"): Promise<string[]> {
  const picked: string | string[] | null = await open({ multiple, directory: false, filters: [{ name, extensions: [...extensions] }] });
  if (picked === null) return [];
  return Array.isArray(picked) ? picked : [picked];
}

export async function pickFolder(): Promise<string | null> {
  const picked: string | string[] | null = await open({ directory: true, multiple: false });
  return typeof picked === "string" ? picked : null;
}

/** Chạy công cụ mở rộng của lõi (`morphix_office::tools::run_tool`). */
export async function tool<T>(name: string, args: unknown): Promise<T> {
  return invoke<T>("office_tool", { name, args });
}
