// Cửa sổ Khay (mở từ biểu tượng khay hệ thống): thả tệp → việc phù hợp → chạy; danh sách gần đây.
import "../design/tokens.css";
import "../design/base.css";
import "../design/components.css";
import "../design/shell.css";
import "../design/pages-convert.css";
import "../design/windows.css";
import { render, type JSX } from "preact";
import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { installNote, integrationRows, isMissing, type IntegrationRow } from "../lib/settings";
import { composeSelectionView, type KhaySelection, type SelectionView } from "../../selection";
import { S } from "../../strings";
import { BrandMark } from "../components/brand";
import { ActionGrid, RecentList, RunningJob } from "../components/convert";
import { SnackbarHost } from "../components/feedback";
import { FileIcon } from "../components/files";
import { Button, EmptyState, Icon, IconButton, Notice, Skeleton, Spinner } from "../components/ui";
import { activeJob, clearHistory, history, listenConversion, menuPayload, refreshHistory, runAction, splitActions, type WheelPayload } from "../lib/convert";
import { call, errorText, pickFiles } from "../lib/ipc";
import { applyTheme, theme, toast } from "../lib/store";

const selection = signal<KhaySelection>({ paths: [], error: null, revision: -1 });
const payload = signal<WheelPayload | null>(null);
const payloadError = signal<string | null>(null);
const loadingPayload = signal<boolean>(false);
const banner = signal<string | null>(null);
const over = signal<boolean>(false);
let selectionToken: number = 0;

async function applySelection(next: KhaySelection): Promise<void> {
  if (next.revision <= selection.value.revision) return;
  selection.value = next;
  payload.value = null;
  payloadError.value = null;
  const token: number = ++selectionToken;
  if (next.paths.length === 0 || next.error !== null) return;
  loadingPayload.value = true;
  try {
    const result: WheelPayload = await menuPayload(next.paths);
    if (token === selectionToken) payload.value = result;
  } catch (error: unknown) {
    if (token === selectionToken) payloadError.value = errorText(error);
  } finally {
    if (token === selectionToken) loadingPayload.value = false;
  }
}

// WHY qua submit_menu_request: Khay nhận tệp cùng đường gom lô với menu chuột phải, nên vùng chọn đồng bộ mọi nơi.
async function submit(paths: string[]): Promise<void> {
  if (paths.length === 0) return;
  try {
    await call<void>("submit_menu_request", { paths });
    banner.value = null;
  } catch (error: unknown) {
    banner.value = errorText(error);
  }
}

async function guarded(work: () => Promise<unknown>): Promise<void> {
  try {
    await work();
    banner.value = null;
  } catch (error: unknown) {
    banner.value = errorText(error);
  }
}

function Integration(): JSX.Element | null {
  const [rows, setRows] = useState<IntegrationRow[] | null>(null);
  const [installing, setInstalling] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    call<unknown>("integration_status")
      .then((report) => setRows(integrationRows(report)))
      .catch(() => setRows(null));
  }, []);
  const missing: IntegrationRow[] = (rows ?? []).filter(isMissing);
  if (missing.length === 0) return null;
  const install = async (): Promise<void> => {
    setInstalling(true);
    setError(null);
    try {
      const report: unknown = await call<unknown>("integration_install");
      setRows(integrationRows(report));
      setError(installNote(report));
    } catch (e: unknown) {
      setError(errorText(e));
    } finally {
      setInstalling(false);
    }
  };
  return (
    <Notice tone="warning">
      <div class="row row--between" style={{ alignItems: "center" }}>
        <strong>Workbee chưa gắn đủ vào máy</strong>
        <Button variant="filled" small icon={installing ? undefined : "download"} disabled={installing} onClick={() => void install()}>
          {installing ? <Spinner small /> : `Cài (${missing.length})`}
        </Button>
      </div>
      <ul class="integration-rows">
        {missing.map((row) => (
          <li key={row.id}>
            <span class="t-label">{row.label}</span>
            {row.description && <span class="t-body-sm">{row.description}</span>}
          </li>
        ))}
      </ul>
      {error && <p class="t-body-sm" style={{ marginTop: "6px" }}>{error}</p>}
    </Notice>
  );
}

