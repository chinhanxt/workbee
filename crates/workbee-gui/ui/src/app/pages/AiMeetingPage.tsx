// Ghi âm cuộc họp, video → bản chép lời tiếng Việt có mốc thời gian (Word, phụ đề, TXT) và biên bản họp NĐ30.
import type { JSX } from "preact";
import { signal } from "@preact/signals";
import { AiGate, AiOutput, hasNeed, useAiStatus } from "../components/ai";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Checkbox, Field, Notice, PageHead, Panel, Switch } from "../components/ui";
import { installPack, suggestedAssistant } from "../lib/ai";
import { job, runAi } from "../lib/job";
import type { PageMeta } from "./registry";

const OWNER = "ai-meeting";
const EXTENSIONS: readonly string[] = ["mp3", "m4a", "wav", "aac", "ogg", "opus", "flac", "wma", "amr", "mp4", "mkv", "mov", "avi", "webm", "3gp"];

const word = signal<boolean>(true);
const srt = signal<boolean>(false);
const txt = signal<boolean>(false);
const minutes = signal<boolean>(true);
const punctuate = signal<boolean>(true);
const meeting = signal<string>("");

export function AiMeetingPage({ meta }: { meta: PageMeta }): JSX.Element {
  const status = useAiStatus();
  const files = filesOf(OWNER);
  const paths: string[] = files.value.map((f) => f.path);
  const busy: boolean = job.value?.running === true;
  const assistant: boolean = hasNeed(status, "assistant");
  const outputs: string[] = [...(word.value ? ["docx"] : []), ...(srt.value ? ["srt"] : []), ...(txt.value ? ["txt"] : [])];
  const wantMinutes: boolean = minutes.value && assistant;
  const ready: boolean = paths.length > 0 && (outputs.length > 0 || wantMinutes);
  const suggested = status ? suggestedAssistant(status) : undefined;
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="listener">
        <div class="ai-split">
          <div class="stack">
            <Panel title="Ghi âm hoặc video" description="Ghi âm điện thoại, máy ghi âm, video họp trực tuyến đều được.">
              <FilePicker list={files} extensions={EXTENSIONS} folders={false} title="Kéo thả tệp ghi âm, video vào đây" hint="Ghi âm hoặc video, các định dạng phổ biến đều được" />
            </Panel>
            <Panel title="Muốn nhận" description="Tệp kết quả lưu cạnh tệp ghi âm.">
              <div class="stack">
                <div class="ai-checks">
                  <Checkbox label="Bản chép lời Word" checked={word.value} onChange={(v) => (word.value = v)} />
                  <Checkbox label="Phụ đề (.srt)" checked={srt.value} onChange={(v) => (srt.value = v)} />
                  <Checkbox label="Chữ thuần (.txt)" checked={txt.value} onChange={(v) => (txt.value = v)} />
                </div>
                <Switch label="Lập biên bản họp" description="Biên bản theo văn phong NĐ30: thành phần, nội dung, kết luận, phân công." checked={minutes.value && assistant} onChange={(v) => (minutes.value = v)} />
                <Switch label="Thêm dấu câu, viết hoa" description="Bản chép lời dễ đọc như văn viết." checked={punctuate.value && assistant} onChange={(v) => (punctuate.value = v)} />
                {!assistant && (
                  <Notice tone="info" action={suggested && <Button variant="text" small icon="download" disabled={busy} onClick={() => void installPack(suggested.id)}>Tải {suggested.name}</Button>}>
                    Lập biên bản và thêm dấu câu cần thêm Gói trợ lý.
                  </Notice>
                )}
                {wantMinutes && (
                  <Field label="Thông tin cuộc họp (không bắt buộc)" hint="Giúp biên bản điền đúng tên cuộc họp, thời gian, chủ trì, thư ký.">
                    <textarea
                      class="textarea"
                      rows={3}
                      placeholder={"Họp giao ban tháng 12, 8h00 ngày 01/12/2026, phòng họp tầng 3\nChủ trì: ông Nguyễn Văn An; Thư ký: chị Lê Thu Hà"}
                      value={meeting.value}
                      onInput={(e) => (meeting.value = e.currentTarget.value)}
                    />
                  </Field>
                )}
              </div>
            </Panel>
          </div>
          <div class="stack ai-side">
            <AiOutput owner={OWNER} empty="Lời nói được chép ra hiện ở đây." saveName="chep-loi" steps={["Chọn tệp ghi âm hoặc video", "Chọn thứ muốn nhận", "Bấm Chép lời"]} />
            <JobResults owner={OWNER} />
          </div>
        </div>
        <ActionBar owner={OWNER} note={paths.length === 0 ? "Chọn tệp ghi âm hoặc video." : "Cuộc họp 1 giờ mất khoảng 10–60 phút tuỳ máy."}>
          <Button
            variant="filled"
            icon="speech_to_text"
            disabled={busy || !ready}
            onClick={() => void runAi(OWNER, wantMinutes ? "Chép lời và lập biên bản" : "Chép lời", "ai_transcribe", { files: paths, outputs, punctuate: punctuate.value && assistant, minutes: wantMinutes, meeting: meeting.value })}
          >
            {wantMinutes ? "Chép lời và lập biên bản" : "Chép lời"}
          </Button>
        </ActionBar>
      </AiGate>
    </div>
  );
}
