# Dữ liệu thử cho tính năng AI đợt 2: Word có lỗi, biểu đồ, CCCD mẫu (thông tin giả).
import sys, zipfile
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
OUT = Path(sys.argv[1]); OUT.mkdir(parents=True, exist_ok=True)
F = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"; B = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
f = lambda s, b=False: ImageFont.truetype(B if b else F, s)
img = Image.new("RGB", (1000, 640), "white"); d = ImageDraw.Draw(img)
d.text((60, 25), "Số hồ sơ đã số hoá theo quý năm 2026", font=f(30, True), fill="black")
vals = [("Quý I", 1200), ("Quý II", 1850), ("Quý III", 2400), ("Quý IV", 3100)]
for i, (q, v) in enumerate(vals):
    x = 140 + i * 200; h = int(v / 3500 * 430)
    d.rectangle([x, 560 - h, x + 110, 560], fill=(11, 87, 208))
    d.text((x + 10, 560 - h - 36), f"{v:,}".replace(",", "."), font=f(24), fill="black")
    d.text((x + 15, 575), q, font=f(24), fill="black")
d.line([110, 560, 960, 560], fill="black", width=2)
img.save(OUT / "bieu-do.png")
c = Image.new("RGB", (1000, 630), (226, 238, 232)); d = ImageDraw.Draw(c)
d.rectangle([0, 0, 1000, 630], outline=(160, 180, 170), width=6)
d.text((250, 30), "CỘNG HOÀ XÃ HỘI CHỦ NGHĨA VIỆT NAM", font=f(28, True), fill=(20, 30, 90))
d.text((330, 70), "Độc lập - Tự do - Hạnh phúc", font=f(24), fill=(20, 30, 90))
d.text((360, 110), "CĂN CƯỚC CÔNG DÂN", font=f(32, True), fill=(180, 20, 20))
d.rectangle([40, 190, 260, 480], fill=(200, 205, 210)); d.text((95, 320), "ẢNH", font=f(30), fill="gray")
rows = [("Số / No.:", "001099012345"), ("Họ và tên / Full name:", "NGUYỄN THỊ MẪU"), ("Ngày sinh / Date of birth:", "15/08/1995"),
        ("Giới tính / Sex:", "Nữ    Quốc tịch / Nationality: Việt Nam"), ("Quê quán / Place of origin:", "Xã Thử Nghiệm, Huyện Mẫu, Hà Nội"),
        ("Nơi thường trú / Place of residence:", "12 Phố Ví Dụ, Phường Giả Định, Quận Thử, Hà Nội"), ("Có giá trị đến / Date of expiry:", "15/08/2035")]
y = 175
for k, v in rows:
    d.text((290, y), k, font=f(20), fill=(60, 60, 60)); d.text((290, y + 24), v, font=f(25, True), fill="black"); y += 62
d.text((40, 580), "ẢNH MẪU THỬ NGHIỆM - THÔNG TIN GIẢ", font=f(18), fill=(180, 20, 20))
c.save(OUT / "cccd-mau.jpg", quality=90)
paras = [("<w:pPr><w:jc w:val=\"center\"/></w:pPr>", "<w:rPr><w:b/></w:rPr>", "THÔNG BÁO"),
         ("", "", "Kính gữi các phòng ban. Hiện nay tình hình triễn khai còn chậm chể, đề nghị các đơn vị khẩn chương hoàn thành."),
         ("", "", "Báo cáo gửi về Phòng Hành chính trước ngày 20/12/2026, nghiêm túc thực hiện./.")]
body = "".join(f'<w:p>{p}<w:r>{r}<w:t xml:space="preserve">{t}</w:t></w:r></w:p>' for p, r, t in paras)
with zipfile.ZipFile(OUT / "thong-bao-loi.docx", "w") as z:
    z.writestr("[Content_Types].xml", '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
    z.writestr("_rels/.rels", '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
    z.writestr("word/document.xml", f'<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr/></w:body></w:document>')
print("ok")
