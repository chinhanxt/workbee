// Cài đặt: chất lượng, thư mục lưu, tỉ lệ đổi cỡ (lưu tự động), giao diện sáng/tối, tích hợp desktop, giới thiệu.
// Lõi: get_settings / save_settings (crates/workbee-gui/src/commands.rs), integration_status (integration.rs).
import { AddonList } from "../components/addons";
import { AiPackList } from "../components/ai-packs";
import "../design/pages-excel.css";
import type { JSX } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { getVersion } from "@tauri-apps/api/app";
import { BrandMark } from "../components/shell";
import { Button, IconButton, Notice, NumberInput, PageHead, Segmented, Skeleton, Spinner, ToolGlyph } from "../components/ui";
import { call, errorText, pickFolder } from "../lib/ipc";
import { installNote, integrationRows, isMissing, QUALITY_OPTIONS, validPercent, type IntegrationRow, type QualityChoice, type Settings } from "../lib/settings";
import { applyTheme, theme, toast, type Theme } from "../lib/store";
import { IS_MAC } from "../lib/platform";
import type { PageMeta } from "./registry";

const settings = signal<Settings | null>(null);
const loadError = signal<string | null>(null);
const integration = signal<IntegrationRow[] | null>(null);
const integrationError = signal<string | null>(null);
const integrationLoading = signal<boolean>(false);
const version = signal<string>("");

async function persist(next: Settings): Promise<boolean> {
  const previous: Settings | null = settings.value;
  settings.value = next;
  try {
    await call<void>("save_settings", { settings: next });
    toast("Đã lưu");
    return true;
  } catch (error: unknown) {
    // WHY trả về giá trị cũ: chỉ hiện điều đã thật sự ghi xuống đĩa.
    settings.value = previous;
    toast(`Không lưu được: ${errorText(error)}`);
    return false;
  }
}

const installing = signal<boolean>(false);

/** Cài mọi tích hợp còn thiếu bằng một nút (có thể hỏi mật khẩu máy một lần). */
async function installIntegration(): Promise<void> {
  installing.value = true;
  try {
    const report: unknown = await call<unknown>("integration_install");
    integration.value = integrationRows(report);
    const left: number = integration.value.filter(isMissing).length;
    toast(installNote(report) ?? (left === 0 ? "Đã cài xong tích hợp với máy" : `Đã cài; còn ${left} mục chưa cài được trên máy này`));
  } catch (error: unknown) {
    toast(errorText(error));
  } finally {
    installing.value = false;
  }
}

async function checkIntegration(): Promise<void> {
  integrationLoading.value = true;
  integrationError.value = null;
  try {
    integration.value = integrationRows(await call<unknown>("integration_status"));
  } catch (error: unknown) {
    integration.value = null;
    integrationError.value = errorText(error);
  } finally {
    integrationLoading.value = false;
  }
}

function Row(props: { icon: Parameters<typeof ToolGlyph>[0]["icon"]; title: string; description: string; children: JSX.Element | JSX.Element[]; index: number }): JSX.Element {
  return (
    <div class="set-item" style={{ animationDelay: `${props.index * 35}ms` }}>
      <ToolGlyph icon={props.icon} tone="gray" small />
      <div class="set-item__text">
        <span class="t-title">{props.title}</span>
        <span class="t-body-sm muted">{props.description}</span>
      </div>
      <div class="set-item__actions">{props.children}</div>
    </div>
  );
}

function PercentField({ value }: { value: number }): JSX.Element {
  const [draft, setDraft] = useState<number>(value);
  const timer = useRef<number>(0);
  useEffect(() => setDraft(value), [value]);
  const valid: boolean = validPercent(draft);
  return (
    <div style={{ width: "160px" }}>
      <NumberInput
        label="Tỉ lệ"
        value={draft}
        min={1}
        max={100}
        unit="%"
        hint={valid ? undefined : "Từ 1 đến 100"}
        onInput={(v) => {
          setDraft(v);
          window.clearTimeout(timer.current);
          if (validPercent(v) && settings.value) {
            const current: Settings = settings.value;
            // WHY chờ: không lưu sau mỗi phím gõ.
            timer.current = window.setTimeout(() => void persist({ ...current, default_resize_percent: v }), 600);
          }
        }}
      />
    </div>
  );
}

