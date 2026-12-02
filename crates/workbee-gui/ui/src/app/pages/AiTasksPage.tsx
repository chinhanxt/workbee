// Excel bằng AI: rút việc cần làm từ văn bản thành bảng theo dõi; phân loại một cột Excel theo nhóm.
import type { JSX } from "preact";
import { signal } from "@preact/signals";
import { AiGate, AiOutput } from "../components/ai";
import { ActionBar } from "../components/feedback";
import { filesOf, FilePicker, SingleFile } from "../components/files";
import { Button, Field, Notice, PageHead, Panel, Select, Tabs, TextInput } from "../components/ui";
import type { IconName } from "../icons";
import { baseName, errorText, reveal, tool } from "../lib/ipc";
import { job, runAi } from "../lib/job";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

type Mode = "tasks" | "classify";

const OWNER = "ai-tasks";
const EXTENSIONS: readonly string[] = ["docx", "pdf", "txt", "md", "png", "jpg", "jpeg"];

const MODES: readonly (readonly [Mode, string, IconName])[] = [
  ["tasks", "Bảng theo dõi việc", "checklist"],
  ["classify", "Phân loại cột", "label"],
];

const HINT: Record<Mode, string> = {
  tasks: "Chọn công văn, kế hoạch, thông báo → bảng Excel việc cần làm, ai làm, hạn chót, xếp theo hạn gần nhất.",
  classify: "Cột ghi lộn xộn (\"P. Kế toán\", \"phòng kế toán\", \"KT-TV\"…) → thêm một cột nhóm chuẩn. Tệp gốc giữ nguyên, kết quả lưu tệp mới.",
};

const mode = signal<Mode>("tasks");
const made = signal<{ output: string; count: number } | null>(null);
const sheetFile = signal<string | null>(null);
const column = signal<string>("");
const categories = signal<string>("");
const hint = signal<string>("");
const classified = signal<{ output: string; column: string; rows: number } | null>(null);
/** Cột của sheet đầu: [chữ cột, "C — Đơn vị (vd: P. Kế toán)"]. */
const columnOptions = signal<(readonly [string, string])[]>([]);
const columnError = signal<string | null>(null);

interface InspectReply {
  sheets: { name: string; hidden: boolean; columns: { letter: string; header: string; sample: string[] }[] }[];
}

/** Đọc tiêu đề cột của tệp vừa chọn để người dùng chọn theo tên, không phải nhớ chữ cột. */
async function loadColumns(path: string | null): Promise<void> {
  sheetFile.value = path;
  columnOptions.value = [];
  columnError.value = null;
  column.value = "";
  if (path === null) return;
  try {
    const info = await tool<InspectReply>("xl_inspect", { path, headerRow: 1 });
    const first = info.sheets.find((s) => !s.hidden) ?? info.sheets[0];
    const cols = first?.columns ?? [];
    columnOptions.value = [["", "Chọn cột…"] as const, ...cols.map((c) => [c.letter, `${c.letter} — ${c.header || "(không tiêu đề)"}${c.sample[0] ? ` (vd: ${c.sample[0]})` : ""}`] as const)];
    // WHY không tự đoán: 3 giá trị mẫu không đủ biết cột nào cần phân loại (QA: đoán nhầm cột Họ tên).
    column.value = "";
  } catch (error: unknown) {
    columnError.value = errorText(error);
  }
}

