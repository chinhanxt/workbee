// Thành phần bổ sung: thẻ trạng thái + nút "Cài đặt" một chạm, tiến trình và nhật ký cài.
import "../design/addons.css";
import type { JSX } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { IconName } from "../icons";
import {
  componentOf,
  deps,
  depsError,
  helpLink,
  installDeps,
  installing,
  lastInstall,
  loadDeps,
  missingOf,
  openUrl,
  type DepComponent,
  type DepId,
  type InstallState,
} from "../lib/deps";
import { Button, Icon, Notice, ProgressBar, Skeleton, ToolGlyph } from "./ui";

const DEP_ICON: Record<DepId, IconName> = {
  libreoffice: "picture_as_pdf",
  tesseract: "document_scanner",
  tesseract_vie: "translate",
  ghostscript: "compress",
  poppler: "image",
  ffmpeg: "movie",
};

const DEP_TONE: Record<DepId, string> = {
  libreoffice: "blue",
  tesseract: "red",
  tesseract_vie: "red",
  ghostscript: "teal",
  poppler: "yellow",
  ffmpeg: "purple",
};

/** Đang cài đúng nhóm này (hoặc một nhóm có giao với nó). */
function busyWith(ids: readonly DepId[]): boolean {
  const current: InstallState | null = installing.value;
  return current !== null && current.ids.some((id) => ids.includes(id));
}

/** Tiến trình cài: thanh chạy, dòng nhật ký mới nhất, xem toàn bộ nhật ký. */
export function InstallProgress({ ids }: { ids?: readonly DepId[] }): JSX.Element | null {
  const current: InstallState | null = installing.value;
  const [open, setOpen] = useState<boolean>(false);
  const logRef = useRef<HTMLPreElement>(null);
  useEffect(() => {
    if (open && logRef.current) logRef.current.scrollTop = logRef.current.scrollHeight;
  }, [open, current?.lines.length]);
  if (current === null || (ids !== undefined && !busyWith(ids))) return null;
  const latest: string = current.lines[current.lines.length - 1] ?? "Đang chuẩn bị…";
  return (
    <div class="addon-progress enter-fade" aria-live="polite">
      <ProgressBar value={null} />
      <div class="addon-progress__row">
        <span class="addon-progress__line" title={latest}>
          <span class="t-label">{current.title}</span>
          <span class="muted"> · {latest}</span>
        </span>
        <Button variant="text" small icon={open ? "close" : "terminal"} onClick={() => setOpen(!open)}>
          {open ? "Ẩn chi tiết" : "Xem chi tiết"}
        </Button>
      </div>
      {open && (
        <pre class="addon-log" ref={logRef}>
          {current.lines.length === 0 ? "Đang chuẩn bị…" : current.lines.join("\n")}
        </pre>
      )}
    </div>
  );
}

/** Lỗi của lần cài gần nhất cho nhóm này, kèm nút Thử lại. */
function InstallError({ ids }: { ids: readonly DepId[] }): JSX.Element | null {
  const last = lastInstall.value;
  if (last === null || installing.value !== null || !last.ids.some((id) => ids.includes(id))) return null;
  const failed = last.results.filter((r) => !r.ok && ids.includes(r.id));
  if (failed.length === 0) return null;
  return (
    <Notice
      tone="error"
      action={
        <Button variant="text" small icon="refresh" onClick={() => void installDeps(failed.map((r) => r.id), last.title)}>
          Thử lại
        </Button>
      }
    >
      {failed.map((r) => (
        <div key={r.id}>
          <strong>{r.name}:</strong> {r.message}
        </div>
      ))}
    </Notice>
  );
}

/**
 * Nút cài một nhóm thành phần ngay tại chỗ cần dùng (PDF, OCR, chuyển đổi). Đã đủ thì không hiện gì;
 * không tự cài được thì hiện lý do + nút mở trang hỗ trợ.
 */
