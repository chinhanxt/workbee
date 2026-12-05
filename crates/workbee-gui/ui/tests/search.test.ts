import { describe, expect, it } from "vitest";
import { score } from "../src/app/lib/search";

describe("tìm công cụ", () => {
  it("cụm từ liền nhau xếp trên các chữ rải rác", () => {
    const excel = score("soat loi", "Soát & đối chiếu Excel", "Soát lỗi dữ liệu (SĐT, email, CCCD…)");
    const nd30 = score("soat loi", "Thể thức NĐ30", "Soát thể thức văn bản hành chính theo Nghị định 30 và tự sửa lỗi.");
    expect(excel).toBeGreaterThan(nd30);
    expect(nd30).toBe(1);
  });

  it("đầu tiêu đề vẫn đứng đầu", () => {
    expect(score("soat", "Soát & đối chiếu Excel", "")).toBe(3);
    expect(score("xyz", "Soát & đối chiếu Excel", "")).toBe(0);
  });
});
