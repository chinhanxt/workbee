// Sàng lọc CV bằng AI: rút tiêu chí từ tin tuyển dụng (sửa được), chấm từng CV theo từng tiêu chí kèm câu trích
// làm bằng chứng, xếp hạng ra Excel. AI không xét giới tính, tuổi, quê quán, ngoại hình. Lõi: crates/workbee-ai/src/cv.rs.
import "../design/pages-ai.css";
import "../design/pages-docs.css";
import type { JSX } from "preact";
import { signal } from "@preact/signals";
import { AiGate } from "../components/ai";
import { ActionBar, JobResults } from "../components/feedback";
import { filesOf, FilePicker } from "../components/files";
import { Button, Icon, IconButton, Notice, PageHead, Panel, TextInput } from "../components/ui";
import { reveal } from "../lib/ipc";
import { job, runAi } from "../lib/job";
import type { PageMeta } from "./registry";

interface Criterion {
  text: string;
  must: boolean;
}

interface Check {
  criterion: string;
  must: boolean;
  verdict: "met" | "missing" | "unclear";
  evidence: string;
}

interface Candidate {
  file: string;
  name: string;
  phone: string;
  email: string;
  years: number | null;
  score: number;
  mustOk: boolean;
  checks: Check[];
  summary: string;
}

const OWNER = "ai-cv";
const EXT: readonly string[] = ["pdf", "docx", "doc", "odt", "txt", "png", "jpg", "jpeg"];
const position = signal<string>("");
const requirements = signal<string>("");
const criteria = signal<Criterion[]>([]);
const result = signal<{ candidates: Candidate[]; output: string } | null>(null);
const open = signal<string | null>(null);

const VERDICT: Record<Check["verdict"], [string, string]> = {
  met: ["Đạt", "cv-met"],
  missing: ["Không đạt", "cv-miss"],
  unclear: ["Chưa rõ", "cv-unclear"],
};

function CriteriaEditor(): JSX.Element {
  const update = (i: number, patch: Partial<Criterion>): void => {
    criteria.value = criteria.value.map((c, k) => (k === i ? { ...c, ...patch } : c));
  };
  return (
    <div class="stack">
      {criteria.value.map((c, i) => (
        <div key={i} class="cv-crit">
          <button type="button" class={`chip interactive ${c.must ? "chip--selected" : ""}`} title="Bấm để đổi bắt buộc / ưu tiên" onClick={() => update(i, { must: !c.must })}>
            {c.must && <Icon name="check" />}
            {c.must ? "Bắt buộc" : "Ưu tiên"}
          </button>
          <textarea class="textarea cv-crit__text" rows={2} value={c.text} onInput={(e) => update(i, { text: e.currentTarget.value })} />
          <IconButton icon="close" label="Bỏ tiêu chí" onClick={() => (criteria.value = criteria.value.filter((_, k) => k !== i))} />
        </div>
      ))}
      <div>
        <Button variant="text" small icon="add" onClick={() => (criteria.value = [...criteria.value, { text: "", must: false }])}>
          Thêm tiêu chí
        </Button>
      </div>
    </div>
  );
}

function Summary({ list, output }: { list: Candidate[]; output: string }): JSX.Element {
  return (
    <Notice tone="success" action={<Button variant="text" small icon="folder_open" onClick={() => void reveal(output)}>Mở Excel</Button>}>
      Đã xếp hạng {list.length} CV: {list.filter((c) => c.mustOk).length} đạt đủ tiêu chí bắt buộc. Bảng xếp hạng ở dưới; bấm từng người để xem bằng chứng.
    </Notice>
  );
}

