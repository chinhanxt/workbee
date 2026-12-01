// Chuyển đổi tệp: chọn tệp → việc hợp lệ (đổi định dạng, nén, đổi cỡ...) → chạy, theo dõi, lịch sử.
import { InstallButton } from "../components/addons";
import { componentOf, deps, loadDeps } from "../lib/deps";
import "../design/pages-convert.css";
import type { JSX } from "preact";
import { useEffect, useState } from "preact/hooks";
import { composeSelectionView, type SelectionView } from "../../selection";
import { S } from "../../strings";
import { ActionGrid, ConvertOptions, RecentList, RunningJob } from "../components/convert";
import { filesOf, FilePicker } from "../components/files";
import { Button, EmptyState, Notice, PageHead, Panel, Skeleton } from "../components/ui";
import { activeJob, clearHistory, history, listenConversion, menuPayload, runAction, splitActions, type WheelItem, type WheelPayload } from "../lib/convert";
import { errorText } from "../lib/ipc";
import { loadSettings, onSettingsSaved } from "../lib/settings-store";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

type PayloadState =
  | { kind: "idle" }
  | { kind: "loading" }
  | { kind: "ready"; payload: WheelPayload }
  | { kind: "error"; message: string };

const files = filesOf("convert");
let started: boolean = false;

/** Âm thanh/video cần FFmpeg; thiếu (thường chỉ trên macOS) thì mời cài một chạm. */
function FfmpegNotice(): JSX.Element | null {
  useEffect(() => {
    void loadDeps();
  }, []);
  if (deps.value === null || componentOf("ffmpeg")?.installed !== false) return null;
  return (
    <div class="stack stack--sm enter-fade">
      <Notice tone="info">Đổi định dạng âm thanh và video cần bộ xử lý âm thanh, video. Ảnh, PDF, văn bản và tệp nén dùng được ngay.</Notice>
      <InstallButton ids={["ffmpeg"]} label="Cài bộ xử lý âm thanh, video" variant="tonal" />
    </div>
  );
}

export function ConvertPage({ meta }: { meta: PageMeta }): JSX.Element {
  const [state, setState] = useState<PayloadState>({ kind: "idle" });
  const [starting, setStarting] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  const paths: string[] = files.value.filter((f) => !f.isDir).map((f) => f.path);
  const key: string = paths.join("\n");

  useEffect(() => {
    if (!started) {
      started = true;
      listenConversion();
      void loadSettings();
    }
    onSettingsSaved((ok) => ok && toast(S.settingsSaved, undefined, 2500));
  }, []);

  // Mỗi lần danh sách tệp đổi: hỏi lõi các việc hợp lệ (bỏ kết quả cũ nếu tệp đã đổi tiếp).
  useEffect(() => {
    if (paths.length === 0) {
      setState({ kind: "idle" });
      return;
    }
    let live: boolean = true;
    setState({ kind: "loading" });
    menuPayload(paths)
      .then((payload) => live && setState({ kind: "ready", payload }))
      .catch((e: unknown) => live && setState({ kind: "error", message: errorText(e) }));
    return () => {
      live = false;
    };
  }, [key]);

  const run = async (item: WheelItem): Promise<void> => {
    setStarting(true);
    setError(null);
    try {
      await runAction(item.id, paths);
      toast(`Đã bắt đầu: ${item.label}`, undefined, 2500);
    } catch (e: unknown) {
      setError(errorText(e));
    } finally {
      setStarting(false);
    }
  };

  const view: SelectionView = composeSelectionView(
    { paths, error: null, revision: 0 },
    state.kind === "ready" ? state.payload : null,
    state.kind === "error" ? state.message : null,
  );
  const busy: boolean = starting || activeJob.value?.state.kind === "running";
  const groups = state.kind === "ready" ? splitActions(state.payload.items) : { convert: [], tools: [] };

  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <FfmpegNotice />
      <div class="convert-layout">
        <div class="stack stack--lg convert-main">
          <Panel title="Tệp" description="Chọn hoặc kéo thả tệp; các việc phù hợp hiện ngay bên dưới.">
            <FilePicker list={files} extensions={[]} folders={false} hint="Ảnh, âm thanh, video, văn bản, PDF, Word, Excel, tệp nén" />
          </Panel>
          {error && (
            <Notice tone="error" onClose={() => setError(null)}>
              {error}
            </Notice>
          )}
          <RunningJob />
          {state.kind === "loading" && (
            <Panel title="Việc có thể làm">
              <div class="action-grid">
                {Array.from({ length: 6 }, (_, i) => (
                  <div key={i} class="skeleton" style={{ height: "64px", borderRadius: "var(--radius-lg)", animationDelay: `${i * 60}ms` }} />
                ))}
              </div>
            </Panel>
          )}
          {view.kind === "error" && <Notice tone="error">{view.message}</Notice>}
          {view.kind === "files" && state.kind === "ready" && view.unsupported !== null && (
            <Panel>
              <EmptyState icon="warning" title={view.unsupported}>
                {view.unsupported === S.emptyMixed
                  ? "Các tệp đang chọn khác loại nhau. Chọn cùng một loại (ví dụ toàn ảnh hoặc toàn video) để xem việc phù hợp."
                  : "Workbee chưa có việc chuyển đổi nào cho loại tệp này. Tệp Word, Excel, PDF có thêm công cụ ở các mục bên trái."}
              </EmptyState>
            </Panel>
          )}
          {state.kind === "ready" && groups.convert.length > 0 && (
            <Panel title="Chuyển đổi" description={`${view.kind === "files" ? view.summary : ""} · bấm một việc để chạy ngay`}>
              <ActionGrid items={groups.convert} disabled={busy} onRun={(item) => void run(item)} />
            </Panel>
          )}
          {state.kind === "ready" && groups.tools.length > 0 && (
            <Panel title="Công cụ">
              <ActionGrid items={groups.tools} disabled={busy} onRun={(item) => void run(item)} />
            </Panel>
          )}
          {state.kind === "idle" && (
            <p class="t-body-sm subtle">Kết quả được lưu cạnh tệp gốc (hoặc thư mục đã chọn trong Tuỳ chọn); tệp gốc không bao giờ bị ghi đè.</p>
          )}
        </div>
        <aside class="stack stack--lg convert-side">
          <Panel title="Tuỳ chọn" description="Áp dụng cho mọi việc chuyển đổi, tự lưu.">
            <ConvertOptions />
          </Panel>
          <Panel
            title={S.recentTitle}
            actions={
              history.value !== null && history.value.length > 0 ? (
                <Button variant="text" small icon="delete" onClick={() => void clearHistory().catch((e: unknown) => setError(errorText(e)))}>
                  {S.clearHistory}
                </Button>
              ) : null
            }
          >
            {history.value === null ? <Skeleton rows={3} /> : <RecentList limit={8} nameMax={36} />}
          </Panel>
        </aside>
      </div>
    </div>
  );
}
