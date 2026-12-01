// Nhận dạng chữ (OCR): ảnh chụp, PDF scan → Word, TXT hoặc PDF tìm kiếm được, bằng Tesseract trên máy.
import "../design/pages-docs.css";
import type { JSX } from "preact";
import { useEffect } from "preact/hooks";
import { signal } from "@preact/signals";
import { InstallButton } from "../components/addons";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Icon, IconButton, Notice, PageHead, Panel, Segmented, Skeleton } from "../components/ui";
import { depsVersion, type DepId } from "../lib/deps";
import { errorText, tool } from "../lib/ipc";
import { job, runTool } from "../lib/job";
import { hasExtension } from "./docs-logic";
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
  if (statusError.value !== null) {
    return (
      <Notice tone="error" action={<Button variant="text" small onClick={check}>Thử lại</Button>}>
        Không kiểm tra được bộ đọc chữ trong ảnh: {statusError.value}
      </Notice>
    );
  }
  if (s === null) {
    return (
      <Panel title="Bộ đọc chữ trên máy">
        <Skeleton rows={3} />
      </Panel>
    );
  }
  // Thứ cần cài: Tesseract, dữ liệu tiếng Việt, bộ dựng ảnh trang PDF.
  const needed: DepId[] = [
    ...(s.tesseract === null ? (["tesseract"] as const) : []),
    ...(!s.vietnamese ? (["tesseract_vie"] as const) : []),
    ...(s.pdfRenderer === null ? (["poppler"] as const) : []),
  ];
  return (
    <Panel
      title="Bộ đọc chữ trên máy"
      description={s.ready ? "Sẵn sàng đọc chữ tiếng Việt." : "Cần cài thêm trước khi đọc chữ."}
      actions={<IconButton icon="refresh" label="Kiểm tra lại" onClick={check} disabled={checking.value} />}
    >
      <div class="stack enter-fade">
        <div class="ocr-checks">
          <StatusItem ok={s.tesseract !== null} label="Bộ đọc chữ trong ảnh" detail={s.tesseract !== null ? "Đã cài" : "Chưa cài"} />
          <StatusItem ok={s.vietnamese} label="Tiếng Việt" detail={s.vietnamese ? "Đã có gói tiếng Việt" : "Chưa có gói tiếng Việt"} />
          <StatusItem ok={s.pdfRenderer !== null} label="Đọc PDF scan" detail={s.pdfRenderer !== null ? "Đã cài" : "Chưa có bộ đọc PDF scan"} />
        </div>
        {needed.length > 0 && <InstallButton ids={needed} label="Cài bộ đọc chữ tiếng Việt" />}
      </div>
    </Panel>
  );
}

export function OcrPage({ meta }: { meta: PageMeta }): JSX.Element {
  useEffect(() => {
    if (status.value === null && !checking.value) check();
  }, []);
  // Vừa cài thêm thành phần: kiểm lại ngay, không bắt người dùng bấm.
  useEffect(() => {
    if (depsVersion.value > 0) check();
  }, [depsVersion.value]);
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
      <ActionBar owner={OWNER} note={!ready ? "Bấm “Cài bộ đọc chữ tiếng Việt” ở trên để bắt đầu." : paths.length === 0 ? "Chọn ảnh hoặc PDF." : `${paths.length} tệp`}>
        <Button variant="filled" icon="document_scanner" disabled={busy || !ready || paths.length === 0} onClick={() => void runTool(OWNER, "Đọc chữ trong ảnh", "ocr_run", { paths, output: output.value })}>
          Đọc chữ
        </Button>
      </ActionBar>
    </div>
  );
}
