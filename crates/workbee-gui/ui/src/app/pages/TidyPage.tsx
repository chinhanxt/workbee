// Dọn thư mục: xếp tệp vào thư mục con theo loại (hoá đơn điện tử, tài liệu, ảnh, ảnh chụp màn hình…), tách
// tệp trùng, chia theo tháng; xem trước rồi mới dọn, hoàn tác được. Lõi: crates/workbee-office/src/tidy.rs.
import "../design/pages-docs.css";
import "../design/pages-excel.css";
import type { JSX } from "preact";
import { useEffect } from "preact/hooks";
import { signal } from "@preact/signals";
import { ActionBar } from "../components/feedback";
import { SingleFile } from "../components/files";
import { Button, Icon, Notice, PageHead, Panel, Switch } from "../components/ui";
import type { IconName } from "../icons";
import { baseName, errorText, reveal, tool } from "../lib/ipc";
import { job, runTool } from "../lib/job";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

interface Move {
  from: string;
  to: string;
  category: string;
}

interface Plan {
  moves: Move[];
  counts: [string, number][];
  kept: number;
  message: string;
}

const OWNER = "tidy";
const dir = signal<string | null>(null);
const byMonth = signal<boolean>(false);
const duplicates = signal<boolean>(true);
const plan = signal<Plan | null>(null);
const error = signal<string | null>(null);

const ICON: Record<string, IconName> = {
  "Hoá đơn": "receipt_long",
  "Tài liệu": "description",
  "Bảng tính": "table_chart",
  "Trình chiếu": "slideshow",
  Ảnh: "image",
  "Ảnh chụp màn hình": "crop",
  Video: "movie",
  "Âm thanh": "music_note",
  "Tệp nén": "folder_zip",
  "Bộ cài": "extension",
  "Trùng lặp": "file_copy",
};

async function refresh(): Promise<void> {
  error.value = null;
  if (dir.value === null) {
    plan.value = null;
    return;
  }
  try {
    plan.value = await tool<Plan>("tidy_preview", { dir: dir.value, byMonth: byMonth.value, duplicates: duplicates.value });
  } catch (e: unknown) {
    plan.value = null;
    error.value = errorText(e);
  }
}

/** Đường dẫn đích gọn: "Tài liệu/2026-12/a.pdf" (bỏ phần thư mục gốc). */
function shortTarget(to: string, root: string): string {
  return to.startsWith(root) ? to.slice(root.length).replace(/^[\\/]/, "") : to;
}

export function TidyPage({ meta }: { meta: PageMeta }): JSX.Element {
  const busy: boolean = job.value?.running === true;
  useEffect(() => {
    void refresh();
  }, [dir.value, byMonth.value, duplicates.value]);
  const p: Plan | null = plan.value;
  const apply = async (): Promise<void> => {
    const r = await runTool<Plan>(OWNER, "Dọn thư mục", "tidy_apply", { dir: dir.value, byMonth: byMonth.value, duplicates: duplicates.value });
    if (r) {
      toast(r.message, { label: "Mở thư mục", run: () => void reveal(dir.value!) });
      void refresh();
    }
  };
  const undo = async (): Promise<void> => {
    try {
      const r = await tool<{ message: string }>("tidy_undo", {});
      toast(r.message);
      void refresh();
    } catch (e: unknown) {
      toast(errorText(e));
    }
  };
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <Panel title="Thư mục cần dọn" description="Thường là Downloads hoặc Desktop. Chỉ xếp tệp nằm ngay trong thư mục; thư mục con, tệp ẩn, tệp đang tải dở và tệp lạ để nguyên.">
        <div class="stack">
          <SingleFile label="Thư mục" value={dir.value} extensions={[]} folder icon="folder_open" onChange={(v) => (dir.value = v)} />
          <Switch checked={duplicates.value} onChange={(v) => (duplicates.value = v)} label="Tách tệp trùng" description="Tệp giống hệt nội dung (dù khác tên) chuyển vào “Trùng lặp”, giữ bản cũ nhất ở chỗ đúng." />
          <Switch checked={byMonth.value} onChange={(v) => (byMonth.value = v)} label="Chia theo tháng" description="Trong mỗi loại thêm thư mục tháng (2026-12…) theo ngày sửa tệp." />
        </div>
      </Panel>
      {error.value && <Notice tone="error">{error.value}</Notice>}
      {p && dir.value && (
        <div class="stack enter-fade">
          <Notice tone={p.moves.length > 0 ? "info" : "success"}>{p.message}</Notice>
          {p.counts.length > 0 && (
            <div class="tidy-cats">
              {p.counts.map(([cat, n]) => (
                <div key={cat} class="tidy-cat">
                  <span class="tidy-cat__icon">
                    <Icon name={ICON[cat] ?? "folder"} />
                  </span>
                  <span class="t-label">{cat}</span>
                  <span class="tidy-cat__n">{n}</span>
                </div>
              ))}
            </div>
          )}
          {p.moves.length > 0 && (
            <Panel title="Xem trước" description={p.moves.length > 300 ? `Hiện 300/${p.moves.length} tệp đầu.` : "Chưa có gì được chuyển cho tới khi bấm Dọn."}>
              <div class="table-scroll xc-scroll">
                <table class="data-table">
                  <thead>
                    <tr>
                      <th>Tệp</th>
                      <th>Chuyển vào</th>
                    </tr>
                  </thead>
                  <tbody>
                    {p.moves.slice(0, 300).map((m) => (
                      <tr key={m.from}>
                        <td>{baseName(m.from)}</td>
                        <td class="muted">{shortTarget(m.to, dir.value!)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </Panel>
          )}
        </div>
      )}
      <ActionBar owner={OWNER} note={dir.value === null ? "Chọn thư mục." : null}>
        <Button variant="text" icon="undo" disabled={busy} onClick={() => void undo()}>
          Hoàn tác lần dọn trước
        </Button>
        <Button variant="filled" icon="cleaning_services" disabled={busy || !p || p.moves.length === 0} onClick={() => void apply()}>
          {p && p.moves.length > 0 ? `Dọn ${p.moves.length} tệp` : "Dọn"}
        </Button>
      </ActionBar>
    </div>
  );
}
