// Phản hồi khi chạy việc: thanh hành động có tiến trình, kết quả từng file hiện dần, snackbar.
import type { ComponentChildren, JSX } from "preact";
import { useEffect, useRef } from "preact/hooks";
import { baseName, reveal, type FileReport } from "../lib/ipc";
import { cancelJob, job, type JobState } from "../lib/job";
import { dismissToast, toast, toasts } from "../lib/store";
import { Button, Icon, IconButton, Notice, ProgressBar, Spinner } from "./ui";

/** Thanh hành động dính đáy trang: nút chạy + tiến trình của việc thuộc trang này. */
export function ActionBar(props: { owner: string; children: ComponentChildren; note?: ComponentChildren }): JSX.Element {
  const state: JobState | null = job.value;
  const mine: boolean = state?.owner === props.owner;
  const running: boolean = mine && state!.running;
  const busyElsewhere: boolean = !mine && state?.running === true;
  const fraction: number | null = running && state!.total > 0 ? state!.done / state!.total : null;
  return (
    <div class="action-bar">
      {running && (
        <div class="stack stack--sm">
          <ProgressBar value={fraction} />
          <div class="row row--between t-body-sm muted">
            <span class="row">
              <Spinner small />
              {state!.total > 0 ? `${state!.title}: ${Math.min(state!.done + 1, state!.total)}/${state!.total}` : `${state!.title}…`}
            </span>
            <Button variant="text" small icon="stop" onClick={cancelJob}>
              Dừng
            </Button>
          </div>
        </div>
      )}
      {busyElsewhere && <Notice tone="info">Đang chạy “{state!.title}”. Việc mới bắt đầu được khi việc đó xong.</Notice>}
      <div class="action-bar__row">
        {props.note && <span class="t-body-sm muted">{props.note}</span>}
        <span class="action-bar__spacer" />
        {props.children}
      </div>
    </div>
  );
}

/** Việc của trang đang chạy (để khoá nút). */
export function isBusy(): boolean {
  return job.value?.running === true;
}

function ResultRow({ report, index }: { report: FileReport; index: number }): JSX.Element {
  const target: string = report.output ?? report.input;
  return (
    <div class={`result-row ${report.ok ? "" : "result-row--err"}`} style={{ animationDelay: `${Math.min(index, 6) * 40}ms` }}>
      <span class={`result-row__status ${report.ok ? "result-row__status--ok" : "result-row__status--err"}`}>
        {report.ok ? (
          <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
            <path class="check" d="M5 12.5l4.2 4.2L19 7" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        ) : (
          <Icon name="error" />
        )}
      </span>
      <div style={{ minWidth: 0 }}>
        <div class="result-row__name" title={target}>
          {baseName(target)}
        </div>
        <div class="result-row__msg">{report.message}</div>
      </div>
      <IconButton icon="folder_open" label="Mở thư mục chứa tệp" small onClick={() => void reveal(target).catch((e: unknown) => toast(String(e)))} />
    </div>
  );
}

/** Kết quả việc của trang: từng file hiện ra ngay khi xong (sự kiện office-item). */
export function JobResults(props: { owner: string; extra?: ComponentChildren; onUseOutputs?: (paths: string[]) => void }): JSX.Element | null {
  const state: JobState | null = job.value;
  const announced = useRef<number>(0);
  useEffect(() => {
    if (state && state.owner === props.owner && !state.running && state.startedAt !== announced.current && state.error === null && state.items.length > 0) {
      announced.current = state.startedAt;
      const ok: number = state.items.filter((r) => r.ok).length;
      const first: string | null = state.items.find((r) => r.ok && r.output)?.output ?? null;
      toast(`${state.title}: xong ${ok}/${state.items.length} tệp`, first ? { label: "Mở thư mục", run: () => void reveal(first) } : undefined);
    }
  }, [state?.running, state?.startedAt]);
  if (state === null || state.owner !== props.owner) return null;
  if (state.error !== null) {
    return <Notice tone="error">{state.error}</Notice>;
  }
  if (state.items.length === 0 && !state.running) return props.extra ? <>{props.extra}</> : null;
  const ok: number = state.items.filter((r) => r.ok).length;
  const outputs: string[] = state.items.filter((r) => r.ok && r.output).map((r) => r.output!);
  return (
    <section class="results" aria-live="polite">
      <div class="results__summary">
        <h2 class="t-title">
          {state.running ? "Đang xử lý" : "Kết quả"}
          <span class="muted t-body" style={{ marginLeft: "8px" }}>
            {ok}/{state.items.length} thành công
          </span>
        </h2>
        {!state.running && outputs.length > 0 && props.onUseOutputs && (
          <Button variant="text" icon="arrow_forward" onClick={() => props.onUseOutputs!(outputs)}>
            Dùng kết quả làm đầu vào
          </Button>
        )}
      </div>
      {state.items.map((report, index) => (
        <ResultRow key={`${report.input}-${index}`} report={report} index={index} />
      ))}
      {state.running && (
        <div class="result-row" style={{ background: "transparent" }}>
          <Spinner small />
          <span class="t-body muted">Đang xử lý tệp tiếp theo…</span>
        </div>
      )}
      {props.extra}
    </section>
  );
}

export function SnackbarHost(): JSX.Element {
  return (
    <div class="snackbar-host" aria-live="polite">
      {toasts.value.map((t) => (
        <div key={t.id} class={`snackbar ${t.leaving ? "snackbar--leaving" : ""}`} role="status">
          <span class="snackbar__text">{t.text}</span>
          {t.action && (
            <Button
              variant="text"
              onClick={() => {
                t.action!.run();
                dismissToast(t.id);
              }}
            >
              {t.action.label}
            </Button>
          )}
          <IconButton icon="close" label="Đóng" small onClick={() => dismissToast(t.id)} />
        </div>
      ))}
    </div>
  );
}
