// Thành phần dùng chung của các trang AI: cổng "cần tải gói" (một nút, có tiến độ), khung chữ AI viết
// theo luồng có trình bày Markdown gọn, và thanh lưu/sao chép kết quả.
import "../design/pages-ai.css";
import type { ComponentChildren, JSX } from "preact";
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";
import { aiStatus, aiStatusError, installPack, isAssistantPack, PACK_OWNER, packIcon, refreshAi, size, suggestedAssistant, type AiStatus, type PackStatus } from "../lib/ai";
import { call, errorText, pickSave, reveal } from "../lib/ipc";
import { aiText, cancelJob, job, jobLog } from "../lib/job";
import { toast } from "../lib/store";
import { Button, Icon, IconButton, Notice, ProgressBar, Skeleton, Spinner } from "./ui";

export type Need = "assistant" | "listener" | "photo";

export function useAiStatus(): AiStatus | null {
  useEffect(() => {
    if (aiStatus.value === null) void refreshAi();
  }, []);
  return aiStatus.value;
}

export function hasNeed(status: AiStatus | null, need: Need): boolean {
  return status !== null && (need === "assistant" ? status.assistant !== null : need === "photo" ? status.photo : status.listener);
}

/** "1,2 / 3,4 GB" cho gói lớn, "12 / 24 MB" cho gói nhỏ (tiến độ tải tính theo MB). */
function amount(doneMb: number, totalMb: number): string {
  if (totalMb < 1024) return `${doneMb} / ${totalMb} MB`;
  const gb = (mb: number): string => (mb / 1024).toFixed(1).replace(".", ",");
  return `${gb(doneMb)} / ${gb(totalMb)} GB`;
}

/** Tiến độ tải gói (dùng chung cho cổng và Cài đặt). */
export function PackProgress(): JSX.Element | null {
  const state = job.value;
  if (state?.owner !== PACK_OWNER || !state.running) return null;
  const fraction: number | null = state.total > 0 ? state.done / state.total : null;
  return (
    <div class="ai-progress enter-fade">
      <ProgressBar value={fraction} />
      <div class="row row--between t-body-sm muted">
        <span class="row">
          <Spinner small />
          {state.total > 0 ? amount(state.done, state.total) : jobLog.value || "Đang chuẩn bị…"}
        </span>
        <Button variant="text" small icon="stop" onClick={cancelJob}>
          Dừng
        </Button>
      </div>
    </div>
  );
}

function InstallCard({ pack, alt }: { pack: PackStatus; alt?: PackStatus }): JSX.Element {
  const busy: boolean = job.value?.running === true;
  const installing: boolean = job.value?.owner === PACK_OWNER && job.value.running;
  return (
    <section class="ai-gate enter-rise">
      <div class="ai-gate__art" aria-hidden="true">
        <Icon name={packIcon(pack.id)} />
      </div>
      <div class="stack stack--sm" style={{ minWidth: 0 }}>
        <h2 class="t-title">Tải {pack.name} một lần để dùng</h2>
        <p class="t-body muted">{pack.purpose}</p>
        <ul class="ai-gate__facts t-body-sm">
          <li>
            <Icon name="lock" /> Chạy ngay trên máy, không gửi tệp ra ngoài
          </li>
          <li>
            <Icon name="hard_drive" /> Cần {size(pack.downloadBytes || pack.diskBytes)} ổ đĩa
          </li>
          <li>
            <Icon name="memory" /> Hợp máy từ {pack.minRamGb} GB RAM
          </li>
        </ul>
        {installing ? (
          <PackProgress />
        ) : (
          <div class="row">
            <Button variant="filled" icon="download" disabled={busy || !pack.available} onClick={() => void installPack(pack.id)}>
              Tải {pack.name} ({size(pack.downloadBytes || pack.diskBytes)})
            </Button>
            {alt && (
              <Button variant="text" disabled={busy} onClick={() => void installPack(alt.id)}>
                Máy yếu? Tải {alt.name} ({size(alt.downloadBytes || alt.diskBytes)})
              </Button>
            )}
          </div>
        )}
        {!pack.available && pack.note && <p class="t-body-sm muted">{pack.note}</p>}
        {job.value?.owner === PACK_OWNER && !job.value.running && job.value.error && <Notice tone="error">{job.value.error}</Notice>}
      </div>
    </section>
  );
}

