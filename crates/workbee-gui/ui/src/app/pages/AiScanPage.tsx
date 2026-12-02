// Đọc giấy tờ bằng AI: ảnh chụp, PDF scan → Word giữ bố cục và bảng; ảnh bảng → Excel;
// nhiều hoá đơn → một bảng kê; danh thiếp → danh bạ. Chữ đọc được hiện dần ngay khi AI đọc.
import type { JSX } from "preact";
import { signal } from "@preact/signals";
import { AiGate, AiOutput } from "../components/ai";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Notice, PageHead, Panel, Tabs } from "../components/ui";
import type { IconName } from "../icons";
import { baseName, reveal } from "../lib/ipc";
import { job, runAi } from "../lib/job";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

type Mode = "word" | "excel" | "invoice" | "contact" | "id_card";

const OWNER = "ai-scan";
const EXTENSIONS: readonly string[] = ["png", "jpg", "jpeg", "webp", "tif", "tiff", "bmp", "pdf"];

const MODES: readonly (readonly [Mode, string, IconName])[] = [
  ["word", "Chép thành Word", "description"],
  ["excel", "Bảng thành Excel", "table_chart"],
  ["invoice", "Hoá đơn → bảng kê", "receipt_long"],
  ["contact", "Danh thiếp → danh bạ", "contacts"],
  ["id_card", "CCCD → danh sách", "badge"],
];

const HINT: Record<Mode, string> = {
  word: "Ảnh chụp, bản scan, PDF nhiều trang → Word giữ đề mục, đoạn văn, bảng; sửa được ngay. Đọc tốt cả ảnh chụp nghiêng, mờ.",
  excel: "Ảnh bảng giấy hoặc ảnh chụp màn hình bảng → Excel đúng hàng, đúng cột; số tiền thành số để cộng được.",
  invoice: "Chọn nhiều ảnh hoá đơn, chứng từ → một bảng kê Excel: ký hiệu, số, ngày, MST, tiền hàng, thuế, tổng.",
  contact: "Chọn ảnh danh thiếp → một bảng danh bạ Excel: họ tên, chức vụ, đơn vị, điện thoại, email, địa chỉ.",
  id_card: "Chọn ảnh căn cước công dân → một danh sách Excel: số định danh, họ tên, ngày sinh, giới tính, quê quán, nơi thường trú. Ảnh đọc ngay trên máy, không gửi đi đâu.",
};

const mode = signal<Mode>("word");
const lastOutput = signal<{ path: string; rows: number; failed: string[] } | null>(null);

export function AiScanPage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf(OWNER);
  const paths: string[] = files.value.map((f) => f.path);
  const busy: boolean = job.value?.running === true;
  const m: Mode = mode.value;
  const run = async (): Promise<void> => {
    lastOutput.value = null;
    const label: string = MODES.find(([id]) => id === m)?.[1] ?? "Đọc giấy tờ";
    if (m === "word") {
      await runAi(OWNER, label, "ai_read", { files: paths, output: "docx" });
      return;
    }
    const kind: string = m === "excel" ? "table" : m;
    const result = await runAi<{ output: string; rows: number; failed: string[] }>(OWNER, label, "ai_extract", { files: paths, kind });
    if (result) {
      lastOutput.value = { path: result.output, rows: result.rows, failed: result.failed };
      toast(`Đã tạo ${baseName(result.output)}`, { label: "Mở thư mục", run: () => void reveal(result.output) });
    }
  };
  const out = lastOutput.value;
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="assistant">
        <Tabs value={m} tabs={MODES} onChange={(v) => ((mode.value = v), (lastOutput.value = null))} />
        <p class="t-body muted enter-fade" key={m}>
          {HINT[m]}
        </p>
        <div class="ai-split">
          <div class="stack">
            <Panel title="Ảnh hoặc PDF scan" description="Chụp thẳng, đủ sáng; điện thoại chụp là đủ.">
              <FilePicker list={files} extensions={EXTENSIONS} folders={false} title="Kéo thả ảnh hoặc PDF vào đây" />
            </Panel>
            {out && job.value?.owner === OWNER && !job.value.running && (
              <Notice tone="success" action={<Button variant="text" small icon="folder_open" onClick={() => void reveal(out.path)}>Mở thư mục</Button>}>
                {baseName(out.path)}: {out.rows} dòng.
                {out.failed.length > 0 && ` Chưa đọc được ${out.failed.length} tệp: ${out.failed.join("; ")}`}
              </Notice>
            )}
          </div>
          <div class="stack ai-side">
            <AiOutput owner={OWNER} empty="Chữ AI đọc được hiện ở đây ngay khi bắt đầu." saveName="giay-to" steps={["Chọn ảnh chụp hoặc PDF scan", `Bấm ${MODES.find(([id]) => id === m)?.[1] ?? ""}`, "Mở tệp kết quả cạnh tệp gốc"]} />
            <JobResults owner={OWNER} />
          </div>
        </div>
        <ActionBar owner={OWNER} note={paths.length === 0 ? "Chọn ảnh hoặc PDF." : `${paths.length} tệp`}>
          <Button variant="filled" icon="document_scanner" disabled={busy || paths.length === 0} onClick={() => void run()}>
            {MODES.find(([id]) => id === m)?.[1]}
          </Button>
        </ActionBar>
      </AiGate>
    </div>
  );
}
