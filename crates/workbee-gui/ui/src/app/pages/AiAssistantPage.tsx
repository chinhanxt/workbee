// Trợ lý văn bản: dán chữ hoặc chọn tệp (Word, Excel, PDF, ảnh), chọn việc, chữ AI viết hiện ngay bên cạnh.
import type { JSX } from "preact";
import { useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { AiGate, AiOutput } from "../components/ai";
import { ActionBar } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Field, PageHead, Panel, Segmented, Tabs, TextInput } from "../components/ui";
import { Select } from "../components/menu";
import type { IconName } from "../icons";
import { aiText, job, runAi } from "../lib/job";
import { pickSave, reveal } from "../lib/ipc";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

type Task = "summarize" | "ask" | "reply" | "draft" | "rewrite" | "proofread" | "translate" | "explain";

const OWNER = "ai-assistant";
const EXTENSIONS: readonly string[] = ["docx", "xlsx", "pdf", "txt", "md", "csv", "png", "jpg", "jpeg", "webp", "tif", "tiff", "bmp"];

const TASKS: readonly (readonly [Task, string, IconName])[] = [
  ["summarize", "Tóm tắt", "summarize"],
  ["ask", "Hỏi đáp", "forum"],
  ["reply", "Trả lời công văn", "reply"],
  ["draft", "Soạn văn bản", "edit_document"],
  ["rewrite", "Viết lại", "rate_review"],
  ["proofread", "Sửa lỗi", "spellcheck"],
  ["translate", "Dịch", "translate"],
  ["explain", "Giải thích", "quick_reference_all"],
];

const HINT: Record<Task, string> = {
  summarize: "Ý chính, việc cần làm, hạn chót và số liệu quan trọng.",
  ask: "Hỏi bất kỳ điều gì về tài liệu, hoặc chọn cả thư mục tài liệu để hỏi trên cả kho; trả lời kèm câu gốc hoặc tên tệp nguồn.",
  reply: "Đọc công văn đến, viết dự thảo công văn trả lời đúng thể thức NĐ30.",
  draft: "Gõ vài ý chính, trợ lý viết thành tệp Word đúng thể thức NĐ30: quốc hiệu, trích yếu, nội dung, nơi nhận, chữ ký.",
  rewrite: "Viết lại cho trang trọng, ngắn gọn hoặc dễ hiểu hơn.",
  proofread: "Sửa chính tả, dấu thanh, dấu câu, ngữ pháp; giữ nguyên ý.",
  translate: "Dịch sang ngôn ngữ khác, giữ số hiệu, tên riêng, xuống dòng.",
  explain: "Văn bản này yêu cầu gì, ai làm, hạn khi nào — bằng lời dễ hiểu.",
};

const task = signal<Task>("summarize");
const text = signal<string>("");
const question = signal<string>("");
const style = signal<string>("formal");
const language = signal<string>("en");
const finalText = signal<string | null>(null);
const docKind = signal<string>("cong-van");
const agency = signal<string>("");
const signer = signal<string>("");
const position = signal<string>("");

const DOC_KINDS: readonly (readonly [string, string])[] = [
  ["cong-van", "Công văn"],
  ["to-trinh", "Tờ trình"],
  ["bao-cao", "Báo cáo"],
  ["ke-hoach", "Kế hoạch"],
  ["thong-bao", "Thông báo"],
  ["quyet-dinh", "Quyết định"],
  ["bien-ban", "Biên bản"],
];

function sourceNeeded(t: Task): boolean {
  return t !== "draft";
}