export function AiTasksPage({ meta }: { meta: PageMeta }): JSX.Element {
  const docs = filesOf(OWNER);
  const busy: boolean = job.value?.running === true;
  const m: Mode = mode.value;
  const colOk: boolean = /^[A-Za-z]{1,3}$/.test(column.value.trim());
  const ready: boolean = m === "tasks" ? docs.value.length > 0 : sheetFile.value !== null && colOk;
  const run = async (): Promise<void> => {
    if (m === "tasks") {
      made.value = null;
      const r = await runAi<{ output: string; tasks: unknown[] }>(OWNER, "Lập bảng theo dõi việc", "ai_tasks", { files: docs.value.map((f) => f.path) });
      if (r) {
        made.value = { output: r.output, count: r.tasks.length };
        toast(`Đã lập bảng ${r.tasks.length} việc`, { label: "Mở thư mục", run: () => void reveal(r.output) });
      }
    } else {
      classified.value = null;
      const r = await runAi<{ output: string; column: string; rows: number }>(OWNER, "Phân loại cột", "ai_classify", {
        path: sheetFile.value,
        column: column.value.trim().toUpperCase(),
        categories: categories.value,
        hint: hint.value,
      });
      if (r) {
        classified.value = r;
        toast(`Đã phân loại ${r.rows} dòng`, { label: "Mở thư mục", run: () => void reveal(r.output) });
      }
    }
  };
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="assistant">
        <Tabs value={m} tabs={MODES} onChange={(v) => (mode.value = v)} />
        <p class="t-body muted enter-fade" key={m}>
          {HINT[m]}
        </p>
        <div class="ai-split">
          <div class="stack">
            {m === "tasks" ? (
              <Panel title="Văn bản" description="Công văn, kế hoạch, thông báo, biên bản: Word, PDF, ảnh chụp. Chọn được nhiều văn bản một lúc.">
                <FilePicker list={docs} extensions={EXTENSIONS} folders={false} title="Kéo thả văn bản vào đây" />
              </Panel>
            ) : (
              <>
                <Panel title="Bảng tính">
                  <div class="stack">
                    <SingleFile label="Tệp Excel" value={sheetFile.value} extensions={["xlsx", "xlsm"]} onChange={(p) => void loadColumns(p)} />
                    {columnOptions.value.length > 0 && (
                      <Select label="Cột cần phân loại" value={column.value} options={columnOptions.value} hint="Sheet đầu tiên; dòng 1 là tiêu đề, dữ liệu từ dòng 2." onChange={(v) => (column.value = v)} />
                    )}
                    {columnError.value && <Notice tone="error">Không đọc được tệp: {columnError.value}</Notice>}
                  </div>
                </Panel>
                <Panel title="Các nhóm" description="Gõ các nhóm muốn chia, hoặc để trống để trợ lý tự đặt nhóm.">
                  <div class="stack">
                    <Field label="Nhóm (mỗi dòng một nhóm)">
                      <textarea class="textarea" rows={4} placeholder={"Kế toán\nHành chính\nKỹ thuật"} value={categories.value} onInput={(e) => (categories.value = e.currentTarget.value)} />
                    </Field>
                    <TextInput label="Cách chia (không bắt buộc)" value={hint.value} placeholder="Theo phòng ban" onInput={(v) => (hint.value = v)} />
                  </div>
                </Panel>
              </>
            )}
          </div>
          <div class="stack ai-side">
            <AiOutput
              owner={OWNER}
              empty={m === "tasks" ? "Các việc tìm được hiện ở đây." : "Số dòng của từng nhóm hiện ở đây."}
              saveName={m === "tasks" ? "viec-can-lam" : "phan-loai"}
              steps={m === "tasks" ? ["Chọn các văn bản", "Bấm Lập bảng theo dõi", "Mở tệp Excel cạnh văn bản, cột Tình trạng để đánh dấu đã làm"] : ["Chọn tệp Excel, chọn cột", "Gõ các nhóm hoặc để trống", "Bấm Phân loại, mở tệp mới cạnh tệp gốc"]}
            />
            {m === "tasks" && made.value && !busy && (
              <Notice tone="success" action={<Button variant="text" small icon="folder_open" onClick={() => void reveal(made.value!.output)}>Mở thư mục</Button>}>
                {baseName(made.value.output)}: {made.value.count} việc, xếp theo hạn gần nhất.
              </Notice>
            )}
            {m === "classify" && classified.value && !busy && (
              <Notice tone="success" action={<Button variant="text" small icon="folder_open" onClick={() => void reveal(classified.value!.output)}>Mở thư mục</Button>}>
                {baseName(classified.value.output)}: nhóm ghi ở cột {classified.value.column}, {classified.value.rows} dòng.
              </Notice>
            )}
          </div>
        </div>
        <ActionBar owner={OWNER} note={ready ? null : m === "tasks" ? "Chọn văn bản." : sheetFile.value === null ? "Chọn tệp Excel." : "Chọn cột cần phân loại."}>
          <Button variant="filled" icon={m === "tasks" ? "checklist" : "label"} disabled={busy || !ready} onClick={() => void run()}>
            {m === "tasks" ? "Lập bảng theo dõi" : "Phân loại"}
          </Button>
        </ActionBar>
      </AiGate>
    </div>
  );
}
