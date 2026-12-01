// Chữ tiếng Việt: dán chữ, chọn việc, xem kết quả ngay bên cạnh.
import type { JSX } from "preact";
import { useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { CASE_MODES, ENCODINGS } from "../../office-spec";
import { Button, Checkbox, IconButton, Notice, PageHead, Panel, Select, Spinner, ripple, Icon } from "../components/ui";
import type { IconName } from "../icons";
import { call, errorText } from "../lib/ipc";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

const input = signal<string>("");
const output = signal<string>("");
const lastTool = signal<string>("");

function counts(text: string): string {
  const lines: number = text === "" ? 0 : text.split("\n").length;
  const words: number = text.trim() === "" ? 0 : text.trim().split(/\s+/).length;
  return `${words} từ · ${lines} dòng · ${text.length} ký tự`;
}

function ToolChip({ icon, label, onClick, disabled }: { icon: IconName; label: string; onClick: () => void; disabled?: boolean }): JSX.Element {
  return (
    <button type="button" class="chip interactive" disabled={disabled} onPointerDown={ripple} onClick={onClick}>
      <Icon name={icon} />
      {label}
    </button>
  );
}

export function TextPage({ meta }: { meta: PageMeta }): JSX.Element {
  const [from, setFrom] = useState<string>("tcvn3");
  const [to, setTo] = useState<string>("unicode");
  const [currency, setCurrency] = useState<boolean>(true);
  const [chan, setChan] = useState<boolean>(false);
  const [busy, setBusy] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);

  const run = async (label: string, tool: Record<string, unknown>): Promise<void> => {
    if (input.value.trim() === "") {
      setError("Dán chữ vào ô bên trái trước.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      output.value = await call<string>("office_text_tool", { tool, input: input.value });
      lastTool.value = label;
    } catch (e: unknown) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description="Dán chữ vào ô bên trái, chọn việc. Đọc số, họ tên, ngày tháng xử lý từng dòng." />
      <div class="text-panes">
        <div class="text-pane">
          <div class="text-pane__head">
            <span class="t-label">Đầu vào</span>
            <IconButton icon="close" label="Xoá chữ" small disabled={input.value === ""} onClick={() => (input.value = "")} />
          </div>
          <textarea class="textarea text-pane__area" placeholder="Dán chữ vào đây…" value={input.value} onInput={(e) => (input.value = e.currentTarget.value)} />
          <span class="t-body-sm subtle">{counts(input.value)}</span>
        </div>
        <div class="text-pane">
          <div class="text-pane__head">
            <span class="t-label row">
              Kết quả
              {busy ? <Spinner small /> : lastTool.value && <span class="chip chip--selected" style={{ height: "24px" }}>{lastTool.value}</span>}
            </span>
            <div class="row" style={{ gap: 0 }}>
              <IconButton
                icon="content_copy"
                label="Sao chép kết quả"
                small
                disabled={output.value === ""}
                onClick={() => void navigator.clipboard.writeText(output.value).then(() => toast("Đã sao chép kết quả"))}
              />
              <IconButton icon="arrow_back" label="Đưa kết quả sang ô nhập" small disabled={output.value === ""} onClick={() => (input.value = output.value)} />
            </div>
          </div>
          <textarea class="textarea text-pane__area text-pane__area--out enter-fade" key={output.value.length + lastTool.value} readOnly placeholder="Kết quả hiện ở đây" value={output.value} />
          <span class="t-body-sm subtle">{counts(output.value)}</span>
        </div>
      </div>
      {error && (
        <Notice tone="error" onClose={() => setError(null)}>
          {error}
        </Notice>
      )}
      <Panel title="Bảng mã" description="Chữ gõ bằng font cũ (.VnTime, VNI-Times…) sang Unicode và ngược lại.">
        <div class="form-grid" style={{ alignItems: "end" }}>
          <Select label="Từ" value={from} options={ENCODINGS} onChange={setFrom} />
          <Select label="Sang" value={to} options={ENCODINGS} onChange={setTo} />
          <div class="row">
            <Button variant="filled" icon="translate" disabled={busy} onClick={() => void run("Đổi bảng mã", { kind: "convert", from, to })}>
              Đổi
            </Button>
            <Button variant="outlined" disabled={busy} onClick={() => void run("Tự nhận → Unicode", { kind: "auto_to_unicode" })}>
              Tự nhận bảng mã
            </Button>
          </div>
        </div>
      </Panel>
      <Panel title="Chữ hoa, thường, dấu">
        <div class="row">
          {CASE_MODES.map(([mode, label]) => (
            <ToolChip key={mode} icon="format_size" label={label} disabled={busy} onClick={() => void run(label, { kind: "case", mode })} />
          ))}
          <ToolChip icon="spellcheck" label="Bỏ dấu" disabled={busy} onClick={() => void run("Bỏ dấu", { kind: "remove_diacritics" })} />
          <ToolChip icon="cleaning_services" label="Xoá khoảng trắng thừa" disabled={busy} onClick={() => void run("Xoá khoảng trắng", { kind: "clean_spaces" })} />
        </div>
      </Panel>
      <div class="form-grid form-grid--wide">
        <Panel title="Số và ngày tháng">
          <div class="stack">
            <div class="row">
              <Checkbox label="Thêm “đồng”" checked={currency} onChange={setCurrency} />
              <Checkbox label="Thêm “chẵn”" checked={chan} onChange={setChan} />
            </div>
            <div class="row">
              <ToolChip icon="functions" label="Đọc số thành chữ" disabled={busy} onClick={() => void run("Đọc số", { kind: "number_to_words", currency, chan })} />
              <ToolChip icon="calendar_month" label="Ngày tháng năm" disabled={busy} onClick={() => void run("Ngày tháng", { kind: "date_text" })} />
            </div>
          </div>
        </Panel>
        <Panel title="Họ tên">
          <div class="row">
            <ToolChip icon="person" label="Tách Họ · Đệm · Tên" disabled={busy} onClick={() => void run("Tách họ tên", { kind: "split_names" })} />
            <ToolChip icon="sort_by_alpha" label="Sắp xếp A → Z" disabled={busy} onClick={() => void run("Sắp xếp A→Z", { kind: "sort_names", descending: false })} />
            <ToolChip icon="sort_by_alpha" label="Z → A" disabled={busy} onClick={() => void run("Sắp xếp Z→A", { kind: "sort_names", descending: true })} />
          </div>
        </Panel>
      </div>
    </div>
  );
}
