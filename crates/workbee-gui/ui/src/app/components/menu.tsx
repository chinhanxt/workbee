// Ô chọn (dropdown) và ô gõ có gợi ý kiểu Material 3: menu nổi trên mọi khung, tự lật lên khi gần đáy,
// điều khiển đủ bằng bàn phím. Thay cho <select>/<datalist> của hệ thống.
import type { JSX } from "preact";
import { createPortal } from "preact/compat";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { fold } from "../lib/search";
import { Field, Icon, useId } from "./ui";

interface Placement {
  left: number;
  width: number;
  top?: number;
  bottom?: number;
  maxHeight: number;
}

const MENU_GAP: number = 4;
const MENU_MAX: number = 320;

/** Vị trí menu theo ô mở nó: ưu tiên bên dưới, thiếu chỗ thì lật lên. */
function place(anchor: HTMLElement): Placement {
  const rect: DOMRect = anchor.getBoundingClientRect();
  const below: number = window.innerHeight - rect.bottom - 12;
  const above: number = rect.top - 12;
  const width: number = Math.max(rect.width, 180);
  const left: number = Math.min(rect.left, window.innerWidth - width - 8);
  if (below >= Math.min(MENU_MAX, 200) || below >= above) {
    return { left, width, top: rect.bottom + MENU_GAP, maxHeight: Math.min(MENU_MAX, below) };
  }
  return { left, width, bottom: window.innerHeight - rect.top + MENU_GAP, maxHeight: Math.min(MENU_MAX, above) };
}

/** Đóng menu khi bấm ra ngoài, cuộn khung ngoài hoặc đổi cỡ cửa sổ. */
function useDismiss(open: boolean, close: () => void, inside: () => (HTMLElement | null)[]): void {
  useEffect(() => {
    if (!open) return;
    const onDown = (e: PointerEvent): void => {
      if (!inside().some((el) => el?.contains(e.target as Node))) close();
    };
    const onScroll = (e: Event): void => {
      if (!inside().some((el) => el?.contains(e.target as Node))) close();
    };
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", close);
    };
  }, [open]);
}

