"""Sinh mã QR bằng Workbee (qr_make) rồi giải mã lại bằng OpenCV: nội dung đọc được phải trùng payload."""
import json, os, subprocess, sys
import cv2

BIN = os.path.expanduser("~/workbee/target/release/examples/run_tool")
OUT = "/tmp/qrtest"
os.makedirs(OUT, exist_ok=True)
cases = {
    "link": {"kind": "text", "text": "https://dichvucong.gov.vn/p/home/dvc-trang-chu.html"},
    "wifi": {"kind": "wifi", "ssid": "Quán Cà Phê Gió", "password": "cafe;2026", "security": "WPA"},
    "bank": {"kind": "bank", "bank": "970436", "account": "0123456789", "accountName": "Nguyễn Văn An", "amount": 150000, "message": "Thanh toán đơn #12"},
    "bank-static": {"kind": "bank", "bank": "MBBank", "account": "0987654321", "accountName": "Trần Thị Bình"},
    "vcard": {"kind": "vcard", "name": "Lê Minh Châu", "title": "Trưởng phòng", "org": "Công ty Ong Thợ", "phone": "0912345678", "email": "chau@ongtho.vn"},
}
detector = cv2.QRCodeDetector()
ok = 0
for name, args in cases.items():
    out = f"{OUT}/{name}.png"
    args = dict(args, out=out)
    r = subprocess.run([BIN, "qr_make", json.dumps(args, ensure_ascii=False)], capture_output=True, text=True)
    if r.returncode != 0:
        print("✗", name, r.stderr[-300:]); continue
    res = json.loads(r.stdout)
    img = cv2.imread(out)
    text, _, _ = detector.detectAndDecode(img)
    good = text == res["payload"]
    ok += good
    h, w = img.shape[:2]
    print(("✓" if good else "✗"), name, f"{w}x{h}", "| chú thích:", res["lines"])
    if not good:
        print("   cần:", res["payload"]); print("   đọc:", text)
print(f"{ok}/{len(cases)} mã đọc lại đúng nội dung")
print("bank payload:", json.loads(subprocess.run([BIN, "qr_make", json.dumps(cases["bank"], ensure_ascii=False)], capture_output=True, text=True).stdout)["payload"])
