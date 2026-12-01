import { describe, expect, it } from "vitest";
import { authorityLines, dateText, numberLine, previewFileName, titleBlock } from "../src/app/pages/admin-preview";

describe("previewFileName", () => {
  it("thay trường theo cột, không phân biệt hoa thường và gạch dưới", () => {
    expect(previewFileName("{{STT}} - {{Họ tên}}", ["STT", "Họ tên"], ["1", "Nguyễn Văn An"])).toBe("1 - Nguyễn Văn An");
    expect(previewFileName("{{họ_tên|hoa}}", ["Họ tên"], ["Lê Bảo"])).toBe("LÊ BẢO");
    expect(previewFileName("«Họ tên»", ["Họ tên"], ["Trần A"])).toBe("Trần A");
  });

  it("bỏ ký tự cấm và không để tên rỗng", () => {
    expect(previewFileName("{{Mã}}", ["Mã"], ["A/B:C"])).toBe("A-B-C");
    expect(previewFileName("{{Không có}}", ["Tên"], ["x"])).toBe("ban-ghi-1");
  });
});

describe("mẫu văn bản", () => {
  it("ngày tháng theo NĐ30", () => {
    expect(dateText("5/2/2026")).toBe("ngày 05 tháng 02 năm 2026");
    expect(dateText("15/11/2026")).toBe("ngày 15 tháng 11 năm 2026");
    expect(dateText("", new Date(2026, 2, 9))).toBe("ngày 09 tháng 3 năm 2026");
  });

  it("số ký hiệu và thẩm quyền", () => {
    expect(numberLine("QĐ", "12", "UBND")).toBe("Số: 12/QĐ-UBND");
    expect(numberLine("", "7", "STC")).toBe("Số: 7/STC");
    expect(authorityLines({ quyenHan: "KT.", chucVu: "Giám đốc" })).toEqual(["KT. GIÁM ĐỐC", "PHÓ GIÁM ĐỐC"]);
    expect(authorityLines({ quyenHan: "TM.", chucVu: "Chủ tịch", coQuanBanHanh: "Ủy ban nhân dân" })).toEqual(["TM. ỦY BAN NHÂN DÂN", "CHỦ TỊCH"]);
  });

  it("tên loại và trích yếu", () => {
    expect(titleBlock("quyet-dinh", "Quyết định", "ban hành quy chế")).toEqual({ title: "QUYẾT ĐỊNH", summary: "Về việc ban hành quy chế" });
    expect(titleBlock("cong-van", "Công văn", "x")).toBeNull();
  });
});
