// Ra lệnh bằng lời: "chuyển Word sang PDF rồi gộp, đánh số trang" → AI lập các bước từ công cụ sẵn có,
// người dùng xem từng bước rồi mới bấm chạy. AI không tự đụng vào tệp; chạy là các công cụ thường của Workbee.
import "../design/pages-ai.css";
import type { JSX } from "preact";
import { useEffect } from "preact/hooks";
import { signal } from "@preact/signals";
import { AiGate } from "../components/ai";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Icon, Notice, PageHead, Panel } from "../components/ui";
import type { IconName } from "../icons";
import { job, runAi } from "../lib/job";
import type { PageMeta } from "./registry";

type ActionId =
  | "to_pdf"
  | "images_to_pdf"
  | "scan_to_pdf"
  | "merge_pdf"
  | "split_pdf"
  | "number_pages"
  | "compress_pdf"
  | "watermark"
  | "rotate_pages"
  | "delete_pages"
  | "extract_pages"
  | "ocr"
  | "compress_images"
  | "stack_excel";

interface Step {
  action: ActionId;
  options: Record<string, unknown>;
  label: string;
}

interface Plan {
  steps: Step[];
  files: string[];
  reply: string;
  problems: string[];
}

const OWNER = "ai-command";
const ICON: Record<ActionId, IconName> = {
  to_pdf: "picture_as_pdf",
  images_to_pdf: "photo_library",
  scan_to_pdf: "scanner",
  merge_pdf: "call_merge",
  split_pdf: "call_split",
  number_pages: "numbers",
  compress_pdf: "compress",
  watermark: "branding_watermark",
  rotate_pages: "rotate_right",
  delete_pages: "delete",
  extract_pages: "file_copy",
  ocr: "document_scanner",
  compress_images: "photo_size_select_large",
  stack_excel: "table_rows",
};
const EXAMPLES: readonly string[] = [
  "Chuyển các tệp Word sang PDF rồi gộp thành một tệp",
  "Gộp các PDF, đánh số trang ở góc dưới bên phải",
  "Ảnh chụp giấy tờ thành PDF đen trắng như bản scan",
  "Đóng chữ chìm BẢN NHÁP rồi nén để gửi Zalo",
  "Gộp dữ liệu các tệp Excel thành một bảng",
];

const text = signal<string>("");
const plan = signal<Plan | null>(null);
/** Lệnh + tệp lúc lập kế hoạch: đổi một trong hai thì kế hoạch cũ hết hiệu lực. */
const planKey = signal<string>("");

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function Empty(): JSX.Element {
  return (
    <div class="ai-empty enter-fade">
      <span class="ai-empty__art" aria-hidden="true">
        <Icon name="keyboard_command_key" />
      </span>
      <p class="t-body">Các bước Workbee sẽ làm hiện ở đây để bạn xem trước.</p>
      <ol class="ai-empty__steps t-body-sm">
        {["Chọn tệp hoặc cả thư mục", "Gõ việc cần làm như nói với đồng nghiệp", "Bấm Lập các bước, xem lại rồi bấm Chạy"].map((step, i) => (
          <li key={i}>
            <span class="ai-empty__num">{i + 1}</span>
            {step}
          </li>
        ))}
      </ol>
      <p class="ai-empty__note t-body-sm">
        <Icon name="lock" />
        Chưa bấm Chạy thì chưa đụng vào tệp nào
      </p>
    </div>
  );
}

function PlanView({ p }: { p: Plan }): JSX.Element {
  if (p.steps.length === 0) {
    return (
      <Notice tone="warning">
        {p.reply || "Workbee chưa làm được việc này bằng lệnh."} Thử nói cụ thể hơn, hoặc dùng công cụ tương ứng ở thanh bên trái.
      </Notice>
    );
  }
  const names: string[] = p.files.map(baseName);
  return (
    <div class="stack enter-fade">
      <ol class="cmd-steps">
        {p.steps.map((s, i) => (
          <li key={i} class="cmd-step">
            <span class="cmd-step__num">{i + 1}</span>
            <span class="cmd-step__icon" aria-hidden="true">
              <Icon name={ICON[s.action]} />
            </span>
            <span class="t-body">{s.label}</span>
          </li>
        ))}
      </ol>
      <p class="t-body-sm muted cmd-files">
        <Icon name="folder_open" />
        {p.files.length === 0
          ? "Chưa có tệp hợp với bước đầu."
          : `Áp dụng cho ${p.files.length} tệp: ${names.slice(0, 4).join(", ")}${names.length > 4 ? ` và ${names.length - 4} tệp khác` : ""}.`}
      </p>
      {p.problems.length > 0 && p.reply && <Notice tone="info">{p.reply}</Notice>}
      {p.problems.map((problem, i) => (
        <Notice key={i} tone="error">
          {problem}
        </Notice>
      ))}
      {p.problems.length === 0 && <p class="t-body-sm subtle">Tệp gốc giữ nguyên; tệp trung gian tự dọn, chỉ để lại kết quả cuối cạnh tệp đầu tiên.</p>}
    </div>
  );
}

