// Component của từng trang. Trang chưa có ở đây hiện thông báo đang hoàn thiện.
import type { ComponentType, JSX } from "preact";
import { EmptyState, PageHead } from "../components/ui";
import { HomePage } from "./HomePage";
import { MailMergePage } from "./MailMergePage";
import { Nd30Page } from "./Nd30Page";
import { pageById, type PageMeta } from "./registry";
import { ExcelToolsPage } from "./ExcelToolsPage";
import { SettingsPage } from "./SettingsPage";
import { SpecPage } from "./SpecPage";
import { TemplatesPage } from "./TemplatesPage";
import { SystemPage } from "./SystemPage";
import { TextPage } from "./TextPage";

export type PageComponent = ComponentType<{ meta: PageMeta }>;

export const PAGE_COMPONENTS: Record<string, PageComponent> = {
  word: SpecPage,
  excel: SpecPage,
  encoding: SpecPage,
  text: TextPage,
  "mail-merge": MailMergePage,
  nd30: Nd30Page,
  templates: TemplatesPage,
  "excel-tools": ExcelToolsPage,
  system: SystemPage,
  settings: SettingsPage,
};

function Pending({ meta }: { meta: PageMeta }): JSX.Element {
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <EmptyState icon="hourglass_empty" title="Đang chuyển sang giao diện mới" />
    </div>
  );
}

export function PageView({ id }: { id: string }): JSX.Element {
  if (id === "home") return <HomePage />;
  const meta: PageMeta | undefined = pageById(id);
  if (meta === undefined) return <HomePage />;
  const Component: PageComponent = PAGE_COMPONENTS[id] ?? Pending;
  return <Component key={id} meta={meta} />;
}
