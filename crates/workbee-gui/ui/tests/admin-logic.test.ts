import { describe, expect, it } from "vitest";
import { defaultPattern, dirName, fieldKey, groupIssues, joinPath, missingFields, pickRemembered, type Issue } from "../src/app/lib/admin-logic";

describe("fieldKey", () => {
  it("khớp tên trường MERGEFIELD với tên cột như lõi Rust", () => {
    expect(fieldKey("Họ_tên")).toBe(fieldKey("Họ  Tên"));
    expect(fieldKey(' "Số tiền" ')).toBe("số tiền");
  });
});

describe("đường dẫn", () => {
  it("lấy thư mục và ghép tên theo kiểu hệ điều hành", () => {
    expect(dirName("/home/a/ds.xlsx")).toBe("/home/a");
    expect(dirName("C:\\Users\\a\\ds.xlsx")).toBe("C:\\Users\\a");
    expect(joinPath("C:\\Users\\a", "tron-thu")).toBe("C:\\Users\\a\\tron-thu");
    expect(joinPath("/home/a/", "x")).toBe("/home/a/x");
  });
});

describe("defaultPattern", () => {
  it("ưu tiên STT và cột tên", () => {
    expect(defaultPattern(["STT", "Họ tên", "Ngày sinh"])).toBe("{{STT}} - {{Họ tên}}");
    expect(defaultPattern(["Mã", "Đơn vị"])).toBe("{{Mã}}");
  });
});

describe("trường và vấn đề", () => {
  it("liệt kê trường thiếu cột không lặp", () => {
    expect(
      missingFields([
        { name: "Chức vụ", filter: null, matched: false },
        { name: "Chức vụ", filter: "hoa", matched: false },
        { name: "Họ tên", filter: null, matched: true },
      ]),
    ).toEqual(["Chức vụ"]);
  });

  it("nhóm vấn đề theo mức lỗi → cảnh báo → gợi ý", () => {
    const issue = (level: Issue["level"]): Issue => ({ code: "X", level, location: "", message: "", fixable: false });
    const groups = groupIssues([issue("gợi ý"), issue("lỗi"), issue("lỗi")]);
    expect(groups.map(([l, list]) => [l, list.length])).toEqual([
      ["lỗi", 2],
      ["gợi ý", 1],
    ]);
  });

  it("chỉ nhớ trường về cơ quan", () => {
    expect(pickRemembered({ coQuanBanHanh: "Sở X", trichYeu: "abc", so: "1", diaDanh: "" })).toEqual({ coQuanBanHanh: "Sở X" });
  });
});