/** Hiện `children` khi đã có gói cần dùng; chưa có thì hiện thẻ tải một nút. */
export function AiGate(props: { need: Need; children: ComponentChildren }): JSX.Element {
  const status: AiStatus | null = useAiStatus();
  if (aiStatusError.value !== null && status === null) {
    return (
      <Notice tone="error" action={<Button variant="text" small onClick={() => void refreshAi()}>Thử lại</Button>}>
        Không kiểm tra được gói AI: {aiStatusError.value}
      </Notice>
    );
  }
  if (status === null) return <Skeleton rows={3} />;
  if (hasNeed(status, props.need)) return <>{props.children}</>;
  if (props.need !== "assistant") {
    const pack: PackStatus | undefined = status.packs.find((p) => p.id === props.need);
    return pack ? <InstallCard pack={pack} /> : <Notice tone="info">Gói này chưa có cho máy này.</Notice>;
  }
  const main: PackStatus | undefined = suggestedAssistant(status);
  const other: PackStatus | undefined = status.packs.find((p) => isAssistantPack(p.id) && p.id !== main?.id);
  return main ? <InstallCard pack={main} alt={main.id === "assistant" ? other : undefined} /> : <Notice tone="info">Gói trợ lý chưa có cho máy này.</Notice>;
}

// ------------------------------------------------------------------ Markdown gọn

function inline(text: string): (string | JSX.Element)[] {
  // **đậm** trước, rồi *nghiêng* (không nhầm dấu * đứng lẻ như "a * b").
  const out: (string | JSX.Element)[] = [];
  const re = /\*\*([^*]+)\*\*|\*([^*\s][^*]*[^*\s]|[^*\s])\*/g;
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    out.push(text.slice(last, m.index), m[1] !== undefined ? <strong key={m.index}>{m[1]}</strong> : <em key={m.index}>{m[2]}</em>);
    last = m.index + m[0].length;
  }
  out.push(text.slice(last));
  return out;
}

/** Trình bày Markdown đơn giản (đề mục, gạch đầu dòng, số thứ tự, bảng, in đậm) cho chữ AI viết. */
export function Markdown({ text }: { text: string }): JSX.Element {
  const blocks: JSX.Element[] = [];
  const lines: string[] = text.replace(/^```(?:markdown|md)?\n?/, "").replace(/\n?```\s*$/, "").split("\n");
  let i = 0;
  while (i < lines.length) {
    const line: string = lines[i]!;
    const t: string = line.trim();
    if (t === "") {
      i++;
      continue;
    }
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(t)) {
      blocks.push(<hr key={i} class="md-hr" />);
      i++;
      continue;
    }
    const heading = /^(#{1,4})\s+(.*)$/.exec(t);
    if (heading) {
      const level: number = heading[1]!.length;
      blocks.push(<p key={i} class={`md-h md-h${level}`}>{inline(heading[2]!)}</p>);
      i++;
      continue;
    }
    if (t.startsWith("|")) {
      const rows: string[][] = [];
      while (i < lines.length && lines[i]!.trim().startsWith("|")) {
        const cells: string[] = lines[i]!.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
        if (!cells.every((c) => /^:?-{2,}:?$/.test(c))) rows.push(cells);
        i++;
      }
      blocks.push(
        <div key={i} class="md-table-wrap">
          <table class="md-table">
            <tbody>
              {rows.map((r, ri) => (
                <tr key={ri}>{r.map((c, ci) => (ri === 0 ? <th key={ci}>{inline(c)}</th> : <td key={ci}>{inline(c)}</td>))}</tr>
              ))}
            </tbody>
          </table>
        </div>,
      );
      continue;
    }
    if (/^([-*•]|\d+[.)])\s+/.test(t)) {
      const ordered: boolean = /^\d/.test(t);
      const items: string[] = [];
      while (i < lines.length && /^([-*•]|\d+[.)])\s+/.test(lines[i]!.trim())) {
        items.push(lines[i]!.trim().replace(/^([-*•]|\d+[.)])\s+/, ""));
        i++;
      }
      const list = items.map((it, k) => <li key={k}>{inline(it)}</li>);
      blocks.push(ordered ? <ol key={i} class="md-list">{list}</ol> : <ul key={i} class="md-list">{list}</ul>);
      continue;
    }
    const para: string[] = [];
    while (i < lines.length && lines[i]!.trim() !== "" && !/^(#{1,4}\s|\||[-*•]\s|\d+[.)]\s)/.test(lines[i]!.trim())) {
      para.push(lines[i]!.trim());
      i++;
    }
    // WHY giữ xuống dòng: AI viết mỗi ý một dòng (vd. các dòng "Trích:"); gộp thành một câu dài khó đọc.
    blocks.push(
      <p key={i} class="md-p">
        {para.map((line, k) => (
          <>
            {k > 0 && <br />}
            {inline(line)}
          </>
        ))}
      </p>,
    );
  }
  return <div class="md">{blocks}</div>;
}