function Selection({ view }: { view: Extract<SelectionView, { kind: "files" }> }): JSX.Element {
  const busy: boolean = activeJob.value?.state.kind === "running";
  const groups = splitActions(view.items);
  const shown: string[] = selection.value.paths.slice(0, view.names.length);
  return (
    <section class="khay-selection">
      <div class="row row--between">
        <span class="t-title">{view.summary}</span>
        <IconButton icon="close" label={S.discardSelection} small onClick={() => void guarded(() => call<void>("clear_khay_selection"))} />
      </div>
      <ul class="khay-selection__files">
        {shown.map((path, i) => (
          <li key={path} class="khay-selection__file" title={path}>
            <FileIcon path={path} />
            <span>{view.names[i]}</span>
          </li>
        ))}
        {view.extra > 0 && <li class="t-body-sm muted">{S.moreFiles(view.extra)}</li>}
      </ul>
      {loadingPayload.value && <Skeleton rows={3} />}
      {view.unsupported !== null && <EmptyState icon="warning" title={view.unsupported} />}
      {groups.convert.length > 0 && (
        <ActionGrid compact items={groups.convert} disabled={busy} onRun={(item) => void guarded(() => runAction(item.id, selection.value.paths).then(refreshHistory))} />
      )}
      {groups.tools.length > 0 && (
        <>
          <span class="mini__section-title">Công cụ</span>
          <ActionGrid compact items={groups.tools} disabled={busy} onRun={(item) => void guarded(() => runAction(item.id, selection.value.paths).then(refreshHistory))} />
        </>
      )}
    </section>
  );
}

function Khay(): JSX.Element {
  const view: SelectionView = composeSelectionView(selection.value, payload.value, payloadError.value);
  const hasHistory: boolean = (history.value?.length ?? 0) > 0;
  const failed: boolean = history.value?.some((h) => h.status === "failed") ?? false;
  return (
    <div class="mini">
      <header class="mini__head">
        <BrandMark />
        <span class="mini__title">Workbee</span>
        <IconButton icon="open_in_new" label="Mở Workbee" onClick={() => void guarded(() => call<void>("open_office_window"))} />
        <IconButton icon="settings" label={S.traySettings} onClick={() => void guarded(() => call<void>("open_settings"))} />
      </header>
      <div class="mini__body">
        {(banner.value ?? (view.kind === "error" ? view.message : null)) && (
          <Notice tone="error" onClose={() => (banner.value = null)}>
            {banner.value ?? (view.kind === "error" ? view.message : "")}
          </Notice>
        )}
        {banner.value === null && view.kind !== "error" && failed && <Notice tone="warning">{S.errorBanner}</Notice>}
        <Integration />
        {view.kind === "files" ? (
          <Selection view={view} />
        ) : (
          <div class={`dropzone khay-drop ${over.value ? "dropzone--over" : ""}`}>
            <div class="dropzone__art">
              <Icon name="upload" />
            </div>
            <div class="stack stack--sm" style={{ alignItems: "center" }}>
              <p class="t-title">{S.dropTitle}</p>
              <p class="t-body muted">{S.dropHint}</p>
            </div>
            <Button variant="tonal" icon="upload_file" onClick={() => void pickFiles([], true).then(submit)}>
              {S.chooseFile}
            </Button>
          </div>
        )}
        <RunningJob />
        <section>
          <div class="mini__section-title">
            <span>{S.recentTitle}</span>
            {hasHistory && (
              <Button variant="text" small onClick={() => void guarded(clearHistory)}>
                {S.clearHistory}
              </Button>
            )}
          </div>
          <RecentList limit={5} nameMax={30} />
        </section>
      </div>
      <footer class="mini__foot">
        <span class="t-body-sm subtle" style={{ flex: "1" }}>
          {S.footerPrivacy}
        </span>
        <Button variant="tonal" small icon="open_in_new" onClick={() => void guarded(() => call<void>("open_office_window"))}>
          Mở Workbee
        </Button>
        <Button variant="text" small onClick={() => void guarded(() => call<void>("quit"))}>
          {S.quit}
        </Button>
      </footer>
      <SnackbarHost />
    </div>
  );
}

async function start(): Promise<void> {
  applyTheme(theme.value);
  listenConversion();
  await listen<KhaySelection>("khay-selection", (event) => void applySelection(event.payload));
  void getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type === "drop") {
      over.value = false;
      void submit(event.payload.paths);
    } else {
      over.value = event.payload.type === "enter" || event.payload.type === "over";
    }
  });
  await applySelection(await call<KhaySelection>("khay_selection"));
}

render(<Khay />, document.getElementById("app")!);
start().catch((error: unknown) => {
  banner.value = errorText(error);
  toast(errorText(error));
});
