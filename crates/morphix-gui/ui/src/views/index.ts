// Danh sách màn hình mở rộng, theo thứ tự hiện ở thanh bên (sau các mục gốc). Thêm view: import và đưa vào mảng.
import { excelToolsView } from "./excel-tools";
import type { ExtraView } from "./types";

export const EXTRA_VIEWS: ExtraView[] = [excelToolsView];
