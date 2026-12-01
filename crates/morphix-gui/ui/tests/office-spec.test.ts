import { describe, expect, it } from "vitest";
import { buildTask, defaultValues, fileMatches, SECTIONS, type Panel } from "../src/office-spec";

function panel(id: string): Panel {
  for (const section of SECTIONS) {
    const found = section.panels.find((p) => p.id === id);
    if (found !== undefined) return found;
  }
  throw new Error(`không có bảng ${id}`);
}

describe("buildTask", () => {
  it("dựng word_format với số và lề đúng kiểu", () => {
    const p = panel("word-format");
    const task = buildTask(p, p.actions[0]!, defaultValues(p));
    expect(task).toMatchObject({
      kind: "word_format",
      font: "Times New Roman",
      fontSize: 14,
      paper: "a4",
      lineSpacing: 1.15,
      margins: { top: 2, bottom: 2, left: 3, right: 2 },
      indent: "none",
      applyToAllText: true,
    });
  });

  it("việc không tham số chỉ gửi kind", () => {
    const p = panel("word-page-numbers");
    const remove = p.actions.find((a) => a.task === "word_remove_page_numbers")!;
    expect(buildTask(p, remove, defaultValues(p))).toEqual({ kind: "word_remove_page_numbers" });
  });

  it("xoay trang lấy hướng của ô xoay", () => {
    const p = panel("word-orientation");
    const rotate = p.actions.find((a) => a.task === "word_rotate_pages")!;
    const values = { ...defaultValues(p), pages: "3,5-7" };
    expect(buildTask(p, rotate, values)).toEqual({
      kind: "word_rotate_pages",
      pages: "3,5-7",
      orientation: "landscape",
      margins: { top: 2, bottom: 2, left: 3, right: 2 },
    });
  });

  it("trang in Excel: giữ hướng giấy là null, reset dùng all_sheets", () => {
    const p = panel("excel-print");
    const apply = buildTask(p, p.actions[0]!, defaultValues(p));
    expect(apply["orientation"]).toBeNull();
    expect(apply["fit"]).toBe("auto_fill_width");
    expect(buildTask(p, p.actions[1]!, defaultValues(p))).toEqual({ kind: "excel_reset_print", all_sheets: true });
  });

  it("xoá số trang Excel đặt remove = true", () => {
    const p = panel("excel-page-numbers");
    expect(buildTask(p, p.actions[1]!, defaultValues(p))["remove"]).toBe(true);
  });
});

describe("fileMatches", () => {
  it("lọc file theo nhóm việc, thư mục luôn qua", () => {
    expect(fileMatches("word_format", "/a/b.docx", false)).toBe(true);
    expect(fileMatches("word_format", "/a/b.xlsx", false)).toBe(false);
    expect(fileMatches("excel_print_setup", "C:\\a\\b.XLSX", false)).toBe(true);
    expect(fileMatches("convert_encoding", "/a/b.txt", false)).toBe(true);
    expect(fileMatches("remove_macros", "/a/b.xlsm", false)).toBe(true);
    expect(fileMatches("word_format", "/a/thu-muc", true)).toBe(true);
  });
});
