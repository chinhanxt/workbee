// Tạo mã QR: chuyển khoản VietQR (mọi app ngân hàng quét được), Wi-Fi, đường link, danh thiếp.
// Xem trước ngay khi gõ; lưu PNG có chú thích tiếng Việt hoặc SVG để in sắc nét. Lõi: crates/workbee-office/src/qr.rs.
import "../design/pages-ai.css";
import type { JSX } from "preact";
import { useEffect, useRef } from "preact/hooks";
import { signal } from "@preact/signals";
import { Button, Field, Icon, Notice, NumberInput, PageHead, Panel, Segmented, Select, Switch, TextInput } from "../components/ui";
import { errorText, pickSave, reveal, tool } from "../lib/ipc";
import { toast } from "../lib/store";
import type { PageMeta } from "./registry";

type Kind = "bank" | "wifi" | "text" | "vcard";

interface Bank {
  bin: string;
  short: string;
  name: string;
}

interface QrResult {
  payload: string;
  preview: string;
  saved: string | null;
  lines: string[];
}

const kind = signal<Kind>("bank");
const banks = signal<Bank[]>([]);
const form = signal<Record<string, string | number | boolean>>({ bank: "970436", security: "WPA" });
const caption = signal<string>("");
const result = signal<QrResult | null>(null);
const error = signal<string | null>(null);

const set = (k: string, v: string | number | boolean): void => {
  form.value = { ...form.value, [k]: v };
};
const str = (k: string): string => String(form.value[k] ?? "");

function args(): Record<string, unknown> {
  const f = form.value;
  const amount = Number(f.amount ?? 0);
  return { ...f, kind: kind.value, amount: amount > 0 ? amount : null, caption: caption.value };
}

const HINT: Record<Kind, string> = {
  bank: "Khách mở app ngân hàng bất kỳ, quét là điền sẵn số tài khoản, số tiền, nội dung (chuẩn VietQR/NAPAS 247).",
  wifi: "Khách quét bằng camera điện thoại là vào mạng, không cần đọc mật khẩu.",
  text: "Đường link (form đăng ký, trang web, tài liệu) hoặc một đoạn chữ.",
  vcard: "Quét là lưu ngay vào danh bạ: tên, chức vụ, công ty, điện thoại, email.",
};

function BankForm(): JSX.Element {
  return (
    <div class="form-grid">
      <Select label="Ngân hàng" value={str("bank")} options={banks.value.map((b) => [b.bin, `${b.short} — ${b.name}`] as const)} onChange={(v) => set("bank", v)} />
      <TextInput label="Số tài khoản" value={str("account")} mono placeholder="0123456789" onInput={(v) => set("account", v)} />
      <TextInput label="Tên chủ tài khoản" value={str("accountName")} placeholder="Nguyễn Văn An" hint="Chỉ in dưới mã để khách đối chiếu." onInput={(v) => set("accountName", v)} />
      <NumberInput label="Số tiền (để 0 nếu khách tự nhập)" value={Number(form.value.amount ?? 0)} min={0} step={1000} unit="đ" onInput={(v) => set("amount", Math.max(0, Math.round(v)))} />
      <TextInput label="Nội dung chuyển khoản" value={str("message")} placeholder="Thanh toan don 12" hint="Tự bỏ dấu, tối đa 50 ký tự (ngân hàng không nhận dấu)." onInput={(v) => set("message", v)} />
    </div>
  );
}

function WifiForm(): JSX.Element {
  return (
    <div class="stack">
      <div class="form-grid">
        <TextInput label="Tên Wi-Fi" value={str("ssid")} placeholder="Quán Cà Phê Gió" onInput={(v) => set("ssid", v)} />
        <TextInput label="Mật khẩu" value={str("password")} onInput={(v) => set("password", v)} />
      </div>
      <Segmented
        label="Bảo mật"
        value={str("security") as "WPA" | "WEP" | "nopass"}
        options={[
          ["WPA", "WPA/WPA2 (phổ biến)"],
          ["WEP", "WEP"],
          ["nopass", "Không mật khẩu"],
        ]}
        onChange={(v) => set("security", v)}
      />
      <Switch checked={form.value.hidden === true} onChange={(v) => set("hidden", v)} label="Mạng ẩn" description="Bật nếu Wi-Fi không hiện tên trong danh sách." />
    </div>
  );
}

