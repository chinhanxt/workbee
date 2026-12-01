// Danh sách màn hình mở rộng, theo thứ tự hiện ở thanh bên (sau các mục gốc). Thêm view: import và đưa vào mảng.
import { OCR_VIEW } from "./ocr";
import { PDF_VIEW } from "./pdf";
import type { ExtraView } from "./types";

export const EXTRA_VIEWS: ExtraView[] = [PDF_VIEW, OCR_VIEW];
