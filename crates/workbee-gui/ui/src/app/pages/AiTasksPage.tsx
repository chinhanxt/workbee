// Bảng theo dõi việc: chọn công văn, kế hoạch, thông báo → bảng Excel việc cần làm, ai làm, hạn chót, xếp theo hạn.
import type { JSX } from "preact";
import { signal } from "@preact/signals";
import { AiGate, AiOutput } from "../components/ai";
import { ActionBar } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Notice, PageHead, Panel } from "../components/ui";
import { baseName, reveal } from "../lib/ipc";
import { job, runAi } from "../lib/job";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

const OWNER = "ai-tasks";
const EXTENSIONS: readonly string[] = ["docx", "pdf", "txt", "md", "png", "jpg", "jpeg"];

const made = signal<{ output: string; count: number } | null>(null);

export function AiTasksPage({ meta }: { meta: PageMeta }): JSX.Element {
  const docs = filesOf(OWNER);
  const busy: boolean = job.value?.running === true;
  const ready: boolean = docs.value.length > 0;
  const run = async (): Promise<void> => {
    made.value = null;
    const r = await runAi<{ output: string; tasks: unknown[] }>(OWNER, "Lập bảng theo dõi việc", "ai_tasks", { files: docs.value.map((f) => f.path) });
    if (r) {
      made.value = { output: r.output, count: r.tasks.length };
      toast(`Đã lập bảng ${r.tasks.length} việc`, { label: "Mở thư mục", run: () => void reveal(r.output) });
    }
  };
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="assistant">
        <div class="ai-split">
          <div class="stack">
            <Panel title="Văn bản" description="Công văn, kế hoạch, thông báo, biên bản: Word, PDF, ảnh chụp. Chọn được nhiều văn bản một lúc.">
              <FilePicker list={docs} extensions={EXTENSIONS} folders={false} title="Kéo thả văn bản vào đây" />
            </Panel>
          </div>
          <div class="stack ai-side">
            <AiOutput owner={OWNER} empty="Các việc tìm được hiện ở đây." saveName="viec-can-lam" steps={["Chọn các văn bản", "Bấm Lập bảng theo dõi", "Mở tệp Excel cạnh văn bản, cột Tình trạng để đánh dấu đã làm"]} />
            {made.value && !busy && (
              <Notice tone="success" action={<Button variant="text" small icon="folder_open" onClick={() => void reveal(made.value!.output)}>Mở thư mục</Button>}>
                {baseName(made.value.output)}: {made.value.count} việc, xếp theo hạn gần nhất.
              </Notice>
            )}
          </div>
        </div>
        <ActionBar owner={OWNER} note={ready ? `${docs.value.length} văn bản` : "Chọn văn bản."}>
          <Button variant="filled" icon="checklist" disabled={busy || !ready} onClick={() => void run()}>
            Lập bảng theo dõi
          </Button>
        </ActionBar>
      </AiGate>
    </div>
  );
}