function MenuList(props: {
  id: string;
  placement: Placement;
  options: readonly (readonly [string, string])[];
  selected: string;
  active: number;
  onHover: (index: number) => void;
  onPick: (value: string) => void;
  listRef: { current: HTMLDivElement | null };
  empty?: string;
}): JSX.Element {
  const p: Placement = props.placement;
  useLayoutEffect(() => {
    props.listRef.current?.querySelector<HTMLElement>(`[data-index="${props.active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [props.active]);
  return createPortal(
    <div
      id={props.id}
      ref={props.listRef}
      class={`menu ${p.bottom !== undefined ? "menu--up" : ""}`}
      role="listbox"
      style={{ left: `${p.left}px`, width: `${p.width}px`, top: p.top !== undefined ? `${p.top}px` : undefined, bottom: p.bottom !== undefined ? `${p.bottom}px` : undefined, maxHeight: `${p.maxHeight}px` }}
    >
      {props.options.length === 0 && <div class="menu__empty">{props.empty ?? "Không có lựa chọn"}</div>}
      {props.options.map(([value, label], index) => (
        <div
          key={value}
          data-index={index}
          role="option"
          aria-selected={value === props.selected}
          class={`menu__item ${index === props.active ? "menu__item--active" : ""}`}
          onPointerEnter={() => props.onHover(index)}
          onPointerDown={(e) => e.preventDefault()}
          onClick={() => props.onPick(value)}
        >
          <span class="menu__label">{label}</span>
          {value === props.selected && <Icon name="check" class="menu__check" />}
        </div>
      ))}
    </div>,
    document.body,
  );
}

/** Ô chọn một giá trị trong danh sách cố định. */
export function Select(props: {
  label: string;
  value: string;
  options: readonly (readonly [string, string])[];
  onChange: (v: string) => void;
  hint?: string;
  class?: string;
}): JSX.Element {
  const id: string = useId("sel");
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState<boolean>(false);
  const [placement, setPlacement] = useState<Placement | null>(null);
  const selectedIndex: number = Math.max(0, props.options.findIndex(([v]) => v === props.value));
  const [active, setActive] = useState<number>(selectedIndex);
  const typed = useRef<{ text: string; at: number }>({ text: "", at: 0 });
  const current: string = props.options.find(([v]) => v === props.value)?.[1] ?? props.value;

  const show = (): void => {
    if (button.current === null) return;
    setPlacement(place(button.current));
    setActive(selectedIndex);
    setOpen(true);
  };
  const hide = (): void => setOpen(false);
  const pick = (value: string): void => {
    hide();
    if (value !== props.value) props.onChange(value);
    button.current?.focus();
  };
  useDismiss(open, hide, () => [button.current, list.current]);

  const onKey = (e: KeyboardEvent): void => {
    const last: number = props.options.length - 1;
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) {
        e.preventDefault();
        show();
      }
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((a) => Math.min(a + 1, last));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((a) => Math.max(a - 1, 0));
    } else if (e.key === "Home") {
      e.preventDefault();
      setActive(0);
    } else if (e.key === "End") {
      e.preventDefault();
      setActive(last);
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      const option = props.options[active];
      if (option) pick(option[0]);
    } else if (e.key === "Escape" || e.key === "Tab") {
      hide();
    } else if (e.key.length === 1) {
      // Gõ chữ để nhảy tới mục (không dấu cũng được).
      const now: number = Date.now();
      typed.current = { text: (now - typed.current.at < 700 ? typed.current.text : "") + fold(e.key), at: now };
      const found: number = props.options.findIndex(([, label]) => fold(label).startsWith(typed.current.text));
      if (found >= 0) setActive(found);
    }
  };

  return (
    <Field label={props.label} hint={props.hint} htmlFor={id} class={props.class}>
      <button
        ref={button}
        id={id}
        type="button"
        class={`select-field ${open ? "select-field--open" : ""}`}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={`${id}-list`}
        onClick={() => (open ? hide() : show())}
        onKeyDown={onKey}
      >
        <span class="select-field__value">{current}</span>
        <Icon name="keyboard_arrow_down" class="select-field__chevron" />
      </button>
      {open && placement && (
        <MenuList id={`${id}-list`} placement={placement} options={props.options} selected={props.value} active={active} onHover={setActive} onPick={pick} listRef={list} />
      )}
    </Field>
  );
}

/** Ô gõ tự do có gợi ý lọc theo chữ đang gõ (font chữ...). */
export function Combobox(props: { label: string; value: string; suggestions: readonly string[]; onInput: (v: string) => void; placeholder?: string; hint?: string }): JSX.Element {
  const id: string = useId("cbx");
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState<boolean>(false);
  const [filter, setFilter] = useState<string>("");
  const [placement, setPlacement] = useState<Placement | null>(null);
  const [active, setActive] = useState<number>(0);
  const options: (readonly [string, string])[] = useMemo(() => {
    const q: string = fold(filter.trim());
    if (q === "") return props.suggestions.slice(0, 80).map((s) => [s, s] as const);
    // Xếp hạng: bắt đầu bằng chữ gõ > một từ bắt đầu bằng chữ gõ > chứa chữ gõ.
    const rank = (s: string): number => {
      const f: string = fold(s).replace(/^[.\s]+/, "");
      if (f.startsWith(q)) return 0;
      if (f.split(/[\s\-_.]+/).some((w) => w.startsWith(q))) return 1;
      return f.includes(q) ? 2 : 3;
    };
    return props.suggestions
      .map((s) => ({ s, r: rank(s) }))
      .filter((x) => x.r < 3)
      .sort((a, b) => a.r - b.r || a.s.localeCompare(b.s))
      .slice(0, 80)
      .map((x) => [x.s, x.s] as const);
  }, [filter, props.suggestions]);

  const show = (all: boolean): void => {
    if (input.current === null) return;
    setPlacement(place(input.current));
    if (all) setFilter("");
    setActive(0);
    setOpen(true);
  };
  const hide = (): void => setOpen(false);
  useDismiss(open, hide, () => [input.current, list.current]);
  const pick = (value: string): void => {
    props.onInput(value);
    hide();
  };

  return (
    <Field label={props.label} hint={props.hint} htmlFor={id}>
      <div class={`combo ${open ? "combo--open" : ""}`}>
        <input
          ref={input}
          id={id}
          class="input combo__input"
          role="combobox"
          aria-expanded={open}
          aria-controls={`${id}-list`}
          autocomplete="off"
          spellcheck={false}
          value={props.value}
          placeholder={props.placeholder}
          onFocus={() => show(true)}
          onInput={(e) => {
            props.onInput(e.currentTarget.value);
            setFilter(e.currentTarget.value);
            if (!open) show(false);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              if (!open) show(true);
              else setActive((a) => Math.min(a + 1, options.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(a - 1, 0));
            } else if (e.key === "Enter" && open && options[active]) {
              e.preventDefault();
              pick(options[active]![0]);
            } else if (e.key === "Escape" || e.key === "Tab") {
              hide();
            }
          }}
        />
        <button type="button" class="combo__toggle" tabIndex={-1} aria-label="Mở danh sách" onPointerDown={(e) => e.preventDefault()} onClick={() => (open ? hide() : (input.current?.focus(), show(true)))}>
          <Icon name="keyboard_arrow_down" class="select-field__chevron" />
        </button>
      </div>
      {open && placement && (
        <MenuList id={`${id}-list`} placement={placement} options={options} selected={props.value} active={active} onHover={setActive} onPick={pick} listRef={list} empty="Không có font khớp — vẫn dùng được tên đã gõ" />
      )}
    </Field>
  );
}