export function AiCommandPage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf(OWNER);
  const paths: string[] = files.value.map((f) => f.path);
  const busy: boolean = job.value?.running === true;
  const key: string = `${text.value.trim()}\n${paths.join("\n")}`;
  useEffect(() => {
    if (plan.value !== null && planKey.value !== key) plan.value = null;
  }, [key]);
  const p: Plan | null = plan.value;
  const runnable: boolean = p !== null && p.steps.length > 0 && p.problems.length === 0;
  const makePlan = async (): Promise<void> => {
    plan.value = null;
    const r = await runAi<Plan>(OWNER, "Lập các bước", "ai_command_plan", { text: text.value, files: paths });
    if (r) {
      plan.value = r;
      planKey.value = key;
    }
  };
  const run = async (): Promise<void> => {
    if (!p) return;
    await runAi(OWNER, p.steps.length > 1 ? `Chạy ${p.steps.length} bước` : p.steps[0]!.label, "ai_command_run", { steps: p.steps, files: paths });
  };
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="assistant">
        <div class="ai-split">
          <div class="stack">
            <Panel title="Việc cần làm" description="Nói như dặn đồng nghiệp; được nhiều việc nối nhau.">
              <div class="stack">
                <textarea
                  class="textarea cmd-input"
                  rows={3}
                  placeholder="Vd: chuyển các tệp Word này sang PDF, gộp lại, đánh số trang kiểu 1/10 rồi nén để gửi Zalo"
                  value={text.value}
                  onInput={(e) => (text.value = e.currentTarget.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !busy && text.value.trim() !== "") void makePlan();
                  }}
                />
                <div class="cmd-examples">
                  {EXAMPLES.map((ex) => (
                    <button key={ex} type="button" class="chip interactive" onClick={() => (text.value = ex)}>
                      {ex}
                    </button>
                  ))}
                </div>
              </div>
            </Panel>
            <Panel title="Tệp hoặc thư mục" description="Chọn cả thư mục: Workbee tự lấy đúng loại tệp cho bước đầu.">
              <FilePicker list={files} extensions={[]} folders={true} orderable title="Kéo thả tệp hoặc thư mục vào đây" hint="Word, Excel, PowerPoint, PDF, ảnh… hoặc cả thư mục" />
            </Panel>
          </div>
          <div class="stack ai-side">
            <Panel title="Các bước sẽ làm">{p ? <PlanView p={p} /> : <Empty />}</Panel>
            <JobResults owner={OWNER} />
          </div>
        </div>
        <ActionBar owner={OWNER} note={text.value.trim() === "" ? "Gõ việc cần làm." : paths.length === 0 ? "Chọn tệp hoặc thư mục." : runnable ? "Xem lại các bước rồi bấm Chạy." : null}>
          {runnable ? (
            <>
              <Button variant="text" icon="refresh" disabled={busy} onClick={() => void makePlan()}>
                Lập lại
              </Button>
              <Button variant="filled" icon="play_arrow" disabled={busy} onClick={() => void run()}>
                {p!.steps.length > 1 ? `Chạy ${p!.steps.length} bước` : "Chạy"}
              </Button>
            </>
          ) : (
            <Button variant="filled" icon="wand_stars" disabled={busy || text.value.trim() === "" || paths.length === 0} onClick={() => void makePlan()}>
              Lập các bước
            </Button>
          )}
        </ActionBar>
      </AiGate>
    </div>
  );
}
