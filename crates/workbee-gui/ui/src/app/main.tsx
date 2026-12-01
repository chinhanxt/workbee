// Điểm vào cửa sổ chính Workbee.
import "./design/tokens.css";
import "./design/base.css";
import "./design/components.css";
import "./design/shell.css";
import "./design/pages.css";
import { render, type JSX } from "preact";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { SnackbarHost } from "./components/feedback";
import { Shell } from "./components/shell";
import { loadFonts } from "./lib/fonts";
import { listenJobEvents } from "./lib/job";
import { applyTheme, dragOver, dropHandler, route, theme } from "./lib/store";
import { PageView } from "./pages";

function App(): JSX.Element {
  return (
    <>
      <Shell>
        <PageView key={route.value} id={route.value} />
      </Shell>
      <SnackbarHost />
    </>
  );
}

applyTheme(theme.value);
listenJobEvents();
loadFonts();
void getCurrentWebview().onDragDropEvent((event) => {
  const kind: string = event.payload.type;
  if (kind === "enter" || kind === "over") {
    dragOver.value = dropHandler.value !== null;
  } else if (kind === "leave") {
    dragOver.value = false;
  } else if (event.payload.type === "drop") {
    dragOver.value = false;
    dropHandler.value?.(event.payload.paths);
  }
});

render(<App />, document.getElementById("app")!);
