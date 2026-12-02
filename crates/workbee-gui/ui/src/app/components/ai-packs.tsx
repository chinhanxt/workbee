// Danh sách gói AI trong Cài đặt: tải / xoá từng gói, tiến độ tải, gói khuyên dùng cho máy này.
import type { JSX } from "preact";
import { useState } from "preact/hooks";
import { aiStatus, installPack, PACK_OWNER, removePack, size, type PackStatus } from "../lib/ai";
import { errorText } from "../lib/ipc";
import { job } from "../lib/job";
import { toast } from "../lib/store";
import { PackProgress, useAiStatus } from "./ai";
import { Button, Dialog, Icon, Notice, Skeleton } from "./ui";

function PackRow({ pack, index }: { pack: PackStatus; index: number }): JSX.Element {
  const [confirm, setConfirm] = useState<boolean>(false);
  const busy: boolean = job.value?.running === true;
  const installingThis: boolean = job.value?.owner === PACK_OWNER && job.value.running && job.value.title.includes(pack.name);
  return (
    <div class="set-item ai-pack" style={{ animationDelay: `${index * 40}ms` }}>
      <span class={`ai-pack__icon ${pack.installed ? "ai-pack__icon--on" : ""}`}>
        <Icon name={pack.id === "listener" ? "graphic_eq" : "wand_stars"} />
      </span>
      <div class="set-item__text">
        <span class="row t-label">
          {pack.name}
          {pack.recommended && !pack.installed && <span class="chip chip--selected ai-pack__chip">Hợp máy này</span>}
        </span>
        <span class="t-body-sm muted">{pack.purpose}</span>
        <span class="t-body-sm subtle">
          {size(pack.diskBytes)} · hợp máy từ {pack.minRamGb} GB RAM{pack.note ? ` · ${pack.note}` : ""}
        </span>
        {installingThis && <PackProgress />}
      </div>
      {pack.installed ? (
        <Button variant="text" small icon="delete" disabled={busy} onClick={() => setConfirm(true)}>
          Xoá
        </Button>
      ) : (
        <Button variant={pack.recommended ? "filled" : "tonal"} small icon="download" disabled={busy || !pack.available} onClick={() => void installPack(pack.id)}>
          {pack.downloadBytes < pack.diskBytes ? "Tải tiếp" : "Tải"}
        </Button>
      )}
      <Dialog
        open={confirm}
        title={`Xoá ${pack.name}?`}
        onClose={() => setConfirm(false)}
        actions={
          <>
            <Button onClick={() => setConfirm(false)}>Huỷ</Button>
            <Button
              variant="filled"
              onClick={() => {
                setConfirm(false);
                void removePack(pack.id)
                  .then(() => toast(`Đã xoá ${pack.name}, trả lại ${size(pack.diskBytes)} ổ đĩa`))
                  .catch((e: unknown) => toast(errorText(e)));
              }}
            >
              Xoá
            </Button>
          </>
        }
      >
        Giải phóng {size(pack.diskBytes)} ổ đĩa. Muốn dùng lại thì bấm Tải.
      </Dialog>
    </div>
  );
}

export function AiPackList(): JSX.Element {
  const status = useAiStatus();
  if (status === null) return <Skeleton rows={3} />;
  const error: string | null = job.value?.owner === PACK_OWNER && !job.value.running ? job.value.error : null;
  return (
    <div class="stack stack--sm">
      <div class="set-list">
        {status.packs.map((pack, i) => (
          <PackRow key={pack.id} pack={pack} index={i} />
        ))}
      </div>
      {status.ramGb !== null && <p class="t-body-sm subtle">Máy này có {status.ramGb} GB RAM.</p>}
      {error && <Notice tone="error">{error}</Notice>}
      {aiStatus.value === null && <Skeleton rows={1} />}
    </div>
  );
}
