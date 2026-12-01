import { describe, expect, it } from "vitest";
import {
  comparisonPath,
  extractCommands,
  firstUrl,
  hasExtension,
  humanSize,
  insertToken,
  parseCompressMessage,
  sides,
  sizeToBytes,
  toCount,
  unified,
  watermarkPreviewSize,
} from "../src/app/pages/docs-logic";

describe("nén PDF", () => {
  it("đọc thông điệp nén của lõi", () => {
    expect(parseCompressMessage("16,2 MB → 3,6 MB (giảm 78%, Workbee), thu nhỏ 4 ảnh.")).toEqual({ before: "16,2 MB", after: "3,6 MB", percent: 78, method: "Workbee" });
    expect(parseCompressMessage("640 KB → 120 KB (giảm 81%, bộ nén PDF mạnh).")?.method).toBe("bộ nén PDF mạnh");
    expect(parseCompressMessage("File đã gọn (40 KB), nén thêm không nhỏ hơn.")).toBeNull();
  });

  it("đổi dung lượng chữ ↔ byte", () => {
    expect(sizeToBytes("640 KB")).toBe(640 * 1024);
    expect(sizeToBytes("2,5 MB")).toBe(Math.round(2.5 * 1024 * 1024));
    expect(sizeToBytes("lạ")).toBe(0);
    expect(humanSize(2.5 * 1024 * 1024)).toBe("2,5 MB");
    expect(humanSize(1500)).toBe("2 KB");
  });
});

describe("tệp và chữ chìm", () => {
  it("lọc theo đuôi, thư mục luôn nhận", () => {
    expect(hasExtension("/a/b.PDF", false, ["pdf"])).toBe(true);
    expect(hasExtension("/a/b.docx", false, ["pdf"])).toBe(false);
    expect(hasExtension("/a/thu-muc", true, ["pdf"])).toBe(true);
  });

  it("cỡ chữ xem trước theo pt hoặc tự vừa", () => {
    expect(watermarkPreviewSize("MẬT", 60, 168)).toBeCloseTo((60 / 595) * 168);
    expect(watermarkPreviewSize("LƯU HÀNH NỘI BỘ", null, 168)).toBeLessThan(watermarkPreviewSize("MẬT", null, 168));
  });
});

describe("hướng dẫn cài", () => {
  it("tách lệnh trong dấu `` và liên kết", () => {
    const { segments, commands } = extractCommands("Chạy `brew install tesseract tesseract-lang` (có tiếng Việt). Thêm `brew install poppler`.");
    expect(commands).toEqual(["brew install tesseract tesseract-lang", "brew install poppler"]);
    expect(segments.filter((s) => s.code)).toHaveLength(2);
    expect(firstUrl("Tải tại https://ghostscript.com/releases/gsdnld.html.")).toBe("https://ghostscript.com/releases/gsdnld.html");
    expect(firstUrl("không có")).toBeNull();
  });
});

describe("so sánh", () => {
  it("tách hai bên và hợp nhất", () => {
    const block = {
      kind: "changed" as const,
      parts: [
        { kind: "same" as const, text: "Lương " },
        { kind: "removed" as const, text: "1.800" },
        { kind: "added" as const, text: "2.340" },
      ],
    };
    expect(sides(block).left.map((p) => p.text).join("")).toBe("Lương 1.800");
    expect(sides(block).right.map((p) => p.text).join("")).toBe("Lương 2.340");
    expect(unified({ kind: "added", b: "Mới" })).toEqual([{ kind: "added", text: "Mới" }]);
  });

  it("đường dẫn bản so sánh cạnh bản B", () => {
    expect(comparisonPath("/home/a/Quyết định.docx")).toBe("/home/a/Quyết định-so-sanh.docx");
    expect(comparisonPath("C:\\Tai lieu\\b.txt")).toBe("C:\\Tai lieu\\b-so-sanh.docx");
  });
});

describe("đổi tên", () => {
  it("chèn biến tại con trỏ", () => {
    expect(insertToken("Ho so", "{stt} ", 0, 0)).toEqual({ text: "{stt} Ho so", caret: 6 });
    expect(insertToken("abc", "{ten}", 1, 2)).toEqual({ text: "a{ten}c", caret: 6 });
    expect(insertToken("abc", "X", 99, 99).text).toBe("abcX");
  });

  it("số không âm", () => {
    expect(toCount(3.7, 1)).toBe(3);
    expect(toCount(-1, 1)).toBe(1);
    expect(toCount(Number.NaN, 0)).toBe(0);
  });
});
