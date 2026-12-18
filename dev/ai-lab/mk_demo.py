"""Dữ liệu mẫu cho video giới thiệu Workbee (~/ai-lab/demo): bảng nhân sự có lỗi, bảng giá cũ/mới,
đơn hàng 3 tháng, thư mục Downloads bừa, CV (mk_cv.py). Nội dung hư cấu."""
import datetime, os, random, shutil, subprocess, sys
from openpyxl import Workbook
from openpyxl.styles import Font

D = os.path.expanduser("~/ai-lab/demo")
shutil.rmtree(D, ignore_errors=True)
os.makedirs(D)
rng = random.Random(3)
ho = ["Nguyễn", "Trần", "Lê", "Phạm", "Hoàng", "Vũ", "Đặng", "Bùi"]
dem = ["Văn", "Thị", "Minh", "Thu", "Đức", "Ngọc"]
ten = ["An", "Bình", "Châu", "Dũng", "Hà", "Khánh", "Lan", "Nam", "Phương", "Quân"]

# 1. bảng nhân sự có lỗi
os.makedirs(f"{D}/excel")
wb = Workbook(); ws = wb.active; ws.title = "Nhân sự"
ws.append(["Mã NV", "Họ và tên", "Số điện thoại", "Email", "Số CCCD", "Ngày sinh", "Phòng ban", "Lương cơ bản"])
for c in ws[1]:
    c.font = Font(bold=True)
for i in range(60):
    ws.append([f"NV{i + 1:03d}", f"{rng.choice(ho)} {rng.choice(dem)} {rng.choice(ten)}", f"09{rng.randint(10_000_000, 99_999_999)}",
               f"nv{i + 1}@congty.vn", f"0{rng.randint(1, 96):02d}{rng.randint(100_000_000, 999_999_999)}",
               datetime.date(rng.randint(1970, 2002), rng.randint(1, 12), rng.randint(1, 28)),
               rng.choice(["Kế toán", "Hành chính", "Kinh doanh", "Kỹ thuật"]), rng.randint(8, 30) * 500_000])
    ws.cell(ws.max_row, 6).number_format = "dd/mm/yyyy"
for r, c, v in [(5, 3, 912345678), (8, 3, "0123 456"), (11, 4, "tran.b@congty"), (14, 4, "le c@congty.vn"), (17, 5, 1099012345),
                (20, 5, "0010990123"), (23, 6, "31/02/1990"), (26, 6, "15/08/1995"), (29, 8, "8.500.000"), (32, 8, "thỏa thuận"),
                (35, 2, "  Phạm Văn  Dũng "), (38, 1, "NV010"), (41, 7, None), (44, 4, "nv5@congty.vn")]:
    ws.cell(r, c).value = v
ws.append([c.value for c in ws[50]]); ws.cell(ws.max_row, 6).number_format = "dd/mm/yyyy"
for col, w in zip("ABCDEFGH", [9, 22, 15, 20, 16, 12, 13, 14]):
    ws.column_dimensions[col].width = w
wb.save(f"{D}/excel/nhan-su.xlsx")

# 2. bảng giá cũ / mới
items = [(f"SP{i:03d}", f"Sản phẩm {i}", rng.choice(["Cái", "Hộp", "Thùng"]), rng.randint(10, 500) * 1000) for i in range(1, 41)]
a = Workbook(); wa = a.active; wa.title = "Bảng giá"; wa.append(["Mã hàng", "Tên hàng", "ĐVT", "Đơn giá"])
for row in items:
    wa.append(list(row))
a.save(f"{D}/excel/bang-gia-cu.xlsx")
b = Workbook(); wb_ = b.active; wb_.title = "Giá mới"; wb_.append(["Tên hàng", "Mã hàng", "Đơn giá", "ĐVT"])
for i, (code, name, unit, price) in enumerate(items):
    if i in (3, 9, 15):
        continue
    if i in (1, 6, 12, 20, 30):
        price += rng.choice([-2, 1, 3, 5]) * 1000
    if i == 25:
        name += " (mẫu mới)"
    wb_.append([name, code, price, unit])
for j in range(4):
    wb_.append([f"Hàng mới {j}", f"SP{100 + j}", 99000, "Cái"])
b.save(f"{D}/excel/bang-gia-moi.xlsx")

# 3. đơn hàng 3 tháng
for month in (1, 2, 3):
    w = Workbook(); s = w.active; s.title = "Đơn hàng"
    s.append(["Mã đơn", "Ngày", "Chi nhánh", "Sản phẩm", "Số lượng", "Doanh thu"])
    for i in range(rng.randint(40, 70)):
        qty = rng.randint(1, 20)
        s.append([f"DH{month}{i:03d}", datetime.date(2026, month, rng.randint(1, 28)), rng.choice(["Hà Nội", "Đà Nẵng", "TP.HCM"]),
                  rng.choice(["Áo", "Quần", "Giày"]), qty, qty * rng.choice([45_000, 120_000, 350_000])])
        s.cell(s.max_row, 2).number_format = "dd/mm/yyyy"
    w.save(f"{D}/excel/don-hang-t{month}.xlsx")

# 4. Downloads bừa
dl = f"{D}/Downloads"; os.makedirs(dl)
def put(name, data=b"x"):
    open(f"{dl}/{name}", "wb").write(data)
put("0312345678_1C26TAA_00001234.xml", b'<?xml version="1.0"?><HDon><DLHDon><TTChung><KHMSHDon>1</KHMSHDon></TTChung></DLHDon></HDon>')
put("cau-hinh-may-in.xml", b"<settings/>")
for n in ["Hoa_don_GTGT_thang_11.pdf", "Báo cáo tháng 11.docx", "Ke-hoach-2027.pdf", "bang-luong-T11.xlsx", "du-toan.xlsx",
          "Screenshot 2026-12-01 at 10.15.22.png", "Ảnh chụp màn hình 2026-12-03.png", "IMG_2031.JPG", "anh-hoi-nghi.jpg",
          "clip-hop.mp4", "tai-lieu.zip", "ZaloSetup.exe", "slide-tap-huan.pptx", "phim.mp4.crdownload", "ghi-chu.xyz"]:
    put(n, n.encode())
for n in ["hop-dong-thue-nha.pdf", "hop-dong-thue-nha (1).pdf", "hop-dong-thue-nha (2).pdf"]:
    put(n, b"same content")

# 5. CV
subprocess.run([sys.executable, os.path.expanduser("~/ai-lab/mk_cv.py"), f"{D}/cv"], check=True, capture_output=True)
# 6. ảnh chụp tài liệu, chân dung, văn bản Word lỗi
shutil.copy(os.path.expanduser("~/workbee/scripts/ci/fixtures/chup-tren-ban.jpg"), f"{D}/chup-cong-van.jpg")
shutil.copy(os.path.expanduser("~/ai-lab/idphoto/src/p2.jpg"), f"{D}/chan-dung.jpg")
shutil.copy(os.path.expanduser("~/ai-lab/samples2/thong-bao-loi.docx"), f"{D}/thong-bao.docx")
shutil.copy(os.path.expanduser("~/ai-lab/samples/hoa-don.png"), f"{D}/hoa-don.png")
print(sorted(os.listdir(D)))
