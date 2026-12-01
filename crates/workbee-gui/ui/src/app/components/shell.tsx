// Khung app: logo, ô tìm công cụ, điều hướng (ngăn kéo / rail / trượt), tờ nội dung.
import { Fragment, type ComponentChildren, type JSX } from "preact";
import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { GROUPS, PAGES, type PageMeta } from "../pages/registry";
import { score } from "../lib/search";
import { applyTheme, navigate, route, theme, type Theme } from "../lib/store";
import { Icon, IconButton, ToolGlyph, ripple } from "./ui";

/** Biểu tượng Workbee: con ong trong ô lục giác tổ ong (vàng Google). */
export function BrandMark(): JSX.Element {
  return (
    <svg class="brand__mark" viewBox="0 0 40 40" aria-hidden="true">
      <path
        fill="#fbbc04"
        d="M17.5 2.9a5 5 0 0 1 5 0l11.6 6.7a5 5 0 0 1 2.5 4.33v13.4a5 5 0 0 1-2.5 4.33L22.5 38.3a5 5 0 0 1-5 0L5.9 31.66a5 5 0 0 1-2.5-4.33v-13.4a5 5 0 0 1 2.5-4.33Z"
      />
      <ellipse cx="15.6" cy="15.4" rx="4.2" ry="3" fill="#fff" transform="rotate(-35 15.6 15.4)" />
      <ellipse cx="23.6" cy="14.2" rx="4.2" ry="3" fill="#fff" transform="rotate(25 23.6 14.2)" />
      <g transform="rotate(-30 20 22.5)">
        <rect x="13" y="18" width="14" height="9" rx="4.5" fill="#202124" />
        <rect x="17.2" y="18" width="2.2" height="9" fill="#fbbc04" />
        <rect x="21.6" y="18" width="2.2" height="9" fill="#fbbc04" />
      </g>
    </svg>
  );
}

function SearchBox({ onNavigate }: { onNavigate: () => void }): JSX.Element {
  const [query, setQuery] = useState<string>("");
  const [open, setOpen] = useState<boolean>(false);
  const [active, setActive] = useState<number>(0);
  const input = useRef<HTMLInputElement>(null);
  const results: PageMeta[] = useMemo(() => {
    if (query.trim() === "") return [];
    return PAGES.map((p) => ({ p, s: score(query, p.title, `${p.description} ${p.keywords}`) }))
      .filter((r) => r.s > 0)
      .sort((a, b) => b.s - a.s)
      .map((r) => r.p)
      .slice(0, 8);
  }, [query]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent): void => {
      const typing: boolean = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement;
      if ((e.key === "k" && (e.ctrlKey || e.metaKey)) || (e.key === "/" && !typing)) {
        e.preventDefault();
        input.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const go = (page: PageMeta | undefined): void => {
    if (!page) return;
    navigate(page.id);
    setQuery("");
    setOpen(false);
    input.current?.blur();
    onNavigate();
  };
  const showMenu: boolean = open && query.trim() !== "";
  return (
    <div class={`search ${showMenu ? "search--open" : ""}`}>
      <div class="search__box">
        <IconButton icon="search" label="Tìm công cụ" onClick={() => input.current?.focus()} />
        <input
          ref={input}
          class="search__input"
          placeholder="Tìm công cụ: trộn thư, sang PDF, đổi mã…"
          value={query}
          aria-label="Tìm công cụ"
          aria-expanded={showMenu}
          onInput={(e) => {
            setQuery(e.currentTarget.value);
            setActive(0);
            setOpen(true);
          }}
          onFocus={() => setOpen(true)}
          onBlur={() => window.setTimeout(() => setOpen(false), 120)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setActive((a) => Math.min(a + 1, results.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(a - 1, 0));
            } else if (e.key === "Enter") {
              go(results[active]);
            } else if (e.key === "Escape") {
              setQuery("");
              input.current?.blur();
            }
          }}
        />
        {query !== "" ? <IconButton icon="close" label="Xoá" small onClick={() => setQuery("")} /> : <span class="search__kbd">Ctrl K</span>}
      </div>
      {showMenu && (
        <div class="search__menu" role="listbox">
          {results.length === 0 ? (
            <p class="t-body muted" style={{ padding: "12px 24px" }}>
              Không có công cụ nào khớp “{query}”.
            </p>
          ) : (
            results.map((p, i) => (
              <button
                key={p.id}
                type="button"
                role="option"
                class="search__item interactive"
                aria-selected={i === active}
                onMouseEnter={() => setActive(i)}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => go(p)}
              >
                <ToolGlyph icon={p.icon} tone={p.tone} small />
                <span style={{ minWidth: 0 }}>
                  <span class="t-label" style={{ display: "block" }}>
                    {p.title}
                  </span>
                  <span class="t-body-sm muted">{p.description}</span>
                </span>
              </button>
            ))
          )}
        </div>
      )}
    </div>
  );
}

