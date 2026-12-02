// Trình chiếu bằng AI: tài liệu (Word, PDF, ảnh, chữ dán vào) → tệp PowerPoint có dàn ý gọn, đúng số liệu.
import type { JSX } from "preact";
import { signal } from "@preact/signals";
import { AiGate, AiOutput } from "../components/ai";
import { ActionBar } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, NumberInput, PageHead, Panel, TextInput, Notice } from "../components/ui";
import { baseName, pickSave, reveal } from "../lib/ipc";
import { job, runAi } from "../lib/job";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

const OWNER = "ai-slides";
const EXTENSIONS: readonly string[] = ["docx", "pdf", "txt", "md", "xlsx", "png", "jpg", "jpeg"];

const text = signal<string>("");
const count = signal<number>(8);
const audience = signal<string>("");
const made = signal<{ output: string; slides: number } | null>(null);

export function AiSlidesPage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf(OWNER);
  const busy: boolean = job.value?.running === true;
  const ready: boolean = text.value.trim() !== "" || files.value.length > 0;
  const run = async (): Promise<void> => {
    const first: string = files.value[0] ? baseName(files.value[0].path).replace(/\.[^.]+$/, "") : "trinh-chieu";
    const outPath: string | null = await pickSave(`${first}.pptx`, ["pptx"], "PowerPoint");
    if (outPath === null) return;
    made.value = null;
    const r = await runAi<{ output: string; slides: number }>(OWNER, "Làm bài trình chiếu", "ai_slides", {
      text: text.value,
      files: files.value.map((f) => f.path),
      count: count.value,
      audience: audience.value,
      outPath,
    });
    if (r) {
      made.value = r;
      toast(`Đã tạo ${r.slides} trang trình chiếu`, { label: "Mở thư mục", run: () => void reveal(r.output) });
    }
  };
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="assistant">
        <div class="ai-split">
          <div class="stack">
            <Panel title="Tài liệu" description="Báo cáo, kế hoạch, tài liệu tập huấn: Word, PDF, Excel, ảnh chụp, hoặc dán chữ.">
              <div class="stack">
                <textarea class="textarea ai-source" placeholder="Dán chữ vào đây…" value={text.value} onInput={(e) => (text.value = e.currentTarget.value)} />
                <FilePicker list={files} extensions={EXTENSIONS} folders={false} title="Hoặc kéo thả tài liệu vào đây" />
              </div>
            </Panel>
            <Panel title="Bài trình chiếu">
              <div class="form-grid">
                <NumberInput label="Số trang nội dung" value={count.value} min={3} max={20} step={1} unit="trang" onInput={(v) => (count.value = Math.round(v))} />
                <TextInput label="Trình bày cho ai (không bắt buộc)" value={audience.value} placeholder="Họp giao ban lãnh đạo" onInput={(v) => (audience.value = v)} />
              </div>
            </Panel>
          </div>
          <div class="stack ai-side">
            <AiOutput owner={OWNER} empty="Dàn ý từng trang hiện ở đây." saveName="dan-y-trinh-chieu" steps={["Dán chữ hoặc chọn tài liệu", "Chọn số trang", "Bấm Làm bài trình chiếu, chọn nơi lưu"]} />
            {made.value && !busy && (
              <Notice tone="success" action={<Button variant="text" small icon="folder_open" onClick={() => void reveal(made.value!.output)}>Mở thư mục</Button>}>
                {baseName(made.value.output)}: {made.value.slides} trang (gồm trang bìa). Mở bằng PowerPoint để chỉnh tiếp.
              </Notice>
            )}
          </div>
        </div>
        <ActionBar owner={OWNER} note={ready ? null : "Dán chữ hoặc chọn tài liệu."}>
          <Button variant="filled" icon="wand_stars" disabled={busy || !ready} onClick={() => void run()}>
            Làm bài trình chiếu
          </Button>
        </ActionBar>
      </AiGate>
    </div>
  );
}
