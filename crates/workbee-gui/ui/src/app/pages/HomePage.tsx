// Trang chủ: lời chào ngắn, công cụ dùng gần đây, mọi công cụ theo nhóm.
import type { JSX } from "preact";
import { Icon, ToolGlyph, ripple } from "../components/ui";
import { navigate, recent } from "../lib/store";
import { GROUPS, PAGES, pageById, type PageMeta } from "./registry";
import { SEARCH_SHORTCUT } from "../lib/platform";

function greeting(): string {
  const hour: number = new Date().getHours();
  if (hour < 11) return "Chào buổi sáng";
  if (hour < 14) return "Chào buổi trưa";
  if (hour < 18) return "Chào buổi chiều";
  return "Chào buổi tối";
}

function ToolCard({ page, index }: { page: PageMeta; index: number }): JSX.Element {
  return (
    <button type="button" class="tool-card interactive" style={{ animationDelay: `${Math.min(index, 12) * 30}ms` }} onPointerDown={ripple} onClick={() => navigate(page.id)}>
      <ToolGlyph icon={page.icon} tone={page.tone} />
      <span class="tool-card__text">
        <span class="t-title">{page.title}</span>
        <span class="tool-card__desc">{page.description}</span>
      </span>
    </button>
  );
}

export function HomePage(): JSX.Element {
  const recentPages: PageMeta[] = recent.value.map(pageById).filter((p): p is PageMeta => p !== undefined).slice(0, 4);
  let index: number = 0;
  return (
    <div class="page">
      <div class="home-hero">
        <h1 class="t-display">{greeting()}</h1>
        <p class="t-body muted row">
          Bạn cần xử lý tài liệu gì hôm nay? Gõ
          <span class="search__kbd">{SEARCH_SHORTCUT}</span>
          để tìm nhanh một công cụ.
        </p>
      </div>
      {recentPages.length > 0 && (
        <section class="stack stack--sm">
          <h2 class="section-title row">
            <Icon name="history" /> Dùng gần đây
          </h2>
          <div class="tool-grid">
            {recentPages.map((p) => (
              <ToolCard key={p.id} page={p} index={index++} />
            ))}
          </div>
        </section>
      )}
      {GROUPS.map((group) => (
        <section key={group} class="stack stack--sm">
          <h2 class="section-title">{group}</h2>
          <div class="tool-grid">
            {PAGES.filter((p) => p.group === group).map((p) => (
              <ToolCard key={p.id} page={p} index={index++} />
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
