// Hợp đồng giao diện ↔ lõi: JSON mọi nút gửi đi phải khớp fixture mà test Rust
// (crates/workbee-office/tests/ui_contract.rs) chạy trên file thật.
// Đổi biểu mẫu thì cập nhật fixture: UPDATE_FIXTURE=1 npx vitest run tests/office-contract.test.ts
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, it } from "vitest";
import { buildTask, defaultValues, SECTIONS } from "../src/office-spec";

const FIXTURE: string = fileURLToPath(new URL("../../../workbee-office/tests/fixtures/ui-payloads.json", import.meta.url));

function payloads(): unknown[] {
  const out: unknown[] = [];
  for (const section of SECTIONS) {
    for (const panel of section.panels) {
      for (const action of panel.actions) {
        const values = defaultValues(panel);
        if (panel.id === "word-orientation") values["pages"] = "2";
        if (panel.id === "word-toc") {
          values["header"] = "UBND TỈNH X";
          values["footer"] = "Lưu hành nội bộ";
        }
        if (panel.id.endsWith("security")) {
          values["author"] = "Phòng HC";
          values["title"] = "Báo cáo";
          values["protect"] = "read_only";
          values["password"] = "abc123";
        }
        out.push({ panel: panel.id, label: action.label, task: buildTask(panel, action, values) });
      }
    }
  }
  return out;
}

it("JSON của mọi nút khớp fixture hợp đồng", () => {
  const current = payloads();
  if (process.env["UPDATE_FIXTURE"] === "1") {
    writeFileSync(FIXTURE, `${JSON.stringify(current, null, 1)}\n`);
  }
  expect(current).toEqual(JSON.parse(readFileSync(FIXTURE, "utf8")));
});
