import { describe, expect, it } from "vitest";
import { helpLink, missingIn, summarize, type DepComponent, type DepsStatus } from "../src/app/lib/deps-logic";

function component(id: DepComponent["id"], installed: boolean): DepComponent {
  return { id, name: id, purpose: "", installed, path: null, installable: true, method: "", needsAdmin: false, sizeHint: "", note: null };
}

describe("missingIn", () => {
  it("chưa dò xong thì không coi gì là thiếu (khỏi nhấp nháy nút cài)", () => {
    expect(missingIn(null, ["tesseract"])).toEqual([]);
  });

  it("chỉ trả thành phần chưa cài trong nhóm hỏi", () => {
    const status: DepsStatus = { os: "linux", components: [component("tesseract", false), component("tesseract_vie", true), component("poppler", false)] };
    expect(missingIn(status, ["tesseract", "tesseract_vie", "poppler"])).toEqual(["tesseract", "poppler"]);
  });
});

describe("summarize", () => {
  it("báo gọn khi cài xong hết, nêu tên khi còn lỗi", () => {
    expect(summarize([{ id: "ghostscript", name: "Ghostscript", ok: true, message: "" }])).toBe("Đã cài xong Ghostscript");
    expect(
      summarize([
        { id: "tesseract", name: "Tesseract OCR", ok: true, message: "" },
        { id: "poppler", name: "Poppler", ok: false, message: "x" },
      ]),
    ).toBe("Đã cài 1/2; còn lỗi: Poppler");
    expect(summarize([{ id: "poppler", name: "Poppler", ok: false, message: "x" }])).toBe("Chưa cài được Poppler");
  });
});

describe("helpLink", () => {
  it("macOS chỉ tới Homebrew, Windows tới App Installer, Linux không cần", () => {
    expect(helpLink("macos")?.url).toBe("https://brew.sh");
    expect(helpLink("windows")?.url).toContain("ms-windows-store://");
    expect(helpLink("linux")).toBeNull();
  });
});
