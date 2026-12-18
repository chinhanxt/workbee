import json, subprocess, sys, os
BIN = os.path.expanduser("~/workbee/target/release/examples/ai_tool")
D = "/tmp/cmdtest"
os.makedirs(D, exist_ok=True)
for n in ["bao-cao.docx", "to-trinh.docx", "bang-luong.xlsx", "q1.xlsx", "q2.xlsx", "hop-dong.pdf", "phu-luc.pdf", "chup1.jpg", "chup2.jpg", "slide.pptx"]:
    open(os.path.join(D, n), "a").close()
W = [f"{D}/bao-cao.docx", f"{D}/to-trinh.docx"]
P = [f"{D}/hop-dong.pdf", f"{D}/phu-luc.pdf"]
J = [f"{D}/chup1.jpg", f"{D}/chup2.jpg"]
X = [f"{D}/q1.xlsx", f"{D}/q2.xlsx"]
# (câu lệnh, tệp, các bước mong đợi, kiểm tuỳ chọn)
CASES = [
    ("chuyển 2 file word này sang pdf rồi gộp lại thành 1 file", W, ["to_pdf", "merge_pdf"], {}),
    ("gộp các pdf rồi đánh số trang ở góc dưới bên phải", P, ["merge_pdf", "number_pages"], {1: {"position": "bottom_right"}}),
    ("nén file pdf này thật nhẹ để gửi qua zalo", P[:1], ["compress_pdf"], {0: {"level": "strong"}}),
    ("đóng dấu chữ chìm BẢN NHÁP lên hợp đồng", P[:1], ["watermark"], {0: {"text": "BẢN NHÁP"}}),
    ("xoay trang 2 và 3 ngược lại 180 độ", P[:1], ["rotate_pages"], {0: {"pages": "2-3|2,3", "angle": 180}}),
    ("xoá trang 1 trong file pdf", P[:1], ["delete_pages"], {0: {"pages": "1"}}),
    ("lấy riêng trang 3 đến 5 ra file mới", P[:1], ["extract_pages"], {0: {"pages": "3-5"}}),
    ("tách pdf mỗi trang thành một file", P[:1], ["split_pdf"], {}),
    ("mấy ảnh chụp giấy tờ này làm thành file pdf như scan, đen trắng", J, ["scan_to_pdf"], {0: {"tone": "bw"}}),
    ("gộp mấy tấm ảnh này thành 1 file pdf", J, ["images_to_pdf"], {}),
    ("nén ảnh cho nhỏ lại, cạnh dài 1280", J, ["compress_images"], {0: {"maxPixels": 1280}}),
    ("gộp dữ liệu các file excel quý thành một bảng", X, ["stack_excel"], {}),
    ("chuyển word sang pdf, gộp, đánh số trang kiểu 1/10, bỏ trang bìa, rồi nén", W, ["to_pdf", "merge_pdf", "number_pages", "compress_pdf"], {2: {"format": "x_y", "skipFirst": 1}}),
    ("đọc chữ trong ảnh chụp ra file word", J, ["ocr"], {0: {"output": "docx"}}),
    ("gửi file này qua email cho sếp", P, [], {}),
    ("in 2 bản hợp đồng này", P, [], {}),
    ("dịch file pdf này sang tiếng Anh rồi gộp với phụ lục", P, ["merge_pdf"], {}),
]
ok_plan = ok_opt = 0
for text, files, want, opts in CASES:
    r = subprocess.run([BIN, "ai_command_plan", json.dumps({"text": text, "files": files})], capture_output=True, text=True)
    err = r.stderr
    i = err.find("{\n")
    plan = json.loads(err[i:]) if i >= 0 else {}
    got = [s["action"] for s in plan.get("steps", [])]
    good = got == want and (not plan.get("problems") or not want)
    opt_good = good
    if good:
        for k, kv in opts.items():
            o = plan["steps"][k]["options"]
            for key, val in kv.items():
                if isinstance(val, str) and "|" in val:
                    if o.get(key) not in val.split("|"):
                        opt_good = False
                elif o.get(key) != val:
                    opt_good = False
    ok_plan += good
    ok_opt += opt_good
    mark = "✓" if opt_good else ("~" if good else "✗")
    print(f"{mark} {text}\n    → {[(s['action'], s['options']) for s in plan.get('steps', [])]}  {plan.get('problems') or ''} | {plan.get('reply','')}")
print(f"\nĐúng chuỗi bước: {ok_plan}/{len(CASES)} · đúng cả tuỳ chọn: {ok_opt}/{len(CASES)}")