const THEME_NEXT: Record<Theme, Theme> = { system: "light", light: "dark", dark: "system" };
const THEME_ICON: Record<Theme, "computer" | "light_mode" | "dark_mode"> = { system: "computer", light: "light_mode", dark: "dark_mode" };
const THEME_LABEL: Record<Theme, string> = { system: "Giao diện: theo hệ thống", light: "Giao diện: sáng", dark: "Giao diện: tối" };

function NavItem({ page, onNavigate }: { page: PageMeta | { id: string; title: string; icon: "home" }; onNavigate: () => void }): JSX.Element {
  const current: boolean = route.value === page.id;
  return (
    <button
      type="button"
      class="nav__item interactive"
      aria-current={current ? "page" : undefined}
      onPointerDown={ripple}
      onClick={() => {
        navigate(page.id);
        onNavigate();
      }}
    >
      <Icon name={page.icon} />
      <span class="nav__label">{page.title}</span>
    </button>
  );
}

export function Shell({ children }: { children: ComponentChildren }): JSX.Element {
  const [drawer, setDrawer] = useState<boolean>(false);
  const closeDrawer = (): void => setDrawer(false);
  const scroller = useRef<HTMLDivElement>(null);
  useEffect(() => {
    scroller.current?.scrollTo({ top: 0 });
  }, [route.value]);
  return (
    <div class="shell">
      <header class="topbar">
        <div class="brand">
          <IconButton icon="menu" label="Mở menu" onClick={() => setDrawer(true)} />
          <BrandMark />
          <a class="brand__name" href="#/home">
            Workbee
          </a>
        </div>
        <SearchBox onNavigate={closeDrawer} />
        <div class="topbar__actions">
          <IconButton icon={THEME_ICON[theme.value]} label={THEME_LABEL[theme.value]} onClick={() => applyTheme(THEME_NEXT[theme.value])} />
          <IconButton icon="settings" label="Cài đặt" onClick={() => navigate("settings")} />
        </div>
      </header>
      {drawer && <div class="nav-scrim" onClick={closeDrawer} />}
      <nav class={`nav ${drawer ? "nav--open" : ""}`} aria-label="Công cụ">
        <NavItem page={{ id: "home", title: "Trang chủ", icon: "home" }} onNavigate={closeDrawer} />
        {GROUPS.map((group) => (
          <Fragment key={group}>
            <div class="nav__group">{group}</div>
            {PAGES.filter((p) => p.group === group && p.id !== "settings").map((p) => (
              <NavItem key={p.id} page={p} onNavigate={closeDrawer} />
            ))}
          </Fragment>
        ))}
        <p class="nav__foot">Mọi thứ chạy ngay trên máy của bạn. Không gửi tệp ra ngoài.</p>
      </nav>
      <main class="sheet">
        <div class="sheet__scroll" ref={scroller}>
          {children}
        </div>
      </main>
    </div>
  );
}
