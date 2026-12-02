// Sửa lỗi, viết lại trang trọng, dịch nguyên tệp Word mà giữ định dạng; sửa lỗi xuất thêm bản có theo dõi thay đổi.
import type { JSX } from "preact";
import { signal } from "@preact/signals";
import { AiGate, AiOutput } from "../components/ai";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, PageHead, Panel, Segmented } from "../components/ui";
import { Select } from "../components/menu";
import { job, runAi } from "../lib/job";
import type { PageMeta } from "./registry";

type Task = "proofread" | "formal" | "translate";

const OWNER = "ai-word";
const EXTENSIONS: readonly string[] = ["docx"];

const HINT: Record<Task, string> = {
  proofread: "Sửa chính tả, dấu thanh, dấu câu, ngữ pháp từng đoạn. Ra 2 tệp: bản đã sửa và bản có theo dõi thay đổi để bạn chấp nhận/bỏ từng chỗ trong Word.",
  formal: "Viết lại từng đoạn cho trang trọng, đúng văn phong hành chính; giữ nguyên định dạng, bảng, mục lục.",
  translate: "Dịch nguyên tệp Word, giữ định dạng từng đoạn, bảng, đầu/chân trang.",
};

const task = signal<Task>("proofread");
const language = signal<string>("en");

export function AiWordPage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf(OWNER);
  const paths: string[] = files.value.map((f) => f.path);
  const busy: boolean = job.value?.running === true;
  const label: string = task.value === "proofread" ? "Sửa lỗi" : task.value === "formal" ? "Viết lại" : "Dịch";
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="assistant">
        <div class="ai-split">
          <div class="stack">
            <Panel title="Việc cần làm">
              <div class="stack">
                <Segmented
                  label="Việc cần làm"
                  value={task.value}
                  options={[
                    ["proofread", "Sửa lỗi"],
                    ["formal", "Viết lại trang trọng"],
                    ["translate", "Dịch"],
                  ]}
                  onChange={(v) => (task.value = v)}
                />
                <p class="t-body-sm muted enter-fade" key={task.value}>
                  {HINT[task.value]}
                </p>
                {task.value === "translate" && (
                  <Select
                    label="Dịch sang"
                    value={language.value}
                    options={[
                      ["en", "Tiếng Anh"],
                      ["vi", "Tiếng Việt"],
                      ["zh", "Tiếng Trung"],
                      ["ja", "Tiếng Nhật"],
                      ["ko", "Tiếng Hàn"],
                      ["fr", "Tiếng Pháp"],
                    ]}
                    onChange={(v) => (language.value = v)}
                  />
                )}
              </div>
            </Panel>
            <Panel title="Tệp Word" description="Tệp gốc giữ nguyên; kết quả lưu thành tệp mới cạnh tệp gốc.">
              <FilePicker list={files} extensions={EXTENSIONS} folders={false} title="Kéo thả tệp Word vào đây" />
            </Panel>
          </div>
          <div class="stack ai-side">
            <AiOutput owner={OWNER} empty="Các đoạn được sửa hiện ở đây khi trợ lý làm xong từng phần." saveName="doan-da-sua" steps={["Chọn việc cần làm", "Chọn tệp Word", `Bấm ${label}`]} />
            <JobResults owner={OWNER} />
          </div>
        </div>
        <ActionBar owner={OWNER} note={paths.length === 0 ? "Chọn tệp Word." : `${paths.length} tệp`}>
          <Button variant="filled" icon={task.value === "translate" ? "translate" : "spellcheck"} disabled={busy || paths.length === 0} onClick={() => void runAi(OWNER, label, "ai_word", { files: paths, task: task.value, language: language.value })}>
            {label}
          </Button>
        </ActionBar>
      </AiGate>
    </div>
  );
}