export function AiAssistantPage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf(OWNER);
  const [, rerender] = useState<number>(0);
  const busy: boolean = job.value?.running === true;
  const t: Task = task.value;
  const hasSource: boolean = text.value.trim() !== "" || files.value.length > 0;
  const needsQuestion: boolean = t === "ask" || t === "draft";
  const ready: boolean = (!sourceNeeded(t) || hasSource) && (!needsQuestion || question.value.trim() !== "");
  const run = async (): Promise<void> => {
    finalText.value = null;
    if (t === "draft") {
      const kindName: string = DOC_KINDS.find(([id]) => id === docKind.value)?.[1] ?? "Văn bản";
      const outPath: string | null = await pickSave(`${kindName}.docx`, ["docx"], "Word");
      if (outPath === null) return;
      const result = await runAi<{ output: string; paragraphs: number }>(OWNER, `Soạn ${kindName.toLowerCase()}`, "ai_draft", {
        kind: docKind.value,
        points: question.value,
        values: { coQuanBanHanh: agency.value, nguoiKy: signer.value, chucVu: position.value },
        outPath,
      });
      if (result) toast(`Đã tạo ${kindName.toLowerCase()} đúng thể thức`, { label: "Mở thư mục", run: () => void reveal(result.output) });
      return;
    }
    const label: string = TASKS.find(([id]) => id === t)?.[1] ?? "Trợ lý";
    // Hỏi trên thư mục (hoặc nhiều tệp): tìm đoạn liên quan trong cả kho rồi trả lời kèm tên tệp nguồn.
    if (t === "ask" && text.value.trim() === "" && (files.value.some((f) => f.isDir) || files.value.length > 3)) {
      const reply = await runAi<{ text: string }>(OWNER, "Hỏi kho tài liệu", "ai_library", { paths: files.value.map((f) => f.path), question: question.value });
      finalText.value = reply?.text ?? null;
      rerender((n) => n + 1);
      return;
    }
    const result = await runAi<{ text: string }>(OWNER, label, "ai_text", {
      task: t,
      text: text.value,
      files: files.value.map((f) => f.path),
      question: question.value,
      style: style.value,
      language: language.value,
    });
    finalText.value = result?.text ?? (aiText.value.owner === OWNER ? aiText.value.text : null);
    rerender((n) => n + 1);
  };
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="assistant">
        <Tabs
          value={t}
          tabs={TASKS}
          onChange={(v) => {
            task.value = v;
            // Kết quả của việc trước không thuộc việc mới: xoá để khỏi nhầm (trừ khi đang chạy).
            if (job.value?.running !== true) {
              finalText.value = null;
              if (aiText.value.owner === OWNER) aiText.value = { owner: "", text: "" };
            }
          }}
        />
        <p class="t-body muted enter-fade" key={t}>
          {HINT[t]}
        </p>
        <div class="ai-split">
          <div class="stack">
            {(t === "ask" || t === "draft") && (
              <Panel>
                {t === "draft" ? (
                  <Field label="Ý chính cần soạn">
                    <textarea
                      class="textarea"
                      rows={5}
                      placeholder={"Ví dụ:\nPhòng Tài chính đề nghị các phòng nộp dự toán 2027 trước 10/12/2026\nNộp bản giấy và file Excel qua email\nLiên hệ chị Lan 0912 345 678"}
                      value={question.value}
                      onInput={(e) => (question.value = e.currentTarget.value)}
                    />
                  </Field>
                ) : (
                  <TextInput
                    label="Câu hỏi"
                    value={question.value}
                    placeholder="Hạn nộp báo cáo là ngày nào?"
                    onInput={(v) => (question.value = v)}
                  />
                )}
              </Panel>
            )}
            {t !== "draft" && (
              <Panel title="Tài liệu" description="Dán chữ, hoặc chọn tệp Word, Excel, PDF, ảnh chụp.">
              <div class="stack">
                <textarea class="textarea ai-source" placeholder="Dán chữ vào đây…" value={text.value} onInput={(e) => (text.value = e.currentTarget.value)} />
                <FilePicker list={files} extensions={EXTENSIONS} folders={t === "ask"} title={t === "ask" ? "Hoặc kéo thả tệp, cả thư mục tài liệu vào đây" : "Hoặc kéo thả tệp vào đây"} />
              </div>
            </Panel>
            )}
            {(t === "reply" || t === "summarize" || t === "explain") && (
              <Panel>
                <TextInput
                  label={t === "reply" ? "Ý trả lời (không bắt buộc)" : "Lưu ý thêm (không bắt buộc)"}
                  value={question.value}
                  placeholder={t === "reply" ? "Đồng ý, sẽ gửi danh sách trước 15/12" : "Chú ý phần kinh phí"}
                  onInput={(v) => (question.value = v)}
                />
              </Panel>
            )}
            {t === "draft" && (
              <Panel title="Khung văn bản" description="Khung đúng thể thức NĐ30 do Workbee dựng; chỗ để trống sẽ là dấu chấm để điền sau.">
                <div class="form-grid">
                  <Select label="Loại văn bản" value={docKind.value} options={DOC_KINDS} onChange={(v) => (docKind.value = v)} />
                  <TextInput label="Cơ quan ban hành" value={agency.value} placeholder="Phòng Tài chính - Kế hoạch" onInput={(v) => (agency.value = v)} />
                  <TextInput label="Người ký" value={signer.value} placeholder="Nguyễn Văn An" onInput={(v) => (signer.value = v)} />
                  <TextInput label="Chức vụ" value={position.value} placeholder="Trưởng phòng" onInput={(v) => (position.value = v)} />
                </div>
              </Panel>
            )}
            {t === "rewrite" && (
              <Panel>
                <Segmented
                  label="Kiểu viết"
                  value={style.value}
                  options={[
                    ["formal", "Trang trọng"],
                    ["concise", "Ngắn gọn"],
                    ["simple", "Dễ hiểu"],
                    ["friendly", "Thân thiện"],
                  ]}
                  onChange={(v) => (style.value = v)}
                />
              </Panel>
            )}
            {t === "translate" && (
              <Panel>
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
              </Panel>
            )}
          </div>
          <AiOutput owner={OWNER} empty="Kết quả hiện ở đây ngay khi trợ lý bắt đầu viết." steps={t === "draft" ? ["Gõ các ý chính", "Chọn loại văn bản, điền cơ quan nếu muốn", "Bấm Soạn văn bản, chọn nơi lưu"] : t === "ask" ? ["Gõ câu hỏi", "Dán chữ hoặc chọn tệp", "Bấm Hỏi đáp"] : ["Dán chữ hoặc chọn tệp Word, PDF, ảnh", `Bấm ${TASKS.find(([id]) => id === t)?.[1] ?? ""}`]} saveName={TASKS.find(([id]) => id === t)?.[1] ?? "ket-qua"} final={finalText.value} />
        </div>
        <ActionBar owner={OWNER} note={ready ? null : needsQuestion && question.value.trim() === "" ? (t === "ask" ? "Gõ câu hỏi." : "Gõ các ý chính.") : "Dán chữ hoặc chọn tệp."}>
          <Button variant="filled" icon="wand_stars" disabled={busy || !ready} onClick={() => void run()}>
            {TASKS.find(([id]) => id === t)?.[1]}
          </Button>
        </ActionBar>
      </AiGate>
    </div>
  );
}
