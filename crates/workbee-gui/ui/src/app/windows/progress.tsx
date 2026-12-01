// Popup tiến trình (góc màn hình) cho việc chạy từ menu chuột phải: tên việc, thanh tiến trình, Huỷ / Mở thư mục.
import "../design/tokens.css";
import "../design/base.css";
import "../design/components.css";
import "../design/windows.css";
import { render, type JSX } from "preact";
import { signal } from "@preact/signals";
import { listen } from "@tauri-apps/api/event";
import { truncateName } from "../../format";
import { isStale, progressView, type ProgressView } from "../../progress-view";
import type { HistoryEntry, JobSnapshot } from "../../recent";
import { Button, Icon, IconButton, ProgressBar } from "../components/ui";
import { call } from "../lib/ipc";
import { applyTheme, theme } from "../lib/store";

interface Current {
  snapshot: JobSnapshot;
  view: ProgressView;
  latest: HistoryEntry | null;
}

const POLL_MS: number = 500;
const current = signal<Current | null>(null);
let closeTimer: number | undefined;
let hovering: boolean = false;

function hide(): void {
  window.clearTimeout(closeTimer);
  void call("hide_progress");
}

function scheduleClose(): void {
  window.clearTimeout(closeTimer);
  const after: number | null | undefined = current.value?.view.closeAfterMs;
  if (!hovering && after != null) closeTimer = window.setTimeout(hide, after);
}

function show(snapshot: JobSnapshot, latest: HistoryEntry | null): void {
  window.clearTimeout(closeTimer);
  current.value = { snapshot, view: progressView(snapshot, latest), latest };
  scheduleClose();
}

async function lastHistoryEntry(): Promise<HistoryEntry | null> {
  try {
    return (await call<HistoryEntry[]>("recent_history", { limit: 1 }))[0] ?? null;
  } catch {
    return null;
  }
}

async function onSnapshot(snapshot: JobSnapshot, finished: boolean): Promise<void> {
  if (!snapshot.from_menu || isStale(current.value, snapshot)) return;
  show(snapshot, finished ? await lastHistoryEntry() : null);
}

// WHY hỏi định kỳ: popup có thể hiện sau khi việc đã xong và lỡ sự kiện cuối; khi đó dựng trạng thái xong từ lịch sử.
async function poll(): Promise<void> {
  const job: JobSnapshot | null = await call<JobSnapshot | null>("active_job");
  if (job !== null) {
    if (job.from_menu) show(job, null);
    return;
  }
  const now: Current | null = current.value;
  if (now === null || now.view.status !== "running") return;
  const latest: HistoryEntry | null = await lastHistoryEntry();
  const failed: boolean = latest?.status === "failed";
  const cancelled: boolean = latest?.status === "cancelled";
  show(
    {
      ...now.snapshot,
      done: now.snapshot.total,
      fraction: 0,
      state: cancelled ? { kind: "cancelled" } : { kind: "finished", ok: failed ? 0 : now.snapshot.total, failed: failed ? 1 : 0 },
    },
    latest,
  );
}

async function pullActiveJob(): Promise<void> {
  const job: JobSnapshot | null = await call<JobSnapshot | null>("active_job");
  if (job !== null) await onSnapshot(job, false);
}

function StatusBadge({ view }: { view: ProgressView }): JSX.Element {
  if (view.status === "running") return <span class="spinner spinner--sm" style={{ margin: "4px" }} aria-label="Đang chạy" />;
  const icon = view.status === "done" ? "check" : view.status === "failed" ? "error" : "close";
  return (
    <span class={`progress-pop__status progress-pop__status--${view.status}`}>
      <Icon name={icon} />
    </span>
  );
}

function Popup(): JSX.Element | null {
  const now: Current | null = current.value;
  if (now === null) return null;
  const { snapshot, view, latest } = now;
  const value: number | null = view.status === "done" ? 1 : view.percent === null ? (view.status === "running" ? null : 0) : view.percent / 100;
  return (
    <div
      class={`progress-pop ${view.status === "failed" ? "progress-pop--failed" : ""}`}
      data-tauri-drag-region=""
      onMouseEnter={() => {
        hovering = true;
        window.clearTimeout(closeTimer);
      }}
      onMouseLeave={() => {
        hovering = false;
        scheduleClose();
      }}
    >
      <div class="progress-pop__head" data-tauri-drag-region="">
        <StatusBadge view={view} />
        <div class="progress-pop__text" data-tauri-drag-region="">
          <span class="progress-pop__title">{view.title}</span>
          <span class="progress-pop__file" title={view.fileLine}>
            {truncateName(view.fileLine, 40)}
          </span>
        </div>
        <IconButton icon="close" label="Ẩn" small onClick={hide} />
      </div>
      <ProgressBar value={value} />
      <div class="progress-pop__foot">
        <span class={`progress-pop__detail ${view.status === "failed" ? "progress-pop__detail--failed" : ""}`}>{view.detail}</span>
        {view.showCancel && (
          <Button variant="text" small onClick={() => void call("cancel_job", { id: snapshot.id })}>
            Huỷ
          </Button>
        )}
        {view.showOpenFolder && latest !== null && (
          <Button variant="text" small icon="folder_open" onClick={() => void call("open_output_directory", { path: latest.path })}>
            Mở thư mục
          </Button>
        )}
      </div>
    </div>
  );
}

async function start(): Promise<void> {
  applyTheme(theme.value);
  await listen<JobSnapshot>("job-update", (event) => void onSnapshot(event.payload, false));
  await listen<JobSnapshot>("job-finished", (event) => void onSnapshot(event.payload, true));
  await listen("progress-shown", () => void pullActiveJob());
  await pullActiveJob();
  window.setInterval(() => void poll().catch(() => undefined), POLL_MS);
}

render(<Popup />, document.getElementById("app")!);
start().catch((error: unknown) => console.error("không khởi động được popup tiến trình", error));
