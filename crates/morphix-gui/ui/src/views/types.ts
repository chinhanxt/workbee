// Hợp đồng của một màn hình mở rộng trong cửa sổ văn phòng (mỗi tính năng lớn một file trong ui/src/views).

export interface ViewContext {
  /** Vẽ lại toàn cửa sổ (gọi sau khi đổi trạng thái của view). */
  rerender(): void;
  banner(kind: "error" | "info", text: string): void;
  reveal(path: string): Promise<void>;
  /** Tiến trình đang chạy (từ sự kiện office-progress), null nếu không có việc. */
  progress(): { done: number; total: number } | null;
  /** Đặt cờ đang chạy để cửa sổ hiện tiến trình; trả hàm kết thúc. */
  begin(): () => void;
  running(): boolean;
}

export interface ExtraView {
  id: string;
  title: string;
  icon: string;
  render(ctx: ViewContext): HTMLElement;
  /** File/thư mục được kéo thả vào cửa sổ khi đang ở view này. */
  onDrop?(paths: string[], ctx: ViewContext): void;
}