export function SettingsPage({ meta }: { meta: PageMeta }): JSX.Element {
  useEffect(() => {
    if (settings.value === null) {
      void call<Settings>("get_settings")
        .then((s) => (settings.value = s))
        .catch((error: unknown) => (loadError.value = errorText(error)));
    }
    if (integration.value === null && !integrationLoading.value) void checkIntegration();
    if (version.value === "") void getVersion().then((v) => (version.value = v)).catch(() => undefined);
  }, []);
  const s: Settings | null = settings.value;
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description="Thay đổi được lưu ngay." />
      {loadError.value && <Notice tone="error">Không tải được cài đặt: {loadError.value}</Notice>}

      <section class="stack stack--sm">
        <h2 class="section-title">Chuyển đổi tệp</h2>
        {s === null ? (
          !loadError.value && <Skeleton rows={3} />
        ) : (
          <div class="set-list">
            <Row index={0} icon="high_quality" title="Chất lượng" description="Mức nén mặc định khi đổi định dạng, nén ảnh, âm thanh, video.">
              <Segmented<QualityChoice> label="Chất lượng" value={s.quality} options={QUALITY_OPTIONS} onChange={(v) => void persist({ ...s, quality: v })} />
            </Row>
            <Row index={1} icon="folder" title="Thư mục lưu" description={s.output_dir ?? "Lưu cạnh tệp gốc"}>
              {s.output_dir !== null ? <Button variant="text" small onClick={() => void persist({ ...s, output_dir: null })}>Cạnh tệp gốc</Button> : <span />}
              <Button
                variant="tonal"
                small
                icon="folder_open"
                onClick={() =>
                  void pickFolder().then((p) => {
                    if (p) void persist({ ...s, output_dir: p });
                  })
                }
              >
                Chọn thư mục
              </Button>
            </Row>
            <Row index={2} icon="aspect_ratio" title="Tỉ lệ đổi cỡ mặc định" description="Dùng khi thu nhỏ ảnh mà không chọn kích thước.">
              <PercentField value={s.default_resize_percent} />
            </Row>
          </div>
        )}
      </section>

      <section class="stack stack--sm">
        <h2 class="section-title">Giao diện</h2>
        <div class="set-list">
          <Row index={3} icon={theme.value === "dark" ? "dark_mode" : theme.value === "light" ? "light_mode" : "computer"} title="Chủ đề" description="Sáng, tối hoặc theo hệ điều hành.">
            <Segmented<Theme>
              label="Chủ đề"
              value={theme.value}
              options={[
                ["system", "Theo hệ thống"],
                ["light", "Sáng"],
                ["dark", "Tối"],
              ]}
              onChange={(v) => applyTheme(v)}
            />
          </Row>
        </div>
      </section>

      <section class="stack stack--sm">
        <div class="row row--between">
          <h2 class="section-title">Tích hợp desktop</h2>
          <IconButton icon="refresh" label="Kiểm tra lại" small disabled={integrationLoading.value} onClick={() => void checkIntegration()} />
        </div>
        {integrationLoading.value ? (
          <Skeleton rows={3} />
        ) : integrationError.value ? (
          <Notice tone="warning">Không đọc được trạng thái tích hợp: {integrationError.value}</Notice>
        ) : integration.value !== null && integration.value.length === 0 ? (
          <p class="t-body muted">{IS_MAC ? "Trên Mac, mở Workbee từ Launchpad hoặc thanh Dock rồi kéo thả tệp vào cửa sổ; không cần cài thêm gì." : "Menu chuột phải trên máy này do Workbee tự đăng ký, không có gì cần kiểm."}</p>
        ) : (
          integration.value !== null && (
            <div class="set-list">
              {integration.value.some(isMissing) && (
                <div class="set-item set-item--head">
                  <span class="t-body-sm muted">
                    {integration.value.filter((r) => !isMissing(r)).length}/{integration.value.length} đã sẵn sàng · Workbee tự cài, không cần gõ lệnh.
                  </span>
                  <Button variant="filled" small icon="download" disabled={installing.value} onClick={() => void installIntegration()}>
                    {installing.value ? "Đang cài…" : `Cài tất cả (${integration.value.filter(isMissing).length})`}
                  </Button>
                </div>
              )}
              {integration.value.map((row, i) => (
                <div key={row.id} class="set-item" style={{ animationDelay: `${i * 30}ms` }}>
                  <span class={`status-dot ${row.tone === "ok" ? "status-dot--ok" : row.tone === "warn" ? "status-dot--warn" : ""}`} />
                  <div class="set-item__text">
                    <span class="t-label">{row.label}</span>
                    {row.description && <span class="t-body-sm muted">{row.description}</span>}
                  </div>
                  {isMissing(row) ? (
                    <Button variant="tonal" small icon={installing.value ? undefined : "download"} disabled={installing.value} onClick={() => void installIntegration()}>
                      {installing.value ? <Spinner small /> : "Cài"}
                    </Button>
                  ) : (
                    <span class="chip chip--status-ok">{row.statusLabel}</span>
                  )}
                </div>
              ))}
            </div>
          )
        )}
      </section>

      <section class="stack stack--sm" id="ai">
        <h2 class="section-title">Gói AI</h2>
        <p class="t-body-sm muted">Trợ lý AI chạy ngay trên máy, không gửi tệp ra ngoài, dùng không cần mạng. Chỉ tải gói bạn cần.</p>
        <AiPackList />
      </section>

      <section class="stack stack--sm" id="addons">
        <h2 class="section-title">Thành phần bổ sung</h2>
        <p class="t-body-sm muted">Một số việc cần chương trình miễn phí bên ngoài. Bấm Cài đặt, Workbee tự tải và cài đúng cách cho máy này.</p>
        <AddonList />
      </section>

      <section class="stack stack--sm">
        <h2 class="section-title">Giới thiệu</h2>
        <div class="set-list">
          <div class="set-item">
            <BrandMark />
            <div class="set-item__text">
              <span class="t-title">Workbee {version.value}</span>
              <span class="t-body-sm muted">Bộ công cụ văn phòng chạy ngay trên máy: Word, Excel, PDF, tiếng Việt, chuyển đổi tệp. Không gửi tệp ra ngoài.</span>
              <span class="t-body-sm subtle">github.com/chinhanxt/workbee</span>
            </div>
            <span />
          </div>
        </div>
      </section>
    </div>
  );
}
