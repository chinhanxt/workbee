import { describe, expect, it } from "vitest";
import { addFiles, extensionOf, moveItem } from "../src/views/file-list";

describe("file-list", () => {
  it("lọc theo đuôi và bỏ trùng", () => {
    const list: string[] = ["/a/x.pdf"];
    const rejected = addFiles(list, ["/a/x.pdf", "/a/y.PDF", "C:\\b\\z.docx", "/a/noext"], ["pdf"]);
    expect(list).toEqual(["/a/x.pdf", "/a/y.PDF"]);
    expect(rejected).toBe(2);
    expect(extensionOf("C:\\b\\Báo cáo.DOCX")).toBe("docx");
  });

  it("đổi thứ tự trong giới hạn", () => {
    const list = ["a", "b", "c"];
    moveItem(list, 2, -1);
    expect(list).toEqual(["a", "c", "b"]);
    moveItem(list, 0, -1);
    expect(list).toEqual(["a", "c", "b"]);
  });
});
