// Component giao diện cơ bản theo Material 3 (phong cách Google Workspace).
import type { ComponentChildren, JSX } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { ICONS, type IconName } from "../icons";

// ------------------------------------------------------------------ Icon

export function Icon({ name, class: cls = "", label }: { name: IconName; class?: string; label?: string }): JSX.Element {
  // WHY innerHTML: SVG tĩnh đóng gói cùng app (Material Symbols), không phải dữ liệu người dùng.
  return (
    <span
      class={`icon ${cls}`}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : "true"}
      dangerouslySetInnerHTML={{ __html: ICONS[name] }}
    />
  );
}

// ------------------------------------------------------------------ Gợn sóng

/** Gắn gợn sóng Material vào phần tử khi nhấn. */
export function ripple(event: PointerEvent): void {
  const host: HTMLElement | null = event.currentTarget as HTMLElement | null;
  if (host === null) return;
  if (host.hasAttribute("disabled")) return;
  const rect: DOMRect = host.getBoundingClientRect();
  const size: number = Math.hypot(rect.width, rect.height) * 2;
  const dot: HTMLSpanElement = document.createElement("span");
  dot.className = "ripple";
  dot.style.width = dot.style.height = `${size}px`;
  dot.style.left = `${event.clientX - rect.left - size / 2}px`;
  dot.style.top = `${event.clientY - rect.top - size / 2}px`;
  host.appendChild(dot);
  dot.addEventListener("animationend", () => dot.remove(), { once: true });
}

// ------------------------------------------------------------------ Nút

type ButtonVariant = "filled" | "tonal" | "outlined" | "text";

export function Button(props: {
  variant?: ButtonVariant;
  icon?: IconName;
  children: ComponentChildren;
  onClick?: () => void;
  disabled?: boolean;
  danger?: boolean;
  small?: boolean;
  type?: "button" | "submit";
  title?: string;
}): JSX.Element {
  const variant: ButtonVariant = props.variant ?? "text";
  const cls: string = [
    "btn",
    "interactive",
    `btn--${variant}`,
    props.danger ? "btn--danger" : "",
    props.small ? "btn--sm" : "",
  ].join(" ");
  return (
    <button
      type={props.type ?? "button"}
      class={cls}
      disabled={props.disabled}
      title={props.title}
      onPointerDown={ripple}
      onClick={props.onClick}
    >
      {props.icon && <Icon name={props.icon} />}
      <span>{props.children}</span>
    </button>
  );
}

export function IconButton(props: {
  icon: IconName;
  label: string;
  onClick?: () => void;
  disabled?: boolean;
  small?: boolean;
  active?: boolean;
}): JSX.Element {
  return (
    <button
      type="button"
      class={`icon-btn interactive ${props.small ? "icon-btn--sm" : ""} ${props.active ? "icon-btn--active" : ""}`}
      aria-label={props.label}
      title={props.label}
      disabled={props.disabled}
      onPointerDown={ripple}
      onClick={props.onClick}
    >
      <Icon name={props.icon} />
    </button>
  );
}

// ------------------------------------------------------------------ Trường nhập

let fieldSeq: number = 0;
export function useId(prefix: string = "f"): string {
  const ref = useRef<string>("");
  if (ref.current === "") {
    fieldSeq += 1;
    ref.current = `${prefix}-${fieldSeq}`;
  }
  return ref.current;
}

export function Field(props: { label: string; hint?: string; error?: string; htmlFor?: string; class?: string; children: ComponentChildren }): JSX.Element {
  return (
    <div class={`field ${props.class ?? ""}`}>
      <label class="field__label" for={props.htmlFor}>
        {props.label}
      </label>
      {props.children}
      {props.error ? <span class="field__hint field__hint--error">{props.error}</span> : props.hint ? <span class="field__hint">{props.hint}</span> : null}
    </div>
  );
}

export function TextInput(props: {
  label: string;
  value: string;
  onInput: (v: string) => void;
  placeholder?: string;
  hint?: string;
  type?: "text" | "password";
  list?: string;
  class?: string;
  mono?: boolean;
}): JSX.Element {
  const id: string = useId("txt");
  return (
    <Field label={props.label} hint={props.hint} htmlFor={id} class={props.class}>
      <input
        id={id}
        class="input"
        type={(props.type ?? "text") as "text"}
        value={props.value}
        placeholder={props.placeholder}
        list={props.list}
        spellcheck={false}
        style={props.mono ? { fontFamily: "var(--font-mono)" } : undefined}
        onInput={(e) => props.onInput(e.currentTarget.value)}
      />
    </Field>
  );
}

