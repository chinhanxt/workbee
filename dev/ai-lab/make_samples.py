# Sinh ảnh thử OCR tiếng Việt kèm đáp án (ground truth) cho phòng thử AI của Workbee.
import json, random, sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

OUT = Path(sys.argv[1]); OUT.mkdir(parents=True, exist_ok=True)
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf"
BOLD = "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf"
f = lambda s, b=False: ImageFont.truetype(BOLD if b else FONT, s)

doc = [
    ("CỘNG HOÀ XÃ HỘI CHỦ NGHĨA VIỆT NAM", True),
    ("Độc lập - Tự do - Hạnh phúc", True),
    ("Hà Nội, ngày 15 tháng 11 năm 2026", False),
    ("CÔNG VĂN", True),
    ("V/v triển khai kế hoạch chuyển đổi số năm 2027", False),
    ("Kính gửi: Các phòng, ban chuyên môn thuộc Ủy ban nhân dân quận.", False),
    ("Thực hiện Quyết định số 1234/QĐ-UBND ngày 02/10/2026 về việc phê duyệt", False),
    ("kế hoạch chuyển đổi số, Ủy ban nhân dân quận đề nghị các đơn vị khẩn trương", False),
    ("rà soát hồ sơ, số hoá tài liệu lưu trữ và báo cáo kết quả trước ngày 20/12/2026.", False),
    ("Đề nghị Thủ trưởng các đơn vị nghiêm túc thực hiện./.", False),
]
img = Image.new("RGB", (1400, 900), "white"); d = ImageDraw.Draw(img); y = 50
for text, bold in doc:
    d.text((70, y), text, font=f(30, bold), fill="black"); y += 72
img.save(OUT / "cong-van.png")
truth = {"cong-van": "\n".join(t for t, _ in doc)}

# Bản chụp điện thoại: xoay nhẹ, mờ, nhiễu, ám vàng, nén JPEG.
ph = img.rotate(1.8, expand=True, fillcolor=(235, 230, 215)).filter(ImageFilter.GaussianBlur(1.1))
px = ph.load(); random.seed(7)
for _ in range(60000):
    x, yy = random.randrange(ph.width), random.randrange(ph.height); v = random.randint(150, 235); px[x, yy] = (v, v - 5, v - 20)
ph.save(OUT / "cong-van-chup.jpg", quality=45); truth["cong-van-chup"] = truth["cong-van"]

rows = [["STT", "Họ và tên", "Ngày sinh", "Chức vụ", "Lương (đồng)"],
        ["1", "Nguyễn Thị Hồng Nhung", "12/03/1990", "Trưởng phòng", "18.500.000"],
        ["2", "Trần Văn Đức", "05/07/1987", "Phó phòng", "15.200.000"],
        ["3", "Lê Hoàng Yến", "21/11/1995", "Chuyên viên", "11.750.000"],
        ["4", "Phạm Quốc Bảo", "30/01/1999", "Nhân viên", "9.800.000"]]
w = [90, 420, 210, 260, 250]; tb = Image.new("RGB", (sum(w) + 80, 80 + 70 * len(rows)), "white"); d = ImageDraw.Draw(tb)
for r, row in enumerate(rows):
    x = 40
    for c, cell in enumerate(row):
        d.rectangle([x, 40 + r * 70, x + w[c], 110 + r * 70], outline="black", width=2)
        d.text((x + 12, 58 + r * 70), cell, font=f(26, r == 0), fill="black"); x += w[c]
tb.save(OUT / "bang-luong.png"); truth["bang-luong"] = rows

inv = ["HOÁ ĐƠN GIÁ TRỊ GIA TĂNG", "Ký hiệu: 1C26TAA   Số: 0004521", "Ngày 28 tháng 11 năm 2026",
       "Đơn vị bán: CÔNG TY TNHH VĂN PHÒNG PHẨM HOÀNG MAI", "Mã số thuế: 0109876543",
       "Người mua: Phòng Hành chính - Tổng hợp", "Giấy in A4 Double A, 20 ram x 85.000 = 1.700.000",
       "Mực in HP 107A, 3 hộp x 450.000 = 1.350.000", "Cộng tiền hàng: 3.050.000", "Thuế suất GTGT 8%: 244.000",
       "Tổng cộng thanh toán: 3.294.000 đồng"]
iv = Image.new("RGB", (1300, 120 + 62 * len(inv)), "white"); d = ImageDraw.Draw(iv)
for i, t in enumerate(inv): d.text((60, 50 + i * 62), t, font=f(28, i == 0), fill="black")
iv.save(OUT / "hoa-don.png")
truth["hoa-don"] = {"so": "0004521", "ngay": "28/11/2026", "mst_ban": "0109876543", "tong": "3294000", "thue": "244000"}
(OUT / "truth.json").write_text(json.dumps(truth, ensure_ascii=False, indent=1))
print("ok", sorted(p.name for p in OUT.iterdir()))
