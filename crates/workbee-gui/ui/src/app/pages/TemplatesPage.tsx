// Mẫu văn bản: chọn loại văn bản, điền thông tin cơ quan, xem trước trang A4 rồi tạo tệp Word đúng thể thức NĐ30.
import "../design/pages-admin.css";
import type { JSX } from "preact";
import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { pickRemembered, QUYEN_HAN, TEMPLATE_FIELD_LABELS } from "../../views/admin-logic";
import { ActionBar } from "../components/feedback";
import { Button, Notice, PageHead, Panel, Select, Skeleton, TextInput, ToolGlyph, ripple } from "../components/ui";
import type { IconName } from "../icons";
import { baseName, errorText, pickSave, reveal, tool } from "../lib/ipc";
import { toast } from "../lib/store";
import { authorityLines, dateText, dots, numberLine, recipients, titleBlock } from "./admin-preview";
import type { PageMeta } from "./registry";

interface TemplateInfo {
  id: string;
  name: string;
  abbr: string;
  fields: string[];
}

const OWNER = "templates";
const STORAGE_KEY = "workbee.mau-van-ban.co-quan";

function remembered(): Record<string, string> {
  try {
    const raw: string | null = window.localStorage.getItem(STORAGE_KEY);
    return raw === null ? {} : (JSON.parse(raw) as Record<string, string>);
  } catch {
    return {};
  }
}

const list = signal<TemplateInfo[] | null>(null);
const selected = signal<string>("quyet-dinh");
const values = signal<Record<string, string>>(remembered());

/** Icon riêng cho từng loại văn bản. */
const TEMPLATE_ICON: Record<string, IconName> = {
  "quyet-dinh": "approval",
  "cong-van": "mail",
  "to-trinh": "assignment",
  "bao-cao": "article",
  "ke-hoach": "event",
  "thong-bao": "notifications",
  "bien-ban": "receipt_long",
  "giay-moi": "contract",
  "giay-gioi-thieu": "badge",
  "hop-dong": "signature",
};

/** Thứ tự ô nhập: cơ quan → số, ngày → nội dung → người ký. */
const FIELD_ORDER: readonly string[] = ["coQuanChuQuan", "coQuanBanHanh", "vietTatCoQuan", "so", "diaDanh", "ngay", "trichYeu", "kinhGui", "nguoiKy", "chucVu", "quyenHan"];

function Paper({ info, v }: { info: TemplateInfo; v: Record<string, string> }): JSX.Element {
  const title = titleBlock(info.id, info.name, v["trichYeu"]);
  const ph = (value: string | undefined, fallback: string): JSX.Element =>
    (value ?? "").trim() === "" ? <span class="placeholder">{fallback}</span> : <>{value}</>;
  const lines: string[] = authorityLines(v);
  return (
    <div class="paper" aria-label={`Xem trước ${info.name}`}>
      <div class="paper__head">
        <div>
          {(v["coQuanChuQuan"] ?? "").trim() !== "" && <div class="paper__agency-top">{v["coQuanChuQuan"]}</div>}
          <span class="paper__agency">{ph(v["coQuanBanHanh"], "TÊN CƠ QUAN, TỔ CHỨC")}</span>
          <div class="paper__number">{numberLine(info.abbr, v["so"], v["vietTatCoQuan"])}</div>
          {info.id === "cong-van" && <div class="paper__vv">V/v {ph(v["trichYeu"], "trích yếu nội dung công văn")}</div>}
        </div>
        <div>
          <div class="paper__nation">CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM</div>
          <span class="paper__motto">Độc lập - Tự do - Hạnh phúc</span>
          <div class="paper__place">
            {dots(v["diaDanh"], "...")}, {dateText(v["ngay"] ?? "")}
          </div>
        </div>
      </div>
      {title && (
        <>
          <div class="paper__title">{title.title}</div>
          {title.summary !== "" && <div class="paper__summary">{title.summary}</div>}
        </>
      )}
      {info.fields.includes("kinhGui") && <div class="paper__to">Kính gửi: {ph(v["kinhGui"], "......................................")}</div>}
      <div class="paper__body">
        {[96, 100, 88, 100, 72, 100, 94, 60].map((w, i) => (
          <div key={i} class="paper__line" style={{ width: `${w}%` }} />
        ))}
      </div>
      <div class="paper__foot">
        <div class="paper__recipients">
          <strong>Nơi nhận:</strong>
          {recipients(info.id).map((r) => (
            <div key={r}>{r}</div>
          ))}
        </div>
        <div class="paper__sign">
          {lines.map((l) => (
            <div key={l}>{l}</div>
          ))}
          <div class="paper__sign-name">{ph(v["nguoiKy"], "Họ và tên")}</div>
        </div>
      </div>
    </div>
  );
}