export function NumberInput(props: {
  label: string;
  value: number;
  onInput: (v: number) => void;
  step?: number;
  min?: number;
  max?: number;
  unit?: string;
  hint?: string;
}): JSX.Element {
  const id: string = useId("num");
  return (
    <Field label={props.label} hint={props.hint} htmlFor={id}>
      <div class="input-affix">
        <input
          id={id}
          class="input input--number"
          type="number"
          value={Number.isFinite(props.value) ? props.value : ""}
          step={props.step ?? 1}
          min={props.min}
          max={props.max}
          onInput={(e) => props.onInput(Number(e.currentTarget.value))}
        />
        {props.unit && <span class="input-affix__unit">{props.unit}</span>}
      </div>
    </Field>
  );
}

export function Select(props: {
  label: string;
  value: string;
  options: readonly (readonly [string, string])[];
  onChange: (v: string) => void;
  hint?: string;
  class?: string;
}): JSX.Element {
  const id: string = useId("sel");
  return (
    <Field label={props.label} hint={props.hint} htmlFor={id} class={props.class}>
      <select id={id} class="select" value={props.value} onChange={(e) => props.onChange(e.currentTarget.value)}>
        {props.options.map(([v, t]) => (
          <option key={v} value={v}>
            {t}
          </option>
        ))}
      </select>
    </Field>
  );
}

export function Switch(props: { checked: boolean; onChange: (v: boolean) => void; label: string; description?: string }): JSX.Element {
  return (
    <label class="switch-row">
      <span class="switch-row__text">
        <span class="t-body" style={{ color: "var(--on-surface)" }}>
          {props.label}
        </span>
        {props.description && <span class="t-body-sm muted">{props.description}</span>}
      </span>
      <span class="switch">
        <input type="checkbox" role="switch" checked={props.checked} onChange={(e) => props.onChange(e.currentTarget.checked)} />
        <span class="switch__track">
          <span class="switch__thumb" />
        </span>
      </span>
    </label>
  );
}

export function Checkbox(props: { checked: boolean; onChange: (v: boolean) => void; label: string }): JSX.Element {
  return (
    <label class="check">
      <input type="checkbox" checked={props.checked} onChange={(e) => props.onChange(e.currentTarget.checked)} />
      <span>{props.label}</span>
    </label>
  );
}