export function InstallButton(props: { ids: readonly DepId[]; label: string; variant?: "filled" | "tonal" | "outlined"; small?: boolean }): JSX.Element | null {
  useEffect(() => {
    void loadDeps();
  }, []);
  const missing: DepId[] = missingOf(props.ids);
  const busy: boolean = busyWith(props.ids);
  if (deps.value === null || (missing.length === 0 && !busy)) {
    return <InstallError ids={props.ids} />;
  }
  const blocked: DepComponent[] = missing.map(componentOf).filter((c): c is DepComponent => c !== undefined && !c.installable);
  const admin: boolean = missing.some((id) => componentOf(id)?.needsAdmin === true);
  const help = helpLink(deps.value.os);
  return (
    <div class="addon-inline stack stack--sm">
      {!busy && (
        <div class="row">
          <Button
            variant={props.variant ?? "filled"}
            small={props.small}
            icon="download"
            disabled={installing.value !== null || blocked.length === missing.length}
            onClick={() => void installDeps(missing, props.label)}
          >
            {props.label}
          </Button>
          {admin && <span class="t-body-sm subtle">Sẽ hỏi mật khẩu máy một lần.</span>}
        </div>
      )}
      {blocked.length > 0 && !busy && (
        <Notice tone="warning" action={help && <Button variant="text" small icon="open_in_new" onClick={() => openUrl(help.url)}>{help.label}</Button>}>
          {blocked[0]!.note}
        </Notice>
      )}
      <InstallProgress ids={props.ids} />
      <InstallError ids={props.ids} />
    </div>
  );
}

function AddonRow({ c, index }: { c: DepComponent; index: number }): JSX.Element {
  const busy: boolean = busyWith([c.id]);
  const help = helpLink(deps.value?.os);
  return (
    <div class="addon-row" style={{ animationDelay: `${Math.min(index, 6) * 40}ms` }}>
      <ToolGlyph icon={DEP_ICON[c.id]} tone={DEP_TONE[c.id]} small />
      <div class="addon-row__text">
        <span class="addon-row__title">
          <span class="t-label">{c.name}</span>
          <span class={`addon-status ${c.installed ? "addon-status--ok" : ""}`}>
            <Icon name={c.installed ? "check_circle" : "download"} />
            {c.installed ? "Đã cài" : "Chưa cài"}
          </span>
        </span>
        <span class="t-body-sm muted">{c.purpose}</span>
        <span class="t-body-sm subtle">
          {c.installed
            ? "Có sẵn trong máy"
            : c.installable
              ? `${c.method} · ${c.sizeHint}${c.needsAdmin ? " · hỏi mật khẩu máy một lần" : ""}`
              : c.note}
        </span>
      </div>
      <div class="addon-row__action">
        {c.installed ? null : busy ? (
          <span class="addon-row__busy">
            <span class="spinner spinner--sm" /> Đang cài…
          </span>
        ) : c.installable ? (
          <Button variant="tonal" small icon="download" disabled={installing.value !== null} onClick={() => void installDeps([c.id], `Cài ${c.name.charAt(0).toLowerCase()}${c.name.slice(1)}`)}>
            Cài đặt
          </Button>
        ) : help ? (
          <Button variant="text" small icon="open_in_new" onClick={() => openUrl(help.url)}>
            {help.label}
          </Button>
        ) : null}
      </div>
    </div>
  );
}

/** Danh sách đầy đủ (Cài đặt, Office & hệ thống): mọi thành phần, nút cài từng cái và cài tất cả. */
export function AddonList({ ids }: { ids?: readonly DepId[] }): JSX.Element {
  useEffect(() => {
    void loadDeps();
  }, []);
  if (depsError.value !== null) {
    return (
      <Notice tone="error" action={<Button variant="text" small onClick={() => void loadDeps(true)}>Thử lại</Button>}>
        Không kiểm tra được thành phần: {depsError.value}
      </Notice>
    );
  }
  const status = deps.value;
  if (status === null) return <Skeleton rows={4} />;
  const shown: DepComponent[] = status.components.filter((c) => ids === undefined || ids.includes(c.id));
  const installable: DepId[] = shown.filter((c) => !c.installed && c.installable).map((c) => c.id);
  const shownIds: DepId[] = shown.map((c) => c.id);
  return (
    <div class="stack stack--sm">
      <div class="addon-list">
        <div class="addon-list__head">
          <span class="t-body-sm muted">
            {shown.filter((c) => c.installed).length}/{shown.length} đã cài · Workbee tự cài đúng cách cho máy này, không cần gõ lệnh.
          </span>
          <div class="row" style={{ gap: "4px" }}>
            <Button variant="text" small icon="refresh" disabled={installing.value !== null} onClick={() => void loadDeps(true)}>
              Kiểm tra lại
            </Button>
            {installable.length > 1 && (
              <Button variant="filled" small icon="download" disabled={installing.value !== null} onClick={() => void installDeps(installable, "Cài thành phần còn thiếu")}>
                Cài tất cả ({installable.length})
              </Button>
            )}
          </div>
        </div>
        {shown.map((c, i) => (
          <AddonRow key={c.id} c={c} index={i} />
        ))}
      </div>
      <InstallProgress ids={shownIds} />
      <InstallError ids={shownIds} />
    </div>
  );
}