// ------------------------------------------------------------------ khung kết quả theo luồng

/** Khung kết quả khi chưa chạy: cách dùng từng bước, nhắc chạy ngay trên máy. */
function AiEmpty({ text, steps }: { text: string; steps?: readonly string[] }): JSX.Element {
  return (
    <div class="ai-empty enter-fade">
      <span class="ai-empty__art" aria-hidden="true">
        <Icon name="wand_stars" />
      </span>
      <p class="t-body">{text}</p>
      {steps && steps.length > 0 && (
        <ol class="ai-empty__steps t-body-sm">
          {steps.map((step, i) => (
            <li key={i}>
              <span class="ai-empty__num">{i + 1}</span>
              {step}
            </li>
          ))}
        </ol>
      )}
      <p class="ai-empty__note t-body-sm">
        <Icon name="lock" />
        Chạy ngay trên máy, không gửi tệp ra ngoài
      </p>
    </div>
  );
}

/** Chữ AI viết cho trang `owner`: hiện dần, tự cuộn theo, kèm sao chép / lưu Word. */
export function AiOutput(props: { owner: string; empty: string; saveName: string; final?: string | null; actions?: ComponentChildren; steps?: readonly string[] }): JSX.Element {
  const state = job.value;
  const mine: boolean = state?.owner === props.owner;
  const running: boolean = mine && state!.running;
  const text: string = aiText.value.owner === props.owner ? aiText.value.text : (props.final ?? "");
  const box = useRef<HTMLDivElement>(null);
  const follow = useRef<boolean>(true);
  useLayoutEffect(() => {
    const el = box.current;
    if (el && running && follow.current) el.scrollTop = el.scrollHeight;
  }, [text, running]);
  const save = async (): Promise<void> => {
    const path: string | null = await pickSave(`${props.saveName}.docx`, ["docx", "md", "txt"], "Word");
    if (path === null) return;
    try {
      const out: string = await call<string>("ai_tool", { name: "ai_save", args: { markdown: text, path } });
      toast("Đã lưu", { label: "Mở thư mục", run: () => void reveal(out) });
    } catch (error: unknown) {
      toast(errorText(error));
    }
  };
  return (
    <section class={`ai-out ${running ? "ai-out--live" : ""}`} aria-live="polite">
      <div class="ai-out__head">
        <span class="row t-label">
          <Icon name="wand_stars" />
          {running ? (jobLog.value || "Đang viết…") : text ? "Bản nháp của trợ lý" : "Kết quả"}
          {running && <Spinner small />}
        </span>
        <span class="row" style={{ gap: 0 }}>
          {props.actions}
          <IconButton icon="content_copy" label="Sao chép" small disabled={!text || running} onClick={() => void navigator.clipboard.writeText(text).then(() => toast("Đã sao chép"))} />
          <IconButton icon="save" label="Lưu thành Word" small disabled={!text || running} onClick={() => void save()} />
        </span>
      </div>
      <div
        ref={box}
        class="ai-out__body"
        onScroll={(e) => {
          const el = e.currentTarget;
          follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
        }}
      >
        {text ? (
          <Markdown text={text} />
        ) : running ? (
          <p class="t-body muted">Trợ lý đang đọc tài liệu…</p>
        ) : (
          <AiEmpty text={props.empty} steps={props.steps} />
        )}
        {running && <span class="ai-caret" aria-hidden="true" />}
      </div>
      {mine && !running && state!.error && <Notice tone="error">{state!.error}</Notice>}
      {text && !running && <p class="t-body-sm subtle ai-out__note">Bản nháp do AI viết trên máy, hãy đọc lại trước khi dùng.</p>}
    </section>
  );
}
