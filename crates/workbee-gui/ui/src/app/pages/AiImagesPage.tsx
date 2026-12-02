// Ảnh bằng AI: mô tả ảnh/biểu đồ thành đoạn văn cho báo cáo, đặt tên ảnh theo nội dung (có hoàn tác),
// tìm ảnh trong thư mục bằng lời mô tả.
import type { JSX } from "preact";
import { signal } from "@preact/signals";
import { AiGate, AiOutput } from "../components/ai";
import { ActionBar } from "../components/feedback";
import { FileIcon, filesOf, FilePicker } from "../components/files";
import { Button, IconButton, Notice, PageHead, Panel, Segmented, Tabs, TextInput } from "../components/ui";
import type { IconName } from "../icons";
import { baseName, call, errorText, reveal } from "../lib/ipc";
import { job, runAi } from "../lib/job";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

type Mode = "describe" | "name" | "find";
interface Rename {
  from: string;
  to: string;
}
interface Found {
  path: string;
  caption: string;
}

const OWNER = "ai-images";
const EXTENSIONS: readonly string[] = ["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif"];

const MODES: readonly (readonly [Mode, string, IconName])[] = [
  ["describe", "Mô tả ảnh", "image"],
  ["name", "Đặt tên theo nội dung", "drive_file_rename"],
  ["find", "Tìm ảnh bằng mô tả", "manage_search"],
];

const HINT: Record<Mode, string> = {
  describe: "Ảnh hoạt động, ảnh hiện trường, biểu đồ → đoạn văn để chèn vào báo cáo, hoặc câu chú thích, hoặc bảng số liệu của biểu đồ.",
  name: "Ảnh tên IMG_2034.jpg → “Hội nghị tổng kết năm 2026.jpg”. Xem trước rồi mới đổi; đổi xong vẫn hoàn tác được.",
  find: "Chọn thư mục ảnh, gõ thứ cần tìm (“ảnh có băng rôn đại hội”). Lần đầu AI xem từng ảnh; lần sau tìm tức thì.",
};

const mode = signal<Mode>("describe");
const style = signal<string>("report");
const query = signal<string>("");
const plan = signal<Rename[]>([]);
const undo = signal<Rename[]>([]);
const found = signal<Found[] | null>(null);

