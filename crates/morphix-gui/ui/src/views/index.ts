// Danh sách màn hình mở rộng, theo thứ tự hiện ở thanh bên (sau các mục gốc). Thêm view: import và đưa vào mảng.
import { compareView } from "./compare";
import { excelToolsView } from "./excel-tools";
import { mailMergeView } from "./mail-merge";
import { nd30View } from "./nd30";
import { OCR_VIEW } from "./ocr";
import { PDF_VIEW } from "./pdf";
import { renameView } from "./rename";
import { templatesView } from "./templates";
import type { ExtraView } from "./types";

export const EXTRA_VIEWS: ExtraView[] = [excelToolsView, mailMergeView, nd30View, templatesView, PDF_VIEW, OCR_VIEW, compareView, renameView];
