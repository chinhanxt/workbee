import { describe, expect, it } from "vitest";
import { columnArgs, firstNamedColumn, humanSize, savedPercent } from "../src/app/lib/excel";
import { integrationRows, needsRepair, validPercent } from "../src/app/lib/settings";

const form = {
  file: "/a/b.xlsx",
  sheet: "S1",
  column: "C",
  headerRow: 1,
  op: "join",
  joinColumns: ["A", "B"],
  separator: " - ",
  currency: true,
  chan: false,
  at: "",
  header: "",
  output: "new_file" as const,
};

describe("excel", () => {
  it("columnArgs chỉ gửi tuỳ chọn của việc đang chọn", () => {
    expect(columnArgs(form)["options"]).toEqual({ columns: ["A", "B"], separator: " - " });
    expect(columnArgs({ ...form, op: "number_words" })["options"]).toEqual({ currency: true, chan: false });
    expect(columnArgs({ ...form, op: "age", at: " 01/01/2025 ", header: "Tuổi" })["options"]).toEqual({ at: "01/01/2025", header: "Tuổi" });
    expect(columnArgs({ ...form, op: "phone" })["options"]).toEqual({});
  });

  it("định dạng dung lượng và phần trăm giảm", () => {
    expect(humanSize(1536)).toBe("2 KB");
    expect(humanSize(3 * 1048576 + 104858)).toBe("3,1 MB");
    expect(savedPercent(1000, 250)).toBe(75);
    expect(savedPercent(1000, 1200)).toBe(0);
  });

  it("chọn sẵn cột đầu tiên có tiêu đề", () => {
    const sheet = {
      name: "S",
      state: "visible",
      hidden: false,
      rows: 3,
      columns: [
        { letter: "A", header: "", sample: [] },
        { letter: "B", header: "Họ tên", sample: [] },
      ],
    };
    expect(firstNamedColumn(sheet)).toBe("B");
    expect(firstNamedColumn(undefined)).toBe("A");
  });
});

describe("settings", () => {
  it("tỉ lệ đổi cỡ trong 1–100, số nguyên", () => {
    expect(validPercent(50)).toBe(true);
    expect(validPercent(0)).toBe(false);
    expect(validPercent(12.5)).toBe(false);
  });

  it("đọc báo cáo tích hợp, bỏ mục không áp dụng", () => {
    const rows = integrationRows({
      integration: {
        components: [
          { id: "nautilus_extension", status: "installed", message: "ok" },
          { id: "autostart", status: "missing", message: "thiếu" },
          { id: "windows_context_menu", status: "not_applicable", message: "" },
        ],
      },
    });
    expect(rows.map((r) => [r.id, r.tone])).toEqual([
      ["nautilus_extension", "ok"],
      ["autostart", "warn"],
    ]);
    expect(needsRepair(rows)).toBe(true);
    expect(() => integrationRows({})).toThrow();
  });
});

import { suggestColumn as pickColumn } from "../src/app/lib/excel";

describe("suggestColumn", () => {
  const sheet = {
    name: "DS",
    state: "visible",
    hidden: false,
    rows: 4,
    columns: [
      { letter: "A", header: "STT", sample: [] },
      { letter: "B", header: "Họ và tên", sample: [] },
      { letter: "C", header: "Số tiền", sample: [] },
      { letter: "D", header: "Ngày sinh", sample: [] },
      { letter: "E", header: "SĐT", sample: [] },
      { letter: "F", header: "Số CCCD", sample: [] },
    ],
  };
  it("chọn đúng cột theo việc", () => {
    expect(pickColumn(sheet as never, "split_name")).toBe("B");
    expect(pickColumn(sheet as never, "number_words")).toBe("C");
    expect(pickColumn(sheet as never, "age")).toBe("D");
    expect(pickColumn(sheet as never, "phone")).toBe("E");
    expect(pickColumn(sheet as never, "duplicates")).toBe("F");
    expect(pickColumn(sheet as never, "join")).toBe("A");
  });
});
