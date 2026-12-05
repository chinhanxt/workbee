// Tìm kiếm không dấu cho tiếng Việt.

export function fold(text: string): string {
  return text
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/đ/g, "d")
    .replace(/Đ/g, "D")
    .toLowerCase();
}

/** Điểm khớp: 0 = không khớp; cao hơn = khớp tốt hơn (đầu tiêu đề > trong tiêu đề > từ khoá). */
export function score(query: string, title: string, keywords: string): number {
  const q: string = fold(query.trim());
  if (q === "") return 0;
  const t: string = fold(title);
  const k: string = fold(keywords);
  if (t.startsWith(q)) return 3;
  if (t.includes(q)) return 2;
  // Cả cụm liền nhau trong mô tả/từ khoá ("soát lỗi") hơn các chữ nằm rải rác ("Soát thể thức… sửa lỗi").
  if (q.includes(" ") && k.includes(q)) return 1.5;
  return q.split(/\s+/).every((part) => t.includes(part) || k.includes(part)) ? 1 : 0;
}
