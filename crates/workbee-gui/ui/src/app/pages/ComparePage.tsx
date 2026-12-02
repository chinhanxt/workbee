// So sánh văn bản: hai bản Word/Excel/TXT/PDF theo đoạn và theo từ, xuất bản Track Changes, đếm từ.
import "../design/pages-docs.css";
import type { JSX } from "preact";
import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { ActionBar } from "../components/feedback";
import { AiOutput, hasNeed, useAiStatus } from "../components/ai";
import { installPack, suggestedAssistant } from "../lib/ai";
import { job, runAi } from "../lib/job";
import { filesOf, FilePicker, SingleFile, useDrop } from "../components/files";
import { Button, EmptyState, IconButton, Notice, PageHead, Panel, Segmented, Skeleton, Switch, Tabs, TextInput } from "../components/ui";
import { baseName, errorText, extensionOf, pickSave, reveal, tool } from "../lib/ipc";
import { toast } from "../lib/store";
import { comparisonPath, sides, unified, type Block, type CompareReply, type Part } from "./docs-logic";
import type { PageMeta } from "./registry";

interface CountItem {
  path: string;
  ok: boolean;
  error?: string;
  words: number;
  chars: number;
  charsNoSpaces: number;
  paragraphs: number;
  lines: number;
  pages: number | null;
  note?: string;
}

interface CountReply {
  items: CountItem[];
  total: Omit<CountItem, "path" | "ok" | "error" | "note">;
}

const EXTENSIONS: readonly string[] = ["docx", "docm", "dotx", "xlsx", "xlsm", "txt", "md", "csv", "pdf"];
/** Số khối vẽ thêm mỗi khung hình: văn bản dài hiện dần, cuộn vẫn mượt. */
const BATCH: number = 40;

type Tab = "compare" | "count";
type Layout = "unified" | "side";

const tab = signal<Tab>("compare");
const fileA = signal<string | null>(null);
const fileB = signal<string | null>(null);
const options = signal({ granularity: "word" as "word" | "char", ignoreCase: false, ignoreSpace: true, author: "Workbee" });
const layout = signal<Layout>("unified");
const result = signal<CompareReply | null>(null);
const counts = signal<CountReply | null>(null);

function accepted(path: string): boolean {
  return EXTENSIONS.includes(extensionOf(path));
}

function PartsLine({ parts }: { parts: readonly Part[] }): JSX.Element {
  return (
    <div class="cmp-text">
      {parts.map((part, i) =>
        part.kind === "added" ? (
          <ins key={i} class="cmp-ins">
            {part.text}
          </ins>
        ) : part.kind === "removed" ? (
          <del key={i} class="cmp-del">
            {part.text}
          </del>
        ) : (
          <span key={i}>{part.text}</span>
        ),
      )}
    </div>
  );
}

/** Khối "giống nhau" thu gọn; bấm để mở xem. */
function SameBlock({ block }: { block: Block }): JSX.Element {
  const [open, setOpen] = useState<boolean>(false);
  if (block.count === undefined) {
    return (
      <div class={`cmp-row ${layout.value === "side" ? "cmp-row--side" : ""}`}>
        {layout.value === "side" ? (
          <>
            <PartsLine parts={sides(block).left} />
            <PartsLine parts={sides(block).right} />
          </>
        ) : (
          <PartsLine parts={unified(block)} />
        )}
      </div>
    );
  }
  // WHY: lõi hiện chỉ gửi số đoạn bị thu gọn (không kèm chữ); khi đó hiện vạch ngăn tĩnh.
  if (block.b === undefined || block.b === "") {
    return (
      <div class="cmp-collapsed">
        <span>{block.count} đoạn giống nhau</span>
      </div>
    );
  }
  return (
    <button type="button" class="cmp-collapsed interactive" aria-expanded={open} onClick={() => setOpen(!open)}>
      <span>{open ? `Ẩn ${block.count} đoạn giống nhau` : `${block.count} đoạn giống nhau`}</span>
      {open && block.b !== undefined && <span class="cmp-collapsed__text">{block.b}</span>}
    </button>
  );
}

function BlockRow({ block, index }: { block: Block; index: number }): JSX.Element {
  if (block.kind === "same") return <SameBlock block={block} />;
  const side: boolean = layout.value === "side";
  return (
    <div class={`cmp-row cmp-row--${block.kind} ${side ? "cmp-row--side" : ""}`} style={{ animationDelay: `${Math.min(index % BATCH, 10) * 15}ms` }}>
      {side ? (
        <>
          <PartsLine parts={sides(block).left} />
          <PartsLine parts={sides(block).right} />
        </>
      ) : (
        <PartsLine parts={unified(block)} />
      )}
    </div>
  );
}

