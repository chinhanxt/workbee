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

// ------------------------------------------------------------------ Tabs gạch chân, tự co theo bề ngang

export type TabItem<T extends string> = readonly [value: T, label: string, icon?: IconName];
type TabMode = "full" | "compact" | "menu";

/**
 * Thanh tab kiểu Google: một hàng, gạch chân trượt dưới mục đang chọn. Không đủ chỗ thì bỏ icon;
 * vẫn không đủ thì gom thành nút chọn mục có menu. Không bao giờ cuộn ngang hay xuống dòng.
 */
export function Tabs<T extends string>(props: { value: T; tabs: readonly TabItem<T>[]; onChange: (v: T) => void }): JSX.Element {
  const host = useRef<HTMLDivElement>(null);
  const [mode, setMode] = useState<TabMode>("full");
  const [width, setWidth] = useState<number>(0);
  const [indicator, setIndicator] = useState<{ left: number; width: number } | null>(null);
  const [open, setOpen] = useState<boolean>(false);
  const hasIcons: boolean = props.tabs.some((t) => t[2] !== undefined);

  // Đo lại từ đầu mỗi khi bề ngang đổi: thử đầy đủ → gọn → menu.
  useLayoutEffect(() => {
    const el: HTMLDivElement | null = host.current;
    if (el === null) return;
    const observer = new ResizeObserver((entries) => {
      const next: number = Math.round(entries[0]?.contentRect.width ?? 0);
      setWidth((prev) => (Math.abs(prev - next) > 1 ? next : prev));
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  useLayoutEffect(() => {
    setMode("full");
  }, [width, props.tabs.length]);
  useLayoutEffect(() => {
    const el: HTMLDivElement | null = host.current;
    if (el === null || mode === "menu") return;
    const row: HTMLElement | null = el.querySelector<HTMLElement>(".tabs__row");
    if (row !== null && row.scrollWidth > el.clientWidth + 1) {
      setMode(mode === "full" && hasIcons ? "compact" : "menu");
      return;
    }
    const active: HTMLElement | null = el.querySelector<HTMLElement>('[aria-selected="true"]');
    if (active) {
      const label: HTMLElement = active.querySelector<HTMLElement>(".tab__inner") ?? active;
      setIndicator({ left: active.offsetLeft + label.offsetLeft, width: label.offsetWidth });
    }
  }, [mode, width, props.value, props.tabs.length]);
  useEffect(() => {
    if (!open) return;
    const close = (e: Event): void => {
      if (!host.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent): void => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const current: TabItem<T> | undefined = props.tabs.find((t) => t[0] === props.value);
  if (mode === "menu") {
    return (
      <div class="tabs tabs--menu" ref={host}>
        <button type="button" class="tab-menu__button interactive" aria-haspopup="listbox" aria-expanded={open} onPointerDown={ripple} onClick={() => setOpen(!open)}>
          {current?.[2] && <Icon name={current[2]} />}
          <span class="tab-menu__label">{current?.[1]}</span>
          <span class="tab-menu__count">
            {props.tabs.findIndex((t) => t[0] === props.value) + 1}/{props.tabs.length}
          </span>
          <Icon name="keyboard_arrow_down" class={open ? "tab-menu__chevron tab-menu__chevron--open" : "tab-menu__chevron"} />
        </button>
        {open && (
          <div class="tab-menu__list" role="listbox">
            {props.tabs.map(([v, t, icon]) => (
              <button
                key={v}
                type="button"
                role="option"
                class="tab-menu__item interactive"
                aria-selected={v === props.value}
                onClick={() => {
                  props.onChange(v);
                  setOpen(false);
                }}
              >
                {icon ? <Icon name={icon} /> : <span class="icon" />}
                <span>{t}</span>
                {v === props.value && <Icon name="check" class="tab-menu__check" />}
              </button>
            ))}
          </div>
        )}
      </div>
    );
  }
  return (
    <div class={`tabs ${mode === "compact" ? "tabs--compact" : ""}`} role="tablist" ref={host}>
      <div class="tabs__row">
        {props.tabs.map(([v, t, icon]) => (
          <button key={v} type="button" role="tab" class="tab interactive" aria-selected={props.value === v} onPointerDown={ripple} onClick={() => props.onChange(v)}>
            <span class="tab__inner">
              {icon && mode === "full" && <Icon name={icon} />}
              {t}
            </span>
          </button>
        ))}
      </div>
      {indicator && <span class="tabs__indicator" style={{ left: `${indicator.left}px`, width: `${indicator.width}px` }} />}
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
