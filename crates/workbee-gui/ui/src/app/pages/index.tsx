// Component của từng trang. Trang chưa có ở đây hiện thông báo đang hoàn thiện.
import type { ComponentType, JSX } from "preact";
import { EmptyState, PageHead } from "../components/ui";
import { ComparePage } from "./ComparePage";
import { HomePage } from "./HomePage";
import { MailMergePage } from "./MailMergePage";
import { Nd30Page } from "./Nd30Page";
import { pageById, type PageMeta } from "./registry";
import { ExcelToolsPage } from "./ExcelToolsPage";
import { SettingsPage } from "./SettingsPage";
import { OcrPage } from "./OcrPage";
import { PdfPage } from "./PdfPage";
import { TidyPage } from "./TidyPage";
import { QrPage } from "./QrPage";
import { ExcelCheckPage } from "./ExcelCheckPage";
import { DocCleanPage } from "./DocCleanPage";
import { IdPhotoPage } from "./IdPhotoPage";
import { AiCommandPage } from "./AiCommandPage";
import { AiCvPage } from "./AiCvPage";
import { RenamePage } from "./RenamePage";
import { SpecPage } from "./SpecPage";
import { TemplatesPage } from "./TemplatesPage";
import { SystemPage } from "./SystemPage";
import { TextPage } from "./TextPage";
import { ConvertPage } from "./ConvertPage";
import { AiAssistantPage } from "./AiAssistantPage";
import { AiMeetingPage } from "./AiMeetingPage";
import { AiScanPage } from "./AiScanPage";
import { AiImagesPage } from "./AiImagesPage";
import { AiTasksPage } from "./AiTasksPage";
import { AiSlidesPage } from "./AiSlidesPage";
import { AiWordPage } from "./AiWordPage";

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
  pdf: PdfPage,
  tidy: TidyPage,
  qr: QrPage,
  "excel-check": ExcelCheckPage,
  "doc-clean": DocCleanPage,
  "id-photo": IdPhotoPage,
  "ai-command": AiCommandPage,
  "ai-cv": AiCvPage,
  ocr: OcrPage,
  compare: ComparePage,
  rename: RenamePage,
  convert: ConvertPage,
  "ai-assistant": AiAssistantPage,
  "ai-scan": AiScanPage,
  "ai-meeting": AiMeetingPage,
  "ai-word": AiWordPage,
  "ai-images": AiImagesPage,
  "ai-tasks": AiTasksPage,
  "ai-slides": AiSlidesPage,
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
