// Nhận dạng chữ (OCR): ảnh chụp, PDF scan → Word, TXT hoặc PDF tìm kiếm được, bằng Tesseract trên máy.
import "../design/pages-docs.css";
import type { JSX } from "preact";
import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Icon, IconButton, Notice, PageHead, Panel, Segmented, Skeleton } from "../components/ui";
import { errorText, tool } from "../lib/ipc";
import { job, runTool } from "../lib/job";
import { toast } from "../lib/store";
import { extractCommands, hasExtension } from "./docs-logic";
import type { PageMeta } from "./registry";

interface OcrStatus {
  tesseract: string | null;
  languages: string[];
  vietnamese: boolean;
  pdfRenderer: string | null;
  hint: string;
  ready: boolean;
}

type Output = "docx" | "txt" | "pdf";

const EXTENSIONS: readonly string[] = ["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp", "gif", "pdf"];
const OWNER = "ocr";

const status = signal<OcrStatus | null>(null);
const statusError = signal<string | null>(null);
const checking = signal<boolean>(false);
const output = signal<Output>("docx");

function check(): void {
  checking.value = true;
  statusError.value = null;
  void tool<OcrStatus>("ocr_status", {})
    .then((s) => (status.value = s))
    .catch((error: unknown) => (statusError.value = errorText(error)))
    .finally(() => (checking.value = false));
}

function StatusItem({ ok, label, detail }: { ok: boolean; label: string; detail: string }): JSX.Element {
  return (
    <div class={`ocr-check ${ok ? "ocr-check--ok" : ""}`}>
      <span class="ocr-check__icon">
        <Icon name={ok ? "check_circle" : "error"} />
      </span>
      <span class="stack" style={{ gap: "0" }}>
        <span class="t-label">{label}</span>
        <span class="t-body-sm muted">{detail}</span>
      </span>
    </div>
  );
}

function StatusCard(): JSX.Element {
  const s: OcrStatus | null = status.value;
  const [showHelp, setShowHelp] = useState<boolean>(false);
  if (statusError.value !== null) {
    return (
      <Notice tone="error" action={<Button variant="text" small onClick={check}>Thử lại</Button>}>
        Không kiểm tra được Tesseract: {statusError.value}
      </Notice>
    );
  }
  if (s === null) {
    return (
      <Panel title="Bộ nhận dạng trên máy">
        <Skeleton rows={3} />
      </Panel>
    );
  }
  const { segments, commands } = extractCommands(s.hint);
  const missing: boolean = !s.ready || s.pdfRenderer === null;
  return (
    <Panel
      title="Bộ nhận dạng trên máy"
      description={s.ready ? "Sẵn sàng nhận dạng tiếng Việt." : "Cần cài thêm trước khi nhận dạng."}
      actions={<IconButton icon="refresh" label="Kiểm tra lại" onClick={check} disabled={checking.value} />}
    >
      <div class="stack enter-fade">
        <div class="ocr-checks">
          <StatusItem ok={s.tesseract !== null} label="Tesseract" detail={s.tesseract ?? "Chưa cài"} />
          <StatusItem ok={s.vietnamese} label="Tiếng Việt" detail={s.vietnamese ? "Có dữ liệu vie" : s.tesseract ? "Thiếu gói ngôn ngữ vie" : "—"} />
          <StatusItem ok={s.pdfRenderer !== null} label="Đọc PDF scan" detail={s.pdfRenderer ?? "Chưa có pdftoppm/Ghostscript"} />
        </div>
        {missing && (
          <div class="stack stack--sm">
            {!showHelp ? (
              <Button variant="tonal" icon="terminal" onClick={() => setShowHelp(true)}>
                Hướng dẫn cài
              </Button>
            ) : (
              <div class="panel panel--soft stack stack--sm enter-fade">
                <p class="t-body-sm">
                  {segments.map((seg, i) => (seg.code ? <code key={i}>{seg.text}</code> : <span key={i}>{seg.text}</span>))}
                </p>
                {commands.map((c) => (
                  <div key={c} class="cmd-block">
                    <code>{c}</code>
                    <IconButton icon="content_copy" label="Sao chép lệnh" small onClick={() => void navigator.clipboard.writeText(c).then(() => toast("Đã sao chép lệnh"))} />
                  </div>
                ))}
                <p class="t-body-sm muted">Cài xong bấm Kiểm tra lại, không cần mở lại Workbee.</p>
              </div>
            )}
          </div>
        )}
      </div>
    </Panel>
  );
}

export function OcrPage({ meta }: { meta: PageMeta }): JSX.Element {
  useEffect(() => {
    if (status.value === null && !checking.value) check();
  }, []);
  const files = filesOf("ocr");
  const paths: string[] = files.value.filter((f) => hasExtension(f.path, f.isDir, EXTENSIONS)).map((f) => f.path);
  const busy: boolean = job.value?.running === true;
  const ready: boolean = status.value?.ready === true;
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <StatusCard />
      <Panel title="Ảnh hoặc PDF scan" description="Ảnh chụp thẳng, đủ sáng, chữ rõ cho kết quả tốt nhất; bản scan nên từ 300 DPI.">
        <FilePicker list={files} extensions={EXTENSIONS} title="Kéo thả ảnh hoặc PDF scan vào đây" accepts={(f) => hasExtension(f.path, f.isDir, EXTENSIONS)} />
      </Panel>
      <Panel title="Xuất ra">
        <Segmented
          label="Xuất ra"
          value={output.value}
          options={[
            ["docx", "Word — sửa được ngay"],
            ["txt", "Chữ thuần (.txt)"],
            ["pdf", "PDF tìm kiếm được"],
          ]}
          onChange={(v) => (output.value = v)}
        />
      </Panel>
      <JobResults owner={OWNER} />
      <ActionBar owner={OWNER} note={!ready ? "Cài Tesseract có tiếng Việt để bắt đầu." : paths.length === 0 ? "Chọn ảnh hoặc PDF." : `${paths.length} tệp`}>
        <Button variant="filled" icon="document_scanner" disabled={busy || !ready || paths.length === 0} onClick={() => void runTool(OWNER, "Nhận dạng chữ", "ocr_run", { paths, output: output.value })}>
          Nhận dạng chữ
        </Button>
      </ActionBar>
    </div>
  );
}
