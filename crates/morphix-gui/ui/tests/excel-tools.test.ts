import { describe, expect, it } from "vitest";
import { columnArgs, COLUMN_OPS, humanSize } from "../src/views/excel-tools";

const base = {
  file: "/a/ds.xlsx",
  sheet: "DS",
  column: "B",
  headerRow: 1,
  op: "split_name",
  joinColumns: [] as string[],
  separator: " ",
  currency: true,
  chan: false,
  at: "",
  header: "",
  output: "new_file" as const,
};

describe("columnArgs", () => {
  it("chỉ gửi tuỳ chọn của đúng việc", () => {
    expect(columnArgs(base)).toEqual({ path: "/a/ds.xlsx", sheet: "DS", column: "B", headerRow: 1, op: "split_name", options: {}, output: "new_file" });
    expect(columnArgs({ ...base, op: "join", joinColumns: ["B", "E"], separator: " - " })["options"]).toEqual({ columns: ["B", "E"], separator: " - " });
    expect(columnArgs({ ...base, op: "number_words", chan: true })["options"]).toEqual({ currency: true, chan: true });
    expect(columnArgs({ ...base, op: "age", at: " 01/12/2026 ", header: "Tuổi" })["options"]).toEqual({ at: "01/12/2026", header: "Tuổi" });
  });

  it("mọi việc đều có mô tả và tên lõi biết", () => {
    const kinds = COLUMN_OPS.map(([v]) => v);
    expect(kinds).toEqual(["split_name", "proper_name", "phone", "number_words", "age", "join", "duplicates", "remove_empty_rows"]);
    for (const [, label, desc] of COLUMN_OPS) {
      expect(label.length).toBeGreaterThan(0);
      expect(desc.length).toBeGreaterThan(0);
    }
  });
});

describe("humanSize", () => {
  it("hiển thị KB/MB kiểu Việt", () => {
    expect(humanSize(13_067_283)).toBe("12,5 MB");
    expect(humanSize(350 * 1024)).toBe("350 KB");
  });
});
