import { describe, expect, it } from "vitest";
import { sides, unified, type Block } from "../src/views/compare";
import { DEFAULT_RULES, toCount } from "../src/views/rename";
import { EXTRA_VIEWS } from "../src/views";

describe("so sánh: chia mẩu cho từng bên", () => {
  const changed: Block = {
    kind: "changed",
    a: "lương 1.800",
    b: "lương 2.340",
    parts: [
      { kind: "same", text: "lương " },
      { kind: "removed", text: "1.800" },
      { kind: "added", text: "2.340" },
    ],
  };

  it("bên A bỏ phần thêm, bên B bỏ phần bớt", () => {
    const { left, right } = sides(changed);
    expect(left.map((p) => p.text).join("")).toBe("lương 1.800");
    expect(right.map((p) => p.text).join("")).toBe("lương 2.340");
  });

  it("đoạn chỉ có ở một bên", () => {
    expect(sides({ kind: "added", b: "mới" })).toEqual({ left: [], right: [{ kind: "added", text: "mới" }] });
    expect(unified({ kind: "removed", a: "cũ" })).toEqual([{ kind: "removed", text: "cũ" }]);
  });
});

describe("đổi tên", () => {
  it("ô số nhận số không âm, sai thì lấy mặc định", () => {
    expect(toCount("3", 1)).toBe(3);
    expect(toCount("", 1)).toBe(1);
    expect(toCount("-2", 0)).toBe(0);
  });

  it("quy tắc mặc định giữ nguyên tên", () => {
    expect(DEFAULT_RULES.template).toBe("{ten}");
    expect(DEFAULT_RULES.sort).toBe("name");
  });
});

it("các màn hình mở rộng có id duy nhất", () => {
  const ids = EXTRA_VIEWS.map((v) => v.id);
  expect(new Set(ids).size).toBe(ids.length);
  expect(ids).toEqual(expect.arrayContaining(["compare", "rename"]));
});