/** Vẽ dần các khối theo lô qua requestAnimationFrame. */
function useProgressive(total: number, resetKey: unknown): number {
  const [shown, setShown] = useState<number>(Math.min(BATCH, total));
  useEffect(() => {
    setShown(Math.min(BATCH, total));
    let frame: number = 0;
    let count: number = Math.min(BATCH, total);
    const step = (): void => {
      if (count >= total) return;
      count = Math.min(total, count + BATCH);
      setShown(count);
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [resetKey, total]);
  return shown;
}

function Stat({ value, label, tone }: { value: string; label: string; tone?: "add" | "del" }): JSX.Element {
  return (
    <div class={`stat ${tone ? `stat--${tone}` : ""}`}>
      <span class="stat__value">{value}</span>
      <span class="stat__label">{label}</span>
    </div>
  );
}

function CompareResult({ reply }: { reply: CompareReply }): JSX.Element {
  const shown: number = useProgressive(reply.blocks.length, reply);
  const s = reply.stats;
  const identical: boolean = s.added + s.removed + s.changedParagraphs === 0;
  return (
    <section class="stack enter-rise" aria-live="polite">
      <div class="results__summary">
        <div class="stat-row">
          <Stat value={`+${s.added}`} label="Đoạn thêm" tone="add" />
          <Stat value={`−${s.removed}`} label="Đoạn xoá" tone="del" />
          <Stat value={String(s.changedParagraphs)} label="Đoạn sửa" />
          <Stat value={`+${s.wordsAdded} / −${s.wordsRemoved}`} label="Từ" />
        </div>
        {!identical && (
          <Segmented
            label="Kiểu xem"
            value={layout.value}
            options={[
              ["unified", "Hợp nhất"],
              ["side", "Song song"],
            ]}
            onChange={(v) => (layout.value = v)}
          />
        )}
      </div>
      {identical ? (
        <EmptyState icon="check_circle" title="Hai bản giống nhau">
          Theo tuỳ chọn đang chọn, không có chỗ nào khác.
        </EmptyState>
      ) : (
        <div class="cmp-list">
          {layout.value === "side" && (
            <div class="cmp-row cmp-row--side cmp-row--head">
              <span title={fileA.value ?? ""}>A · {baseName(fileA.value ?? "")}</span>
              <span title={fileB.value ?? ""}>B · {baseName(fileB.value ?? "")}</span>
            </div>
          )}
          {reply.blocks.slice(0, shown).map((block, i) => (
            <BlockRow key={i} block={block} index={i} />
          ))}
          {shown < reply.blocks.length && <Skeleton rows={2} />}
        </div>
      )}
    </section>
  );
}

function CompareTab(): JSX.Element {
  const [busy, setBusy] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  const o = options.value;
  useDrop((paths) => {
    const files: string[] = paths.filter(accepted);
    if (files.length === 0) {
      toast("Chỉ nhận tệp Word, Excel, TXT/MD hoặc PDF.");
      return;
    }
    result.value = null;
    if (files.length >= 2) {
      fileA.value = files[0]!;
      fileB.value = files[1]!;
    } else if (fileA.value === null) fileA.value = files[0]!;
    else fileB.value = files[0]!;
  });
  const ready: boolean = fileA.value !== null && fileB.value !== null && !busy;
  const args = (): Record<string, unknown> => ({ a: fileA.value, b: fileB.value, granularity: o.granularity, ignoreCase: o.ignoreCase, ignoreSpace: o.ignoreSpace });
  const run = async (): Promise<void> => {
    setBusy(true);
    setError(null);
    result.value = null;
    try {
      result.value = await tool<CompareReply>("compare_run", args());
    } catch (e: unknown) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const exportDoc = async (): Promise<void> => {
    if (fileB.value === null) return;
    const out: string | null = await pickSave(comparisonPath(fileB.value), ["docx"], "Word");
    if (out === null) return;
    setBusy(true);
    setError(null);
    try {
      const reply = await tool<{ output: string }>("compare_export", { ...args(), author: o.author.trim() === "" ? "Workbee" : o.author, out });
      toast(`Đã xuất ${baseName(reply.output)}: mở bằng Word để Chấp nhận/Từ chối từng chỗ`, { label: "Mở thư mục", run: () => void reveal(reply.output) }, 7000);
    } catch (e: unknown) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  // Đủ hai bản (hoặc đổi tuỳ chọn) thì so sánh ngay, không bắt bấm thêm.
  useEffect(() => {
    if (fileA.value === null || fileB.value === null) return;
    const timer: number = window.setTimeout(() => void run(), 250);
    return () => window.clearTimeout(timer);
  }, [fileA.value, fileB.value, o.granularity, o.ignoreCase, o.ignoreSpace]);
  const pick = (setter: (p: string | null) => void) => (path: string | null) => {
    setter(path);
    result.value = null;
  };
  return (
    <>
      <Panel title="Hai bản cần so sánh" description="Bản A là bản cũ, bản B là bản mới. Kéo thả hai tệp vào cửa sổ cũng được.">
        <div class="cmp-slots">
          <SingleFile label="Bản A (cũ)" value={fileA.value} extensions={EXTENSIONS} onChange={pick((p) => (fileA.value = p))} />
          <div class="cmp-swap">
            <IconButton
              icon="swap_horiz"
              label="Đổi chỗ A và B"
              disabled={fileA.value === null && fileB.value === null}
              onClick={() => {
                [fileA.value, fileB.value] = [fileB.value, fileA.value];
                result.value = null;
              }}
            />
          </div>
          <SingleFile label="Bản B (mới)" value={fileB.value} extensions={EXTENSIONS} onChange={pick((p) => (fileB.value = p))} />
        </div>
      </Panel>
      <Panel title="Tuỳ chọn">
        <div class="stack">
          <div class="form-grid" style={{ alignItems: "end" }}>
            <div class="field">
              <span class="field__label">So theo</span>
              <Segmented
                label="So theo"
                value={o.granularity}
                options={[
                  ["word", "Từng từ"],
                  ["char", "Từng ký tự"],
                ]}
                onChange={(v) => (options.value = { ...o, granularity: v })}
              />
            </div>
            <TextInput label="Tên người sửa khi xuất bản theo dõi thay đổi" value={o.author} onInput={(v) => (options.value = { ...o, author: v })} />
          </div>
          <div class="switch-list">
            <Switch label="Không phân biệt chữ hoa, thường" checked={o.ignoreCase} onChange={(v) => (options.value = { ...o, ignoreCase: v })} />
            <Switch label="Bỏ qua khác biệt khoảng trắng" checked={o.ignoreSpace} onChange={(v) => (options.value = { ...o, ignoreSpace: v })} />
          </div>
          <p class="t-body-sm muted">Bản so sánh là tệp Word theo bản B, đánh dấu chèn/xoá bằng Theo dõi thay đổi thật. Phần thân văn bản được đánh dấu; đầu/chân trang chỉ hiện trong kết quả xem ở đây.</p>
        </div>
      </Panel>
      {error && (
        <Notice tone="error" onClose={() => setError(null)}>
          {error}
        </Notice>
      )}
      {busy && result.value === null && (
        <Panel>
          <Skeleton rows={5} />
        </Panel>
      )}
      {result.value !== null && result.value.stats.added + result.value.stats.removed + result.value.stats.changedParagraphs > 0 && <ExplainPanel />}
      {result.value !== null && <CompareResult reply={result.value} />}
      <ActionBar owner="compare" note={fileA.value === null || fileB.value === null ? "Chọn đủ bản A và bản B — so sánh chạy ngay khi đủ." : null}>
        <Button variant="outlined" icon="track_changes" disabled={!ready} onClick={() => void exportDoc()}>
          Xuất bản so sánh (theo dõi thay đổi)
        </Button>
        <Button variant="filled" icon="difference" disabled={!ready} onClick={() => void run()}>
          So sánh lại
        </Button>
      </ActionBar>
    </>
  );
}

function fmt(n: number | null | undefined): string {
  return n === null || n === undefined ? "—" : n.toLocaleString("vi-VN");
}

function CountTab(): JSX.Element {
  const files = filesOf("compare-count");
  const [busy, setBusy] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  const paths: string[] = files.value.filter((f) => accepted(f.path)).map((f) => f.path);
  const run = async (): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      counts.value = await tool<CountReply>("count_run", { paths });
    } catch (e: unknown) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const reply: CountReply | null = counts.value;
  const notes: string[] = reply ? [...new Set(reply.items.map((i) => i.note).filter((n): n is string => n !== undefined))] : [];
  return (
    <>
      <Panel title="Tệp cần đếm" description="Đếm số từ, ký tự (có và không khoảng trắng), đoạn, dòng cho Word, Excel, TXT, PDF.">
        <div class="stack">
          <FilePicker list={files} extensions={EXTENSIONS} folders={false} accepts={(f) => accepted(f.path)} />
          <div class="row">
            <Button variant="filled" icon="numbers" disabled={busy || paths.length === 0} onClick={() => void run()}>
              Đếm
            </Button>
          </div>
        </div>
      </Panel>
      {error && (
        <Notice tone="error" onClose={() => setError(null)}>
          {error}
        </Notice>
      )}
      {busy && (
        <Panel>
          <Skeleton rows={3} />
        </Panel>
      )}
      {!busy && reply !== null && (
        <Panel title="Kết quả đếm">
          <div class="table-scroll enter-rise">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Tệp</th>
                  <th class="num">Từ</th>
                  <th class="num">Ký tự</th>
                  <th class="num">Không khoảng trắng</th>
                  <th class="num">Đoạn</th>
                  <th class="num">Dòng</th>
                  <th class="num">Trang</th>
                </tr>
              </thead>
              <tbody>
                {reply.items.map((item, i) => (
                  <tr key={item.path} class={item.ok ? "" : "is-failed"} style={{ animationDelay: `${Math.min(i, 10) * 25}ms` }}>
                    <td title={item.error ?? item.note ?? item.path}>{baseName(item.path)}</td>
                    {item.ok ? (
                      [item.words, item.chars, item.charsNoSpaces, item.paragraphs, item.lines, item.pages].map((v, j) => (
                        <td key={j} class="num">
                          {fmt(v)}
                        </td>
                      ))
                    ) : (
                      <td colSpan={6}>{item.error ?? "Lỗi"}</td>
                    )}
                  </tr>
                ))}
                {reply.items.length > 1 && (
                  <tr class="is-total">
                    <td>Tổng</td>
                    {[reply.total.words, reply.total.chars, reply.total.charsNoSpaces, reply.total.paragraphs, reply.total.lines, reply.total.pages].map((v, j) => (
                      <td key={j} class="num">
                        {fmt(v)}
                      </td>
                    ))}
                  </tr>
                )}
              </tbody>
            </table>
          </div>
          {notes.map((n) => (
            <p key={n} class="t-body-sm muted" style={{ marginTop: "12px" }}>
              {n}
            </p>
          ))}
        </Panel>
      )}
    </>
  );
}


/** Giải thích ý nghĩa các thay đổi bằng trợ lý AI (số liệu, thời hạn, trách nhiệm đổi gì). */
function ExplainPanel(): JSX.Element {
  const status = useAiStatus();
  const busy: boolean = job.value?.running === true;
  const suggested = status ? suggestedAssistant(status) : undefined;
  return (
    <Panel
      title="Ý nghĩa các thay đổi"
      description="Trợ lý đọc các chỗ khác nhau, tóm lại số liệu, thời hạn, trách nhiệm nào đổi và cần chú ý gì."
      actions={
        hasNeed(status, "assistant") ? (
          <Button variant="tonal" icon="wand_stars" disabled={busy} onClick={() => void runAi("compare-ai", "Giải thích thay đổi", "ai_diff", { a: fileA.value, b: fileB.value })}>
            Giải thích bằng AI
          </Button>
        ) : suggested ? (
          <Button variant="text" icon="download" disabled={busy} onClick={() => void installPack(suggested.id)}>
            Tải {suggested.name} để dùng
          </Button>
        ) : undefined
      }
    >
      {job.value?.owner === "compare-ai" && <AiOutput owner="compare-ai" empty="" saveName="giai-thich-thay-doi" />}
    </Panel>
  );
}

export function ComparePage({ meta }: { meta: PageMeta }): JSX.Element {
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <Tabs
        value={tab.value}
        tabs={[
          ["compare", "So sánh hai bản", "difference"],
          ["count", "Đếm từ", "numbers"],
        ]}
        onChange={(v) => (tab.value = v)}
      />
      <div class="stack stack--lg enter-fade" key={tab.value}>
        {tab.value === "compare" ? <CompareTab /> : <CountTab />}
      </div>
    </div>
  );
}
