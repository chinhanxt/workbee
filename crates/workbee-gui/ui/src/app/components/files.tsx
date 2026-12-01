// Chọn file: icon theo loại (màu Google Drive), vùng kéo thả, danh sách file đã chọn.
import type { JSX } from "preact";
import { useEffect } from "preact/hooks";
import { signal, type Signal } from "@preact/signals";
import { baseName, dirName, extensionOf, looksLikeDir, pickFiles, pickFolder } from "../lib/ipc";
import { dragOver, dropHandler } from "../lib/store";
import { Button, Icon, IconButton } from "./ui";

// ------------------------------------------------------------------ Icon loại file

type Kind = "word" | "excel" | "pdf" | "slides" | "image" | "text" | "folder" | "other";

export function kindOf(path: string, isDir: boolean = false): Kind {
  if (isDir) return "folder";
  const ext: string = extensionOf(path);
  if (["doc", "docx", "docm", "dot", "dotx", "dotm", "odt", "rtf"].includes(ext)) return "word";
  if (["xls", "xlsx", "xlsm", "xltx", "xltm", "xlam", "ods", "csv"].includes(ext)) return "excel";
  if (ext === "pdf") return "pdf";
  if (["ppt", "pptx", "pptm", "odp"].includes(ext)) return "slides";
  if (["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "avif"].includes(ext)) return "image";
  if (["txt", "md", "srt", "vtt", "html", "htm", "json"].includes(ext)) return "text";
  return "other";
}

const KIND_STYLE: Record<Kind, { color: string; letter: string }> = {
  word: { color: "var(--file-word)", letter: "W" },
  excel: { color: "var(--file-excel)", letter: "X" },
  pdf: { color: "var(--file-pdf)", letter: "P" },
  slides: { color: "var(--file-slides)", letter: "S" },
  image: { color: "var(--file-image)", letter: "" },
  text: { color: "var(--file-text)", letter: "" },
  folder: { color: "var(--file-folder)", letter: "" },
  other: { color: "var(--file-text)", letter: "" },
};

/** Icon loại file kiểu Google Drive: ô màu bo góc có ký hiệu trắng. */
export function FileIcon({ path, isDir = false }: { path: string; isDir?: boolean }): JSX.Element {
  const kind: Kind = kindOf(path, isDir);
  const { color, letter } = KIND_STYLE[kind];
  if (kind === "folder") {
    return (
      <svg class="file-icon" viewBox="0 0 24 24" aria-hidden="true">
        <path fill={color} d="M3 6.5A2.5 2.5 0 0 1 5.5 4h3.59a2 2 0 0 1 1.41.59L12 6h6.5A2.5 2.5 0 0 1 21 8.5v9a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-11Z" />
      </svg>
    );
  }
  return (
    <svg class="file-icon" viewBox="0 0 24 24" aria-hidden="true">
      <rect x="3" y="3" width="18" height="18" rx="3" fill={color} />
      {letter !== "" ? (
        <text x="12" y="16.5" text-anchor="middle" font-family="Roboto, sans-serif" font-weight="700" font-size="11" fill="#fff">
          {letter}
        </text>
      ) : kind === "image" ? (
        <path fill="#fff" d="M7 16.5 10 12.5l2.2 2.8 1.6-2 3.2 3.2H7Zm2-7.25a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5Z" />
      ) : (
        <path fill="#fff" d="M7.5 8h9v1.5h-9zm0 3.25h9v1.5h-9zm0 3.25h6v1.5h-6z" />
      )}
    </svg>
  );
}

/** Mô tả loại tệp cho người dùng: "Word, Excel hoặc PDF" thay vì danh sách đuôi tệp. */
export function describeExtensions(extensions: readonly string[]): string {
  const names: string[] = [];
  const add = (name: string): void => {
    if (!names.includes(name)) names.push(name);
  };
  for (const ext of extensions) {
    const kind: Kind = kindOf(`x.${ext}`);
    if (kind === "word") add(ext === "odt" || ext === "rtf" ? "văn bản" : "Word");
    else if (kind === "excel") add(ext === "csv" ? "CSV" : "Excel");
    else if (kind === "pdf") add("PDF");
    else if (kind === "slides") add("PowerPoint");
    else if (kind === "image") add("ảnh");
    else if (kind === "text") add(ext === "md" ? "văn bản .md" : "TXT");
    else add(`.${ext}`);
  }
  if (names.length <= 1) return names[0] ?? "tệp";
  return `${names.slice(0, -1).join(", ")} hoặc ${names[names.length - 1]}`;
}

// ------------------------------------------------------------------ Danh sách file theo trang

export interface PickedFile {
  path: string;
  isDir: boolean;
}

const lists: Map<string, Signal<PickedFile[]>> = new Map();

/** Danh sách file của một trang; giữ nguyên khi chuyển qua trang khác rồi quay lại. */
export function filesOf(key: string): Signal<PickedFile[]> {
  let list: Signal<PickedFile[]> | undefined = lists.get(key);
  if (list === undefined) {
    list = signal<PickedFile[]>([]);
    lists.set(key, list);
  }
  return list;
}

export function addFiles(list: Signal<PickedFile[]>, paths: readonly string[], isDir: boolean | null, multiple: boolean = true): void {
  const incoming: PickedFile[] = paths.map((path) => ({ path, isDir: isDir ?? looksLikeDir(path) }));
  if (!multiple) {
    list.value = incoming.slice(0, 1);
    return;
  }
  const seen: Set<string> = new Set(list.value.map((f) => f.path));
  list.value = [...list.value, ...incoming.filter((f) => !seen.has(f.path))];
}

/** Đăng ký nhận file kéo thả vào cửa sổ khi trang đang mở. */
export function useDrop(handler: ((paths: string[]) => void) | null): void {
  useEffect(() => {
    dropHandler.value = handler;
    return () => {
      if (dropHandler.value === handler) dropHandler.value = null;
    };
  }, [handler]);
}

// ------------------------------------------------------------------ Vùng chọn file

export function FilePicker(props: {
  list: Signal<PickedFile[]>;
  extensions: readonly string[];
  /** Lọc file dùng được; file không hợp bị làm mờ. */
  accepts?: (file: PickedFile) => boolean;
  folders?: boolean;
  multiple?: boolean;
  title?: string;
  hint?: string;
  /** Thứ tự quan trọng (gộp PDF): hiện nút lên/xuống. */
  orderable?: boolean;
}): JSX.Element {
  const { list } = props;
  const multiple: boolean = props.multiple ?? true;
  const files: PickedFile[] = list.value;
  useDrop((paths) => addFiles(list, paths, null, multiple));
  const move = (index: number, delta: number): void => {
    const next: PickedFile[] = [...list.value];
    const target: number = index + delta;
    if (target < 0 || target >= next.length) return;
    [next[index], next[target]] = [next[target]!, next[index]!];
    list.value = next;
  };
  const buttons = (
    <div class="row">
      <Button variant="tonal" icon="upload_file" onClick={() => void pickFiles(props.extensions, multiple).then((p) => addFiles(list, p, false, multiple))}>
        Chọn tệp
      </Button>
      {props.folders !== false && multiple && (
        <Button variant="outlined" icon="folder_open" onClick={() => void pickFolder().then((p) => p && addFiles(list, [p], true))}>
          Chọn thư mục
        </Button>
      )}
    </div>
  );
  if (files.length === 0) {
    return (
      <div class={`dropzone ${dragOver.value ? "dropzone--over" : ""}`}>
        <div class="dropzone__art">
          <Icon name="upload" />
        </div>
        <div class="stack stack--sm" style={{ alignItems: "center" }}>
          <p class="t-title">{props.title ?? "Kéo thả tệp vào đây"}</p>
          <p class="t-body muted">{props.hint ?? `Tệp ${describeExtensions(props.extensions)}`}</p>
        </div>
        {buttons}
      </div>
    );
  }
  return (
    <div class="stack stack--sm">
      <div class={`dropzone dropzone--compact ${dragOver.value ? "dropzone--over" : ""}`}>
        <span class="t-body muted">
          {files.length} mục · kéo thả để thêm
        </span>
        <div class="row">
          {buttons}
          <Button variant="text" onClick={() => (list.value = [])}>
            Xoá hết
          </Button>
        </div>
      </div>
      <ul class="file-list">
        {files.map((file, index) => {
          const usable: boolean = props.accepts ? props.accepts(file) : true;
          return (
            <li key={file.path} class={`file-row ${usable ? "" : "file-row--muted"}`} title={file.path} style={{ animationDelay: `${Math.min(index, 8) * 25}ms` }}>
              <FileIcon path={file.path} isDir={file.isDir} />
              <div style={{ minWidth: 0 }}>
                <div class="file-row__name">{baseName(file.path)}</div>
                <div class="file-row__meta">{usable ? dirName(file.path) : "Loại tệp này không dùng được cho việc đang chọn"}</div>
              </div>
              <div class="row" style={{ gap: "0" }}>
                {props.orderable && (
                  <>
                    <IconButton icon="arrow_upward" label="Lên" small disabled={index === 0} onClick={() => move(index, -1)} />
                    <IconButton icon="arrow_downward" label="Xuống" small disabled={index === files.length - 1} onClick={() => move(index, 1)} />
                  </>
                )}
                <IconButton icon="close" label="Bỏ khỏi danh sách" small onClick={() => (list.value = list.value.filter((f) => f !== file))} />
              </div>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

/** Chọn đúng một file (mẫu Word, dữ liệu Excel...) dạng một dòng gọn. */
export function SingleFile(props: { label: string; value: string | null; extensions: readonly string[]; onChange: (path: string | null) => void; icon?: "upload_file" | "folder_open"; folder?: boolean }): JSX.Element {
  const pick = (): void => {
    if (props.folder) void pickFolder().then((p) => p && props.onChange(p));
    else void pickFiles(props.extensions, false).then((p) => p[0] && props.onChange(p[0]));
  };
  return (
    <div class="field">
      <span class="field__label">{props.label}</span>
      {props.value === null ? (
        <button type="button" class="dropzone dropzone--compact interactive" style={{ cursor: "pointer" }} onClick={pick}>
          <span class="row t-body muted">
            <Icon name={props.folder ? "folder_open" : "upload_file"} />
            {props.folder ? "Chọn thư mục" : `Chọn tệp ${describeExtensions(props.extensions)}`}
          </span>
        </button>
      ) : (
        <div class="file-row" style={{ background: "var(--surface-container)" }}>
          <FileIcon path={props.value} isDir={props.folder} />
          <div style={{ minWidth: 0 }}>
            <div class="file-row__name">{baseName(props.value)}</div>
            <div class="file-row__meta">{dirName(props.value)}</div>
          </div>
          <div class="row" style={{ gap: "0" }}>
            <IconButton icon="refresh" label="Chọn lại" small onClick={pick} />
            <IconButton icon="close" label="Bỏ chọn" small onClick={() => props.onChange(null)} />
          </div>
        </div>
      )}
    </div>
  );
}