function Ranking({ list }: { list: Candidate[] }): JSX.Element {
  const musts: number = criteria.value.filter((c) => c.must).length;
  return (
    <div class="stack enter-fade">
      <div class="table-scroll">
        <table class="data-table cv-table">
          <colgroup>
            <col style={{ width: "48px" }} />
            <col />
            <col style={{ width: "200px" }} />
            <col style={{ width: "110px" }} />
            <col style={{ width: "130px" }} />
          </colgroup>
          <thead>
            <tr>
              <th>#</th>
              <th>Ứng viên</th>
              <th>Điểm</th>
              <th>Đạt bắt buộc</th>
              <th>Kinh nghiệm</th>
            </tr>
          </thead>
          <tbody>
            {list.map((c, i) => {
              const met = c.checks.filter((k) => k.must && k.verdict === "met").length;
              const isOpen = open.value === c.file;
              return [
                  <tr key={c.file} class={`cv-row ${c.mustOk ? "" : "cv-row--weak"}`} onClick={() => (open.value = isOpen ? null : c.file)}>
                    <td>{i + 1}</td>
                    <td>
                      <b>{c.name}</b>
                      <div class="t-body-sm muted">{[c.phone, c.email].filter(Boolean).join(" · ")}</div>
                    </td>
                    <td class="num">
                      <div class="xc-share">
                        <span style={{ width: `${Math.max(2, c.score)}%` }} />
                        <em>{c.score}</em>
                      </div>
                    </td>
                    <td class={`num ${c.mustOk ? "cv-met" : "cv-miss"}`}>
                      {met}/{musts}
                    </td>
                    <td class="num">{c.years === null ? "—" : `${c.years.toLocaleString("vi-VN")} năm`}</td>
                  </tr>,
                  isOpen && (
                    <tr key={`${c.file}-d`} class="cv-detail">
                      <td colSpan={5}>
                        {c.summary && <p class="t-body">{c.summary}</p>}
                        <ul class="cv-checks">
                          {c.checks.map((k) => (
                            <li key={k.criterion}>
                              <span class={`cv-tag ${VERDICT[k.verdict][1]}`}>{VERDICT[k.verdict][0]}</span>
                              <span>
                                {k.criterion}
                                {k.must && <span class="subtle"> (bắt buộc)</span>}
                                {k.evidence && <q class="t-body-sm muted">{k.evidence}</q>}
                              </span>
                            </li>
                          ))}
                        </ul>
                      </td>
                    </tr>
                  ),
              ];
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}

export function AiCvPage({ meta }: { meta: PageMeta }): JSX.Element {
  const files = filesOf(OWNER);
  const busy: boolean = job.value?.running === true;
  const crit: Criterion[] = criteria.value.filter((c) => c.text.trim() !== "");
  const extract = async (): Promise<void> => {
    const r = await runAi<{ criteria: Criterion[] }>(OWNER, "Rút tiêu chí", "ai_cv_criteria", { requirements: requirements.value });
    if (r) criteria.value = r.criteria;
  };
  const screen = async (): Promise<void> => {
    result.value = null;
    open.value = null;
    const r = await runAi<{ candidates: Candidate[]; output: string }>(OWNER, "Sàng lọc CV", "ai_cv_screen", {
      files: files.value.map((f) => f.path),
      criteria: crit,
      position: position.value,
    });
    if (r) result.value = r;
  };
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <AiGate need="assistant">
        <div class="ai-split">
          <div class="stack">
            <Panel title="1. Vị trí tuyển" description="Dán tin tuyển dụng / mô tả công việc, bấm Rút tiêu chí.">
              <div class="stack">
                <TextInput label="Tên vị trí" value={position.value} placeholder="Kế toán tổng hợp" onInput={(v) => (position.value = v)} />
                <textarea class="textarea ai-source" placeholder="Yêu cầu bắt buộc: tối thiểu 3 năm… Ưu tiên: …" value={requirements.value} onInput={(e) => (requirements.value = e.currentTarget.value)} />
                <div>
                  <Button variant="tonal" icon="wand_stars" disabled={busy || requirements.value.trim().length < 20} onClick={() => void extract()}>
                    Rút tiêu chí
                  </Button>
                </div>
              </div>
            </Panel>
            <Panel title="2. Tiêu chí chấm" description="Sửa câu chữ, bấm nhãn để đổi Bắt buộc / Ưu tiên. Bắt buộc nặng gấp đôi.">
              {criteria.value.length === 0 ? <p class="t-body-sm muted">Chưa có tiêu chí: rút từ tin tuyển dụng hoặc thêm tay.</p> : null}
              <CriteriaEditor />
            </Panel>
            <Panel title="3. CV ứng viên" description="PDF, Word hoặc ảnh chụp CV; chọn được cả thư mục.">
              <FilePicker list={files} extensions={EXT} folders={true} title="Kéo thả CV hoặc thư mục CV vào đây" />
            </Panel>
          </div>
          <div class="stack ai-side">
            {result.value ? (
              <Summary list={result.value.candidates} output={result.value.output} />
            ) : (
              <Panel title="Kết quả">
                <div class="ai-empty">
                  <span class="ai-empty__art" aria-hidden="true">
                    <Icon name="person_search" />
                  </span>
                  <p class="t-body">Bảng xếp hạng ứng viên hiện ở đây.</p>
                  <p class="ai-empty__note t-body-sm">
                    <Icon name="lock" />
                    CV không gửi ra ngoài; AI không xét giới tính, tuổi, quê quán, ngoại hình.
                  </p>
                </div>
              </Panel>
            )}
            <JobResults owner={OWNER} />
          </div>
        </div>
        {result.value && (
          <Panel title="Bảng xếp hạng" description="Đạt đủ tiêu chí bắt buộc xếp trước, rồi theo điểm. Điểm: bắt buộc nặng gấp đôi; Đạt 1, Chưa rõ 0,3, Không đạt 0.">
            <Ranking list={result.value.candidates} />
          </Panel>
        )}
        <ActionBar owner={OWNER} note={crit.length === 0 ? "Cần tiêu chí." : files.value.length === 0 ? "Chọn CV." : "Kết quả để tham khảo; người tuyển dụng quyết định."}>
          <Button variant="filled" icon="person_search" disabled={busy || crit.length === 0 || files.value.length === 0} onClick={() => void screen()}>
            Sàng lọc CV
          </Button>
        </ActionBar>
      </AiGate>
    </div>
  );
}