export function AiImagesPage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf(OWNER);
  const paths: string[] = files.value.map((f) => f.path);
  const busy: boolean = job.value?.running === true;
  const m: Mode = mode.value;
  const ready: boolean = paths.length > 0 && (m !== "find" || query.value.trim() !== "");
  const run = async (): Promise<void> => {
    if (m === "describe") {
      await runAi(OWNER, "Mô tả ảnh", "ai_describe", { files: paths, style: style.value });
    } else if (m === "name") {
      undo.value = [];
      const r = await runAi<{ items: Rename[] }>(OWNER, "Đặt tên theo nội dung", "ai_name_images", { files: paths });
      plan.value = r?.items ?? [];
    } else {
      found.value = null;
      const r = await runAi<{ found: Found[]; looked: number }>(OWNER, "Tìm ảnh", "ai_find_images", { files: paths, query: query.value });
      found.value = r?.found ?? null;
    }
  };
  const apply = async (items: Rename[], isUndo: boolean): Promise<void> => {
    try {
      const r = await call<{ items: Rename[] }>("ai_tool", { name: "ai_rename_apply", args: { items } });
      if (isUndo) {
        undo.value = [];
        plan.value = [];
        files.value = r.items.map((it) => ({ path: it.from, isDir: false }));
        toast(`Đã hoàn tác ${r.items.length} ảnh`);
      } else {
        undo.value = r.items;
        plan.value = [];
        files.value = r.items.map((it) => ({ path: it.from, isDir: false }));
        toast(`Đã đổi tên ${r.items.length} ảnh`, { label: "Hoàn tác", run: () => void apply(r.items, true) });
      }
    } catch (error: unknown) {
      toast(errorText(error));
    }
  };
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="assistant">
        <Tabs
          value={m}
          tabs={MODES}
          onChange={(v) => {
            mode.value = v;
            plan.value = [];
            found.value = null;
          }}
        />
        <p class="t-body muted enter-fade" key={m}>
          {HINT[m]}
        </p>
        <div class="ai-split">
          <div class="stack">
            {m === "find" && (
              <Panel>
                <TextInput label="Cần tìm ảnh gì" value={query.value} placeholder="Ảnh hội nghị có băng rôn đỏ" onInput={(v) => (query.value = v)} />
              </Panel>
            )}
            {m === "describe" && (
              <Panel title="Kiểu mô tả">
                <Segmented
                  label="Kiểu mô tả"
                  value={style.value}
                  options={[
                    ["report", "Đoạn văn báo cáo"],
                    ["caption", "Chú thích ngắn"],
                    ["data", "Số liệu biểu đồ"],
                  ]}
                  onChange={(v) => (style.value = v)}
                />
              </Panel>
            )}
            <Panel title="Ảnh" description={m === "describe" ? "Chọn một hoặc nhiều ảnh." : "Chọn ảnh hoặc cả thư mục ảnh."}>
              <FilePicker list={files} extensions={EXTENSIONS} folders={m !== "describe"} title={m === "describe" ? "Kéo thả ảnh vào đây" : "Kéo thả ảnh hoặc thư mục ảnh vào đây"} />
            </Panel>
          </div>
          <div class="stack ai-side">
            {!(m === "name" && plan.value.length > 0 && !busy) && (
              <AiOutput owner={OWNER} empty="Trợ lý viết ra ở đây khi xem ảnh." saveName="mo-ta-anh" steps={m === "find" ? ["Gõ thứ cần tìm", "Chọn thư mục ảnh", "Bấm Tìm ảnh bằng mô tả"] : ["Chọn ảnh", `Bấm ${MODES.find(([id]) => id === m)?.[1] ?? ""}`]} />
            )}
              {m === "name" && plan.value.length > 0 && !busy && (
                <Panel title={`Tên mới cho ${plan.value.length} ảnh`} description="Kiểm tra rồi bấm Đổi tên. Bỏ dòng nào không muốn đổi.">
                  <ul class="file-list">
                    {plan.value.map((it) => (
                      <li key={it.from} class="file-row" title={it.from}>
                        <FileIcon path={it.to} />
                        <div style={{ minWidth: 0 }}>
                          <div class="file-row__name">{baseName(it.to)}</div>
                          <div class="file-row__meta">từ {baseName(it.from)}</div>
                        </div>
                        <IconButton icon="close" label="Không đổi ảnh này" small onClick={() => (plan.value = plan.value.filter((x) => x !== it))} />
                      </li>
                    ))}
                  </ul>
                </Panel>
              )}
              {m === "name" && undo.value.length > 0 && (
                <Notice tone="success" action={<Button variant="text" small icon="undo" onClick={() => void apply(undo.value, true)}>Hoàn tác</Button>}>
                  Đã đổi tên {undo.value.length} ảnh.
                </Notice>
              )}
              {m === "find" && found.value !== null && !busy && (
                <Panel title={found.value.length > 0 ? `Tìm thấy ${found.value.length} ảnh` : "Không thấy ảnh nào khớp"}>
                  <ul class="file-list">
                    {found.value.map((f) => (
                      <li key={f.path} class="file-row" title={f.path}>
                        <FileIcon path={f.path} />
                        <div style={{ minWidth: 0 }}>
                          <div class="file-row__name">{baseName(f.path)}</div>
                          <div class="file-row__meta">{f.caption}</div>
                        </div>
                        <IconButton icon="folder_open" label="Mở thư mục chứa ảnh" small onClick={() => void reveal(f.path)} />
                      </li>
                    ))}
                  </ul>
                </Panel>
              )}
          </div>
        </div>
        <ActionBar owner={OWNER} note={m === "name" && plan.value.length > 0 && !busy ? "Xem tên mới bên phải, bỏ dòng không muốn đổi." : paths.length === 0 ? "Chọn ảnh." : m === "find" && query.value.trim() === "" ? "Gõ thứ cần tìm." : `${paths.length} mục`}>
          {m === "name" && plan.value.length > 0 && !busy ? (
            <>
              <Button variant="outlined" icon="refresh" onClick={() => void run()}>
                Gợi ý lại
              </Button>
              <Button variant="filled" icon="drive_file_rename" onClick={() => void apply(plan.value, false)}>
                Đổi tên {plan.value.length} ảnh
              </Button>
            </>
          ) : (
            <Button variant="filled" icon="wand_stars" disabled={busy || !ready} onClick={() => void run()}>
              {MODES.find(([id]) => id === m)?.[1]}
            </Button>
          )}
        </ActionBar>
      </AiGate>
    </div>
  );
}
