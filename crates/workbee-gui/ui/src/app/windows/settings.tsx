// Cửa sổ Cài đặt gọn (mở từ Khay/biểu tượng khay): chất lượng, thư mục lưu, tỉ lệ đổi cỡ, giao diện. Tự lưu.
import "../design/tokens.css";
import "../design/base.css";
import "../design/components.css";
import "../design/shell.css";
import "../design/pages-convert.css";
import "../design/windows.css";
import { render, type JSX } from "preact";
import { S } from "../../strings";
import { ConvertOptions } from "../components/convert";
import { SnackbarHost } from "../components/feedback";
import { Notice, Segmented } from "../components/ui";
import { loadSettings, onSettingsSaved, settingsError } from "../lib/settings-store";
import { applyTheme, theme, toast, type Theme } from "../lib/store";

function SettingsWindow(): JSX.Element {
  return (
    <div class="mini">
      <header class="mini__head" style={{ paddingLeft: "20px" }}>
        <span class="mini__title" style={{ color: "var(--on-surface)" }}>
          {S.settingsTitle}
        </span>
      </header>
      <div class="mini__body" style={{ padding: "4px 20px 20px" }}>
        {settingsError.value && <Notice tone="error">{settingsError.value}</Notice>}
        <section class="stack">
          <h2 class="t-title">Chuyển đổi tệp</h2>
          <ConvertOptions />
        </section>
        <div class="divider" />
        <section class="stack">
          <h2 class="t-title">Giao diện</h2>
          <Segmented<Theme>
            label="Giao diện"
            value={theme.value}
            options={[
              ["system", "Theo hệ thống"],
              ["light", "Sáng"],
              ["dark", "Tối"],
            ]}
            onChange={applyTheme}
          />
        </section>
        <p class="t-body-sm subtle">Thay đổi được lưu tự động.</p>
      </div>
      <SnackbarHost />
    </div>
  );
}

applyTheme(theme.value);
onSettingsSaved((ok) => ok && toast(S.settingsSaved, undefined, 2000));
void loadSettings();
render(<SettingsWindow />, document.getElementById("app")!);
