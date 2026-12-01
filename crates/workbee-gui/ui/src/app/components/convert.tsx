// Khối giao diện chuyển đổi tệp dùng chung cho trang "Chuyển đổi tệp" và cửa sổ Khay.
import type { JSX } from "preact";
import { formatRelativeTime, truncateName } from "../../format";
import { progressView, type ProgressView } from "../../progress-view";
import { composeRecentRows, type RecentRow } from "../../recent";
import { S } from "../../strings";
import { activeJob, actionIcon, actionTone, cancelConversion, history, historyError, openOutput, type WheelItem, actionHint } from "../lib/convert";
import { errorText } from "../lib/ipc";
import { fieldError, settingsForm, updateSettings } from "../lib/settings-store";
import { toast } from "../lib/store";
import { Button, Icon, IconButton, NumberInput, ProgressBar, Segmented, Skeleton, ripple } from "./ui";
import { pickFolder } from "../lib/ipc";

// ------------------------------------------------------------------ Lưới việc

export function ActionGrid(props: { items: readonly WheelItem[]; disabled: boolean; onRun: (item: WheelItem) => void; compact?: boolean }): JSX.Element {
  return (
    <div class={props.compact ? "action-list" : "action-grid"}>
      {props.items.map((item, index) => (
        <button
          key={item.id}
          type="button"
          class={`action-card interactive ${item.is_suggested ? "action-card--suggested" : ""}`}
          style={{ animationDelay: `${Math.min(index, 10) * 30}ms` }}
          disabled={props.disabled}
          onPointerDown={ripple}
          onClick={() => props.onRun(item)}
        >
          <span class="tool-glyph tool-glyph--sm" data-tone={actionTone(item.id)}>
            <Icon name={actionIcon(item.id)} />
          </span>
          <span class="action-card__text">
            <span class="action-card__label">{item.label}</span>
            {actionHint(item.label) !== "" && <span class="action-card__hint">{actionHint(item.label)}</span>}
          </span>
          {item.is_suggested && <span class="action-card__badge">Gợi ý</span>}
        </button>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ Việc đang chạy

export function RunningJob(): JSX.Element | null {
  const job = activeJob.value;
  if (job === null || job.state.kind !== "running") return null;
  const view: ProgressView = progressView(job, null);
  return (
    <div class="running-job enter-rise" role="status" aria-live="polite">
      <div class="running-job__head">
        <span class="spinner spinner--sm" aria-hidden="true" />
        <div class="running-job__text">
          <span class="t-label">{job.label}</span>
          <span class="t-body-sm muted" title={view.fileLine}>
            {truncateName(view.fileLine, 48)} · {view.detail}
          </span>
        </div>
        <Button variant="text" small icon="stop" onClick={() => void cancelConversion(job.id)}>
          Huỷ
        </Button>
      </div>
      <ProgressBar value={view.percent === null ? null : view.percent / 100} />
    </div>
  );
}

// ------------------------------------------------------------------ Gần đây

function statusIcon(row: RecentRow): JSX.Element {
  if (row.kind === "running") return <span class="spinner spinner--sm" aria-label="Đang chạy" />;
  return (
    <span class={`result-row__status ${row.failed ? "result-row__status--err" : "result-row__status--ok"}`}>
      <Icon name={row.failed ? "error" : "check"} />
    </span>
  );
}

export function RecentList(props: { limit: number; nameMax?: number }): JSX.Element {
  const entries = history.value;
  if (entries === null) return <Skeleton rows={3} />;
  if (historyError.value !== null) {
    return <p class="t-body-sm" style={{ color: "var(--error)" }}>{historyError.value}</p>;
  }
  const rows: RecentRow[] = composeRecentRows(activeJob.value, entries, props.limit);
  if (rows.length === 0) {
    return (
      <div class="recent-empty">
        <Icon name="history" />
        <span class="t-body muted">{S.emptyHistory}</span>
      </div>
    );
  }
  const now: number = Math.floor(Date.now() / 1000);
  const max: number = props.nameMax ?? 44;
  return (
    <ul class="recent-list">
      {rows.map((row, index) => (
        <li key={row.kind === "running" ? "running" : `${row.finishedAtUnix}-${index}`} class="recent-row" style={{ animationDelay: `${Math.min(index, 8) * 30}ms` }}>
          {statusIcon(row)}
          <div class="recent-row__text">
            {row.kind === "running" ? (
              <>
                <span class="recent-row__title">{truncateName(row.label, max)}</span>
                <span class="recent-row__detail">{S.runningWithPercent(row.percent)}</span>
              </>
            ) : (
              <>
                <span class="recent-row__title" title={row.title}>
                  {truncateName(row.title, max)}
                </span>
                <span class={`recent-row__detail ${row.failed ? "recent-row__detail--err" : ""}`}>{row.detail}</span>
              </>
            )}
          </div>
          {row.kind === "history" && <span class="recent-row__time">{formatRelativeTime(now, row.finishedAtUnix)}</span>}
          {row.kind === "history" && row.outputPath !== null && (
            <IconButton
              icon="folder_open"
              label={S.openOutputDirectory}
              small
              onClick={() => void openOutput(row.outputPath!).catch((e: unknown) => toast(errorText(e)))}
            />
          )}
        </li>
      ))}
    </ul>
  );
}

// ------------------------------------------------------------------ Tuỳ chọn chuyển đổi (lưu vào cài đặt)

export function ConvertOptions(): JSX.Element {
  const form = settingsForm.value;
  if (form === null) return <Skeleton rows={2} kind="line" />;
  return (
    <div class="stack stack--lg">
      <div class="field">
        <span class="field__label">{S.qualityLabel}</span>
        <Segmented
          label={S.qualityLabel}
          value={form.quality}
          options={[
            ["small", S.qualitySmall],
            ["balanced", S.qualityBalanced],
            ["high", S.qualityHigh],
          ]}
          onChange={(quality) => updateSettings({ quality })}
        />
      </div>
      <div class="form-grid">
        <div>
          <NumberInput
            label={S.resizeLabel}
            value={Number(form.resizePercent)}
            min={1}
            max={100}
            unit="%"
            onInput={(v) => updateSettings({ resizePercent: Number.isFinite(v) ? String(v) : "" })}
          />
          {fieldError.value && <span class="field__hint field__hint--error">{fieldError.value}</span>}
        </div>
        <OutputFolder />
      </div>
    </div>
  );
}

export function OutputFolder(): JSX.Element | null {
  const form = settingsForm.value;
  if (form === null) return null;
  const custom: boolean = form.outputDir.trim() !== "";
  return (
    <div class="field">
      <span class="field__label">{S.outputDirLabel}</span>
      <div class="output-folder">
        <Icon name={custom ? "folder" : "file_copy"} />
        <span class="output-folder__path" title={form.outputDir}>
          {custom ? form.outputDir : S.keepInSource}
        </span>
        <IconButton
          icon="folder_open"
          label={S.chooseFolder}
          small
          onClick={() => void pickFolder().then((p) => p && updateSettings({ outputDir: p }))}
        />
        {custom && <IconButton icon="undo" label={S.resetFolder} small onClick={() => updateSettings({ outputDir: "" })} />}
      </div>
    </div>
  );
}
