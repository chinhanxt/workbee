// Ảnh thẻ: ảnh chân dung → ảnh thẻ 3×4 / 4×6 / 2×3 nền trắng hoặc xanh, 300 DPI, kèm tờ in 10×15 cm.
// Tách nền và tìm mặt bằng Gói ảnh thẻ (~25 MB) chạy ngay trên máy.
import "../design/pages-ai.css";
import type { JSX } from "preact";
import { useEffect } from "preact/hooks";
import { signal } from "@preact/signals";
import { AiGate } from "../components/ai";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Icon, PageHead, Panel, Segmented, Switch } from "../components/ui";
import { job, runAi } from "../lib/job";
import { hasExtension } from "./docs-logic";
import type { PageMeta } from "./registry";

type Size = "3x4" | "4x6" | "2x3" | "keep";
type Backdrop = "white" | "blue" | "gray";

interface IdReply {
  preview: string | null;
}

const OWNER = "id-photo";
const EXTENSIONS: readonly string[] = ["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"];
const BACKDROPS: readonly (readonly [Backdrop, string, string])[] = [
  ["white", "Trắng", "#ffffff"],
  ["blue", "Xanh", "#408cdc"],
  ["gray", "Xám nhạt", "#dee0e4"],
];

const size = signal<Size>("3x4");
const backdrop = signal<Backdrop>("white");
const sheet = signal<boolean>(true);
const result = signal<IdReply | null>(null);

const SIZE_HINT: Record<Size, string> = {
  "3x4": "Hồ sơ, sơ yếu lý lịch, thẻ nhân viên. 354 × 472 điểm ảnh.",
  "4x6": "Hồ sơ thi, bằng cấp, giấy tờ cần ảnh lớn. 472 × 709 điểm ảnh.",
  "2x3": "Thẻ học sinh, thẻ dự thi. 236 × 354 điểm ảnh.",
  keep: "Giữ nguyên khung ảnh, chỉ đổi màu nền.",
};

const SHEET_HINT: Record<Size, string> = {
  "3x4": "9 ảnh 3×4 trên một tờ, có vạch cắt. Mang ra tiệm in ảnh khổ 10×15.",
  "4x6": "4 ảnh 4×6 trên một tờ, có vạch cắt. Mang ra tiệm in ảnh khổ 10×15.",
  "2x3": "Nhiều ảnh 2×3 trên một tờ, có vạch cắt.",
  keep: "",
};

function Empty(): JSX.Element {
  return (
    <div class="ai-empty enter-fade">
      <span class="ai-empty__art" aria-hidden="true">
        <Icon name="account_box" />
      </span>
      <p class="t-body">Ảnh thẻ đầu tiên hiện ở đây.</p>
      <ol class="ai-empty__steps t-body-sm">
        {["Chọn ảnh chân dung chụp thẳng, thấy rõ mặt và vai", "Chọn cỡ ảnh và màu nền", "Bấm Làm ảnh thẻ: tự xoá nền, căn đầu giữa khung"].map((step, i) => (
          <li key={i}>
            <span class="ai-empty__num">{i + 1}</span>
            {step}
          </li>
        ))}
      </ol>
      <p class="ai-empty__note t-body-sm">
        <Icon name="lock" />
        Chạy ngay trên máy, ảnh không gửi ra ngoài
      </p>
    </div>
  );
}

export function IdPhotoPage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf(OWNER);
  const paths: string[] = files.value.filter((f) => hasExtension(f.path, f.isDir, EXTENSIONS)).map((f) => f.path);
  const busy: boolean = job.value?.running === true;
  const mine: boolean = job.value?.owner === OWNER;
  // Xem trước phải khớp ảnh và tuỳ chọn đang chọn: đổi thì bỏ bản cũ.
  const key: string = paths.join("\n");
  useEffect(() => {
    result.value = null;
  }, [key]);
  const choose = (apply: () => void): void => {
    apply();
    result.value = null;
  };
  const run = async (): Promise<void> => {
    result.value = null;
    const r = await runAi<IdReply>(OWNER, "Làm ảnh thẻ", "id_photo", {
      files: paths,
      size: size.value,
      background: backdrop.value,
      sheet: sheet.value && size.value !== "keep",
    });
    if (r) result.value = r;
  };
  const r: IdReply | null = mine ? result.value : null;
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="photo">
        <div class="ai-split">
          <div class="stack">
            <Panel title="Ảnh chân dung" description="Chụp thẳng mặt, đủ sáng, thấy cả vai. Nền phía sau là gì cũng được.">
              <FilePicker list={files} extensions={EXTENSIONS} folders={false} title="Kéo thả ảnh chân dung vào đây" accepts={(f) => hasExtension(f.path, f.isDir, EXTENSIONS)} />
            </Panel>
            <Panel title="Cỡ ảnh" description={SIZE_HINT[size.value]}>
              <Segmented
                label="Cỡ ảnh"
                value={size.value}
                options={[
                  ["3x4", "3 × 4 cm"],
                  ["4x6", "4 × 6 cm"],
                  ["2x3", "2 × 3 cm"],
                  ["keep", "Chỉ đổi nền"],
                ]}
                onChange={(v) => choose(() => (size.value = v))}
              />
            </Panel>
            <Panel title="Màu nền">
              <div class="swatches" role="radiogroup" aria-label="Màu nền">
                {BACKDROPS.map(([id, label, color]) => (
                  <button
                    key={id}
                    type="button"
                    role="radio"
                    aria-checked={backdrop.value === id}
                    class={`swatch interactive ${backdrop.value === id ? "swatch--on" : ""}`}
                    onClick={() => choose(() => (backdrop.value = id))}
                  >
                    <span class="swatch__chip" style={{ background: color }}>
                      {backdrop.value === id && <Icon name="check" />}
                    </span>
                    <span class="t-label">{label}</span>
                  </button>
                ))}
              </div>
            </Panel>
            {size.value !== "keep" && (
              <Panel title="In ảnh">
                <Switch checked={sheet.value} onChange={(v) => (sheet.value = v)} label="Kèm tờ in 10 × 15 cm" description={SHEET_HINT[size.value]} />
              </Panel>
            )}
          </div>
          <div class="stack ai-side">
            <Panel title="Xem trước">
              {r?.preview ? (
                <figure class="scan-preview id-preview enter-fade">
                  <img src={r.preview} alt="Ảnh thẻ đã làm" />
                  <figcaption class="t-body-sm muted">{size.value === "keep" ? "Đã đổi nền, giữ khung gốc." : `Ảnh ${size.value.replace("x", " × ")} cm, 300 DPI: in ra đúng cỡ.`}</figcaption>
                </figure>
              ) : (
                <Empty />
              )}
            </Panel>
            <JobResults owner={OWNER} />
          </div>
        </div>
        <ActionBar owner={OWNER} note={paths.length === 0 ? "Chọn ảnh chân dung." : `${paths.length} ảnh`}>
          <Button variant="filled" icon="account_box" disabled={busy || paths.length === 0} onClick={() => void run()}>
            {paths.length > 1 ? `Làm ${paths.length} ảnh thẻ` : "Làm ảnh thẻ"}
          </Button>
        </ActionBar>
      </AiGate>
    </div>
  );
}