function VcardForm(): JSX.Element {
  const fields: readonly (readonly [string, string, string])[] = [
    ["name", "Họ và tên", "Lê Minh Châu"],
    ["title", "Chức vụ", "Trưởng phòng"],
    ["org", "Cơ quan / công ty", "Công ty Ong Thợ"],
    ["phone", "Điện thoại", "0912 345 678"],
    ["email", "Email", "chau@ongtho.vn"],
    ["website", "Trang web", "https://ongtho.vn"],
    ["address", "Địa chỉ", "12 Lê Lợi, Quận 1, TP.HCM"],
  ];
  return (
    <div class="form-grid">
      {fields.map(([k, label, ph]) => (
        <TextInput key={k} label={label} value={str(k)} placeholder={ph} onInput={(v) => set(k, v)} />
      ))}
    </div>
  );
}

export function QrPage({ meta }: { meta: PageMeta }): JSX.Element {
  const timer = useRef<number>(0);
  useEffect(() => {
    if (banks.value.length === 0) void tool<Bank[]>("qr_banks", {}).then((b) => (banks.value = b));
  }, []);
  // Xem trước ngay khi gõ (đợi 250 ms sau phím cuối).
  const snapshot = JSON.stringify(args());
  useEffect(() => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      tool<QrResult>("qr_make", args())
        .then((r) => {
          result.value = r;
          error.value = null;
        })
        .catch((e: unknown) => {
          result.value = null;
          error.value = errorText(e);
        });
    }, 250);
    return () => window.clearTimeout(timer.current);
  }, [snapshot]);
  const save = async (ext: "png" | "svg"): Promise<void> => {
    const base = kind.value === "bank" ? "ma-qr-chuyen-khoan" : kind.value === "wifi" ? "ma-qr-wifi" : kind.value === "vcard" ? "ma-qr-danh-thiep" : "ma-qr";
    const out = await pickSave(`${base}.${ext}`, [ext], ext === "png" ? "Ảnh PNG" : "Ảnh SVG");
    if (out === null) return;
    try {
      const r = await tool<QrResult>("qr_make", { ...args(), out });
      toast(`Đã lưu ${ext.toUpperCase()}`, { label: "Mở thư mục", run: () => void reveal(r.saved ?? out) });
    } catch (e: unknown) {
      toast(errorText(e));
    }
  };
  const r = result.value;
  return (
    <div class="page">
      <PageHead icon={meta.icon} tone={meta.tone} title={meta.title} description={meta.description} />
      <div class="ai-split">
        <div class="stack">
          <Panel title="Loại mã" description={HINT[kind.value]}>
            <Segmented
              label="Loại mã"
              value={kind.value}
              options={[
                ["bank", "Chuyển khoản"],
                ["wifi", "Wi-Fi"],
                ["text", "Đường link"],
                ["vcard", "Danh thiếp"],
              ]}
              onChange={(v) => (kind.value = v)}
            />
          </Panel>
          <Panel title="Thông tin">
            {kind.value === "bank" ? (
              <BankForm />
            ) : kind.value === "wifi" ? (
              <WifiForm />
            ) : kind.value === "vcard" ? (
              <VcardForm />
            ) : (
              <Field label="Đường link hoặc nội dung">
                <textarea class="textarea" rows={3} placeholder="https://…" value={str("text")} onInput={(e) => set("text", e.currentTarget.value)} />
              </Field>
            )}
          </Panel>
          <Panel title="Chú thích dưới mã" description="Để trống: Workbee tự viết theo thông tin trên. Gõ dấu - để không in chú thích.">
            <textarea class="textarea" rows={2} placeholder="Mỗi dòng một dòng chú thích" value={caption.value} onInput={(e) => (caption.value = e.currentTarget.value)} />
          </Panel>
        </div>
        <div class="stack ai-side">
          <Panel title="Xem trước">
            {r ? (
              <figure class="scan-preview qr-preview enter-fade">
                <img src={r.preview} alt="Mã QR" />
                <figcaption class="t-body-sm muted">Quét thử bằng điện thoại trước khi in.</figcaption>
              </figure>
            ) : (
              <div class="ai-empty">
                <span class="ai-empty__art" aria-hidden="true">
                  <Icon name="qr_code_2" />
                </span>
                <p class="t-body">{error.value ?? "Điền thông tin để thấy mã."}</p>
              </div>
            )}
            <div class="row" style={{ marginTop: "12px", justifyContent: "center" }}>
              <Button variant="filled" icon="download" disabled={!r} onClick={() => void save("png")}>
                Lưu ảnh PNG
              </Button>
              <Button variant="tonal" icon="download" disabled={!r} onClick={() => void save("svg")}>
                Lưu SVG (in sắc nét)
              </Button>
            </div>
          </Panel>
          {kind.value === "bank" && r && (
            <Notice tone="info">Mã {form.value.amount && Number(form.value.amount) > 0 ? "có sẵn số tiền (dùng một lần cho đơn này)" : "không ghi số tiền: in dán quầy, khách tự nhập số tiền"}.</Notice>
          )}
        </div>
      </div>
    </div>
  );
}