export function TemplatesPage({ meta }: { meta: PageMeta }): JSX.Element {
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState<boolean>(false);
  useEffect(() => {
    if (list.value === null) {
      void tool<TemplateInfo[]>("template_list", {})
        .then((l) => (list.value = l))
        .catch((e: unknown) => {
          setError(errorText(e));
          list.value = [];
        });
    }
  }, []);

  const templates: TemplateInfo[] | null = list.value;
  const info: TemplateInfo | undefined = templates?.find((t) => t.id === selected.value) ?? templates?.[0];
  const v: Record<string, string> = values.value;
  const set = (key: string, value: string): void => {
    values.value = { ...values.value, [key]: value };
  };

  const create = async (): Promise<void> => {
    if (!info) return;
    const path: string | null = await pickSave(`${info.name}.docx`, ["docx"], "Văn bản Word");
    if (path === null) return;
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(pickRemembered(values.value)));
    } catch {
      // Không lưu được thì lần sau điền lại; không ảnh hưởng việc tạo tệp.
    }
    setCreating(true);
    setError(null);
    try {
      const res = await tool<{ output: string }>("template_create", { id: info.id, values: values.value, outPath: path });
      toast(`Đã tạo ${baseName(res.output)}`, { label: "Mở thư mục", run: () => void reveal(res.output) });
    } catch (e: unknown) {
      setError(errorText(e));
    } finally {
      setCreating(false);
    }
  };

  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      {error && (
        <Notice tone="error" onClose={() => setError(null)}>
          {error}
        </Notice>
      )}
      <Panel title="Loại văn bản">
        {templates === null ? (
          <Skeleton rows={2} />
        ) : (
          <div class="template-grid">
            {templates.map((t, i) => (
              <button
                key={t.id}
                type="button"
                class="template-card interactive"
                aria-pressed={t.id === info?.id}
                style={{ animationDelay: `${Math.min(i, 10) * 25}ms` }}
                onPointerDown={ripple}
                onClick={() => (selected.value = t.id)}
              >
                <ToolGlyph icon={TEMPLATE_ICON[t.id] ?? "description"} tone="purple" small />
                <span style={{ minWidth: 0 }}>
                  <span class="t-label" style={{ display: "block" }}>
                    {t.name}
                  </span>
                  <span class="template-card__abbr">{t.abbr !== "" ? t.abbr : "Không ghi tên loại"}</span>
                </span>
              </button>
            ))}
          </div>
        )}
      </Panel>
      {info && (
        <div class="template-layout enter-fade" key={info.id}>
          <Panel title={info.name} description="Ô để trống thành chỗ “......” để điền sau. Thông tin cơ quan và người ký được nhớ cho lần sau.">
            <div class="form-grid form-grid--wide">
              {FIELD_ORDER.filter((k) => info.fields.includes(k)).map((key) =>
                key === "quyenHan" ? (
                  <Select key={key} label={TEMPLATE_FIELD_LABELS[key] ?? key} value={v[key] ?? ""} options={QUYEN_HAN} onChange={(x) => set(key, x)} />
                ) : (
                  <TextInput
                    key={key}
                    label={TEMPLATE_FIELD_LABELS[key] ?? key}
                    value={v[key] ?? ""}
                    placeholder={key === "ngay" ? "dd/mm/yyyy" : undefined}
                    class={key === "trichYeu" || key === "kinhGui" ? "span-all" : undefined}
                    onInput={(x) => set(key, x)}
                  />
                ),
              )}
            </div>
          </Panel>
          <div class="paper-wrap">
            <Paper info={info} v={v} />
          </div>
        </div>
      )}
      <ActionBar owner={OWNER} note="Khổ A4, lề 2/2/3/2 cm, Times New Roman 14, số trang giữa đầu trang.">
        <Button variant="filled" icon="edit_document" disabled={!info || creating} onClick={() => void create()}>
          {info ? `Tạo ${info.name}` : "Tạo văn bản"}
        </Button>
      </ActionBar>
    </div>
  );
}
