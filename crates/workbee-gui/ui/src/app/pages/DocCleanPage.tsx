// Làm sạch ảnh chụp tài liệu: ảnh chụp bằng điện thoại → bản như scan (cắt tờ giấy, nắn thẳng, khử bóng).
// Không cần AI, không cần tải gói: chạy ngay.
import "../design/pages-ai.css";
import type { JSX } from "preact";
import { useEffect } from "preact/hooks";
import { signal } from "@preact/signals";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Icon, PageHead, Panel, Segmented } from "../components/ui";
import { job, runAi } from "../lib/job";
import { hasExtension } from "./docs-logic";
import type { PageMeta } from "./registry";

type Tone = "color" | "gray" | "bw";
type Output = "pdf" | "jpg";

interface CleanReply {
  cropped: number;
  preview: string | null;
}

const OWNER = "doc-clean";
const EXTENSIONS: readonly string[] = ["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"];

const tone = signal<Tone>("color");
const output = signal<Output>("pdf");
const result = signal<CleanReply | null>(null);

const TONE_HINT: Record<Tone, string> = {
  color: "Giữ màu con dấu đỏ, chữ ký mực xanh.",
  gray: "Ảnh xám dịu mắt, tệp nhỏ hơn bản màu.",
  bw: "Chữ đen trên nền trắng tinh, rõ nhất khi in và gửi đi, tệp nhỏ nhất.",
};

function Empty(): JSX.Element {
  return (
    <div class="ai-empty enter-fade">
      <span class="ai-empty__art" aria-hidden="true">
        <Icon name="scanner" />
      </span>
      <p class="t-body">Bản làm sạch của trang đầu hiện ở đây.</p>
      <ol class="ai-empty__steps t-body-sm">
        {["Chọn ảnh chụp giấy tờ (nhiều ảnh = nhiều trang)", "Chọn kiểu: màu, xám hay đen trắng", "Bấm Làm sạch: tự cắt tờ giấy, nắn thẳng, khử bóng"].map((step, i) => (
          <li key={i}>
            <span class="ai-empty__num">{i + 1}</span>
            {step}
          </li>
        ))}
      </ol>
      <p class="ai-empty__note t-body-sm">
        <Icon name="lock" />
        Chạy ngay trên máy, không cần mạng, không cần tải gói AI
      </p>
    </div>
  );
}

export function DocCleanPage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf(OWNER);
  const paths: string[] = files.value.filter((f) => hasExtension(f.path, f.isDir, EXTENSIONS)).map((f) => f.path);
  const busy: boolean = job.value?.running === true;
  const mine: boolean = job.value?.owner === OWNER;
  // Xem trước phải khớp ảnh và tuỳ chọn đang chọn: đổi ảnh thì bỏ bản cũ.
  const key: string = paths.join("\n");
  useEffect(() => {
    result.value = null;
  }, [key]);
  const run = async (): Promise<void> => {
    result.value = null;
    const r = await runAi<CleanReply>(OWNER, "Làm sạch ảnh chụp", "scan_clean", { files: paths, tone: tone.value, output: output.value });
    if (r) result.value = r;
  };
  const r: CleanReply | null = mine ? result.value : null;
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <div class="ai-split">
        <div class="stack">
          <Panel title="Ảnh chụp giấy tờ" description="Đặt tờ giấy trên mặt bàn khác màu, chụp đủ 4 góc. Nhiều ảnh gộp thành một PDF theo thứ tự dưới đây.">
            <FilePicker list={files} extensions={EXTENSIONS} folders={false} orderable title="Kéo thả ảnh chụp vào đây" accepts={(f) => hasExtension(f.path, f.isDir, EXTENSIONS)} />
          </Panel>
          <Panel title="Kiểu bản scan" description={TONE_HINT[tone.value]}>
            <Segmented
              label="Kiểu bản scan"
              value={tone.value}
              options={[
                ["color", "Màu"],
                ["gray", "Xám"],
                ["bw", "Đen trắng"],
              ]}
              onChange={(v) => {
                tone.value = v;
                result.value = null;
              }}
            />
          </Panel>
          <Panel title="Lưu thành" description={output.value === "pdf" ? "Một tệp PDF cạnh ảnh đầu tiên, mỗi ảnh một trang." : "Mỗi ảnh một tệp JPG cạnh ảnh gốc, tên thêm “-scan”."}>
            <Segmented
              label="Lưu thành"
              value={output.value}
              options={[
                ["pdf", "Một tệp PDF"],
                ["jpg", "Từng ảnh JPG"],
              ]}
              onChange={(v) => {
                output.value = v;
                result.value = null;
              }}
            />
          </Panel>
        </div>
        <div class="stack ai-side">
          <Panel title="Xem trước">
            {r?.preview ? (
              <figure class="scan-preview enter-fade">
                <img src={r.preview} alt="Trang đầu sau khi làm sạch" />
                <figcaption class="t-body-sm muted">
                  {r.cropped > 0 ? `Đã tìm thấy và cắt tờ giấy ở ${r.cropped}/${paths.length} ảnh.` : "Ảnh đã sát mép giấy nên chỉ khử bóng, không cắt."}
                </figcaption>
              </figure>
            ) : (
              <Empty />
            )}
          </Panel>
          <JobResults owner={OWNER} />
        </div>
      </div>
      <ActionBar owner={OWNER} note={paths.length === 0 ? "Chọn ảnh chụp giấy tờ." : `${paths.length} ảnh`}>
        <Button variant="filled" icon="scanner" disabled={busy || paths.length === 0} onClick={() => void run()}>
          {paths.length > 1 ? `Làm sạch ${paths.length} ảnh` : "Làm sạch"}
        </Button>
      </ActionBar>
    </div>
  );
}