export function Segmented<T extends string>(props: {
  value: T;
  options: readonly (readonly [T, string])[];
  onChange: (v: T) => void;
  label?: string;
}): JSX.Element {
  return (
    <div class="segmented" role="group" aria-label={props.label}>
      {props.options.map(([v, t]) => (
        <button
          key={v}
          type="button"
          class="segmented__item interactive"
          aria-pressed={props.value === v}
          onPointerDown={ripple}
          onClick={() => props.onChange(v)}
        >
          {props.value === v && <Icon name="check" />}
          {t}
        </button>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ Tabs gạch chân có chỉ báo trượt

export function Tabs<T extends string>(props: { value: T; tabs: readonly (readonly [T, string])[]; onChange: (v: T) => void }): JSX.Element {
  const host = useRef<HTMLDivElement>(null);
  const [indicator, setIndicator] = useState<{ left: number; width: number }>({ left: 0, width: 0 });
  useLayoutEffect(() => {
    const el: HTMLElement | null | undefined = host.current?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (el) {
      setIndicator({ left: el.offsetLeft + 12, width: Math.max(el.offsetWidth - 24, 16) });
      el.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
  }, [props.value, props.tabs.length]);
  return (
    <div class="tabs" role="tablist" ref={host}>
      {props.tabs.map(([v, t]) => (
        <button
          key={v}
          type="button"
          role="tab"
          class="tab interactive"
          aria-selected={props.value === v}
          onPointerDown={ripple}
          onClick={() => props.onChange(v)}
        >
          {t}
        </button>
      ))}
      <span class="tabs__indicator" style={{ left: `${indicator.left}px`, width: `${indicator.width}px` }} />
    </div>
  );
}

// ------------------------------------------------------------------ Khối, thông báo, trạng thái

export function Panel(props: { title?: string; description?: string; actions?: ComponentChildren; soft?: boolean; children: ComponentChildren; class?: string }): JSX.Element {
  return (
    <section class={`panel ${props.soft ? "panel--soft" : ""} ${props.class ?? ""}`}>
      {(props.title || props.actions) && (
        <div class="panel__head">
          <div class="panel__title">
            {props.title && <h2 class="t-title">{props.title}</h2>}
            {props.description && <p class="t-body muted">{props.description}</p>}
          </div>
          {props.actions && <div class="row">{props.actions}</div>}
        </div>
      )}
      {props.children}
    </section>
  );
}

type Tone = "info" | "error" | "warning" | "success" | "neutral";
const TONE_ICON: Record<Tone, IconName> = { info: "info", error: "error", warning: "warning", success: "check_circle", neutral: "info" };

export function Notice(props: { tone?: Tone; children: ComponentChildren; onClose?: () => void; action?: ComponentChildren }): JSX.Element {
  const tone: Tone = props.tone ?? "neutral";
  return (
    <div class={`notice ${tone !== "neutral" ? `notice--${tone}` : ""}`} role={tone === "error" ? "alert" : "status"}>
      <Icon name={TONE_ICON[tone]} />
      <div class="notice__body">{props.children}</div>
      {props.action}
      {props.onClose && <IconButton icon="close" label="Đóng" small onClick={props.onClose} />}
    </div>
  );
}

export function ProgressBar({ value }: { value: number | null }): JSX.Element {
  const indeterminate: boolean = value === null;
  return (
    <div
      class={`progress ${indeterminate ? "progress--indeterminate" : ""}`}
      role="progressbar"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={indeterminate ? undefined : Math.round((value ?? 0) * 100)}
    >
      <div class="progress__bar" style={indeterminate ? undefined : { width: `${Math.max(2, (value ?? 0) * 100)}%` }} />
    </div>
  );
}

export function Spinner({ small }: { small?: boolean }): JSX.Element {
  return <span class={`spinner ${small ? "spinner--sm" : ""}`} role="status" aria-label="Đang xử lý" />;
}

export function Skeleton({ rows = 3, kind = "row" }: { rows?: number; kind?: "row" | "line" }): JSX.Element {
  return (
    <div class="stack stack--sm" aria-busy="true">
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} class={`skeleton skeleton--${kind}`} style={{ width: kind === "line" ? `${90 - i * 12}%` : undefined, animationDelay: `${i * 80}ms` }} />
      ))}
    </div>
  );
}

export function EmptyState(props: { icon: IconName; title: string; children?: ComponentChildren }): JSX.Element {
  return (
    <div class="empty">
      <div class="empty__art">
        <Icon name={props.icon} />
      </div>
      <p class="t-title" style={{ color: "var(--on-surface)" }}>
        {props.title}
      </p>
      {props.children && <div class="t-body">{props.children}</div>}
    </div>
  );
}

export function Dialog(props: { open: boolean; title: string; children: ComponentChildren; actions: ComponentChildren; onClose: () => void }): JSX.Element | null {
  useEffect(() => {
    if (!props.open) return;
    const onKey = (e: KeyboardEvent): void => {
      if (e.key === "Escape") props.onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [props.open]);
  if (!props.open) return null;
  return (
    <div class="dialog-scrim" onClick={(e) => e.target === e.currentTarget && props.onClose()}>
      <div class="dialog" role="dialog" aria-modal="true" aria-label={props.title}>
        <h2 class="t-headline" style={{ marginBottom: "16px" }}>
          {props.title}
        </h2>
        <div class="t-body muted">{props.children}</div>
        <div class="dialog__actions">{props.actions}</div>
      </div>
    </div>
  );
}

/** Ô biểu tượng công cụ màu nhạt (kiểu Workspace). */
export function ToolGlyph({ icon, tone, small }: { icon: IconName; tone: string; small?: boolean }): JSX.Element {
  return (
    <span class={`tool-glyph ${small ? "tool-glyph--sm" : ""}`} data-tone={tone}>
      <Icon name={icon} />
    </span>
  );
}

/** Tiêu đề trang. */
export function PageHead(props: { icon: IconName; tone: string; title: string; description: string; actions?: ComponentChildren }): JSX.Element {
  return (
    <header class="page-head">
      <ToolGlyph icon={props.icon} tone={props.tone} />
      <div class="page-head__text">
        <h1 class="t-title-lg">{props.title}</h1>
        <p class="t-body muted">{props.description}</p>
      </div>
      {props.actions && <div class="page-head__actions row">{props.actions}</div>}
    </header>
  );
}
