# Chấm "viết công thức Excel": 8 câu hỏi có đáp án số, tính công thức bằng LibreOffice (headless) trên bảng thật.
# Dùng: python3 formula_eval.py <qwen4b|qwen9b> <1|2 (số lượt: 2 = có tự soát)>
import json, re, subprocess, sys, tempfile, time, urllib.request, zipfile
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import eval as E

name, passes = sys.argv[1], int(sys.argv[2])
variant = sys.argv[3] if len(sys.argv) > 3 else "date"
SHEET = """- Cột A ("STT"): ví dụ 1 | 2 | 3
- Cột B ("Họ và tên"): ví dụ Nguyễn Thị Hồng Nhung | Trần Văn Đức | Lê Hoàng Yến
- Cột C ("Ngày sinh"): ví dụ 12/03/1990 | 05/07/1987 | 21/11/1995
- Cột D ("Chức vụ"): ví dụ Trưởng phòng | Phó phòng | Chuyên viên
- Cột E ("Lương (đồng)"): ví dụ 18500000 | 15200000 | 11750000"""
ROWS = [(1, "Nguyễn Thị Hồng Nhung", "12/03/1990", "Trưởng phòng", 18500000), (2, "Trần Văn Đức", "05/07/1987", "Phó phòng", 15200000),
        (3, "Lê Hoàng Yến", "21/11/1995", "Chuyên viên", 11750000), (4, "Phạm Quốc Bảo", "30/01/1999", "Nhân viên", 9800000)]
QS = [("Đếm số người sinh trước năm 1995", 2), ("Đếm số người sinh trong tháng 3", 1), ("Tổng lương của Trưởng phòng và Phó phòng", 33700000),
      ("Tìm lương của Lê Hoàng Yến", 11750000), ("Lương cao nhất", 18500000), ("Lương trung bình", 13812500),
      ("Đếm số người có lương từ 12 triệu trở lên", 2), ("Tổng lương của những người sinh từ năm 1990 trở đi", 40050000)]
RULES_DATE = ("Trước khi viết, tìm trong danh sách cột ở trên cột nào chứa dữ liệu cần dùng và ghi đúng chữ cột đó; dùng vùng từ dòng 2 tới dòng 5. "
         "Tên hàm tiếng Anh, dấu phẩy ngăn tham số. Cột ghi ngày dạng chữ dd/mm/yyyy: năm là VALUE(RIGHT(ô,4)), tháng là VALUE(MID(ô,4,2)); "
         "KHÔNG so sánh chuỗi ngày với nhau. Đếm/cộng theo điều kiện tính trên từng ô thì dùng SUMPRODUCT.")
RULES_PLAIN = ("Dùng đúng chữ cột theo tiêu đề trong danh sách trên; vùng dữ liệu từ dòng 2 tới dòng 5. Tên hàm tiếng Anh, dấu phẩy ngăn tham số. "
               "Không ghi tên sheet trong công thức (công thức đặt cùng sheet). "
               "Chọn hàm đơn giản nhất làm được việc (SUM, AVERAGE, MAX, COUNTIF, SUMIF, SUMIFS, INDEX/MATCH...). "
               "Chỉ khi cần năm/tháng từ cột ngày dạng chữ dd/mm/yyyy mới dùng VALUE(RIGHT(ô,4)) / VALUE(MID(ô,4,2)) kèm SUMPRODUCT.")
RULES = RULES_DATE if variant.startswith("date") else RULES_PLAIN

def first(q):
    return f"Bảng tính của người dùng:\nSheet \"Lương\", tiêu đề ở dòng 1, dữ liệu từ dòng 2 tới dòng 5:\n{SHEET}\n\nViết MỘT công thức Excel cho yêu cầu: \"{q}\".\n{RULES}\nTrả lời đúng 2 dòng:\nCÔNG THỨC: =...\nGIẢI THÍCH: ..."

def review(q, f):
    return f"Bảng tính của người dùng:\nSheet \"Lương\", tiêu đề ở dòng 1, dữ liệu từ dòng 2 tới dòng 5:\n{SHEET}\n\nYêu cầu: \"{q}\".\nCông thức đề xuất: {f}\n\nKiểm tra: đúng cột chưa, đúng điều kiện chưa, đúng kiểu dữ liệu chưa. {RULES}\nNếu đúng, chép lại nguyên công thức; nếu sai, viết lại đúng. Trả lời đúng 2 dòng:\nCÔNG THỨC: =...\nGIẢI THÍCH: ..."

def ask(prompt):
    body = {"messages": [{"role": "user", "content": prompt}], "temperature": 0, "max_tokens": 600, "chat_template_kwargs": {"enable_thinking": False}}
    req = urllib.request.Request(f"http://127.0.0.1:{E.PORT}/v1/chat/completions", json.dumps(body).encode(), {"Content-Type": "application/json"})
    return json.loads(urllib.request.urlopen(req, timeout=300).read())["choices"][0]["message"]["content"]

def parse(r):
    m = re.search(r"CÔNG THỨC:\s*`*(=[^\n`]+)", r) or re.search(r"(=[A-Z][^\n`]+)", r)
    return m.group(1).strip().rstrip("*").strip() if m else ""

def evaluate(formulas):
    """Ghi bảng + công thức (nguyên dạng Excel) vào xlsx, LibreOffice tính và xuất CSV, đọc kết quả."""
    import openpyxl
    d = Path(tempfile.mkdtemp())
    wb = openpyxl.Workbook(); ws = wb.active; ws.title = "Lương"
    ws.append(["STT", "Họ và tên", "Ngày sinh", "Chức vụ", "Lương (đồng)"])
    for r in ROWS:
        ws.append(list(r))
    for i in range(2, 6):
        ws.cell(i, 3).number_format = "@"
    for i, f in enumerate(formulas):
        ws.cell(10 + i, 7).value = f.replace(";", ",") if f else ""
    wb.save(d / "t.xlsx")
    subprocess.run(["soffice", "--headless", "--convert-to", "csv:Text - txt - csv (StarCalc):44,34,76,1", "--outdir", str(d), str(d / "t.xlsx")], capture_output=True, timeout=120)
    lines = (d / "t.csv").read_text().splitlines() if (d / "t.csv").exists() else []
    out = []
    for i in range(len(formulas)):
        row = lines[9 + i].split(",") if len(lines) > 9 + i else []
        out.append(row[6].strip('"') if len(row) > 6 else "")
    return out

def cell(v):
    if isinstance(v, (int, float)):
        return f'<table:table-cell office:value-type="float" office:value="{v}"/>'
    return f'<table:table-cell office:value-type="string"><text:p>{esc(str(v))}</text:p></table:table-cell>'

model, mmproj, _ = E.CONFIGS[name]
srv = subprocess.Popen([str(E.LAB / "bin/llama-server"), "-m", str(E.M / model), "--port", str(E.PORT), "-c", "8192", "--jinja", "--no-webui", "--device", "Vulkan0"],
                       stdout=open(f"/tmp/fx-{name}.log", "w"), stderr=subprocess.STDOUT)
try:
    for _ in range(240):
        try:
            if json.loads(urllib.request.urlopen(f"http://127.0.0.1:{E.PORT}/health", timeout=2).read()).get("status") == "ok": break
        except Exception: pass
        time.sleep(1)
    formulas = []
    for q, _ in QS:
        f = parse(ask(first(q)))
        if passes == 2:
            f2 = parse(ask(review(q, f)))
            f = f2 or f
        formulas.append(f)
    vals = evaluate(formulas)
    if variant.endswith("fix"):
        # Sửa theo lỗi thật: công thức báo lỗi thì đưa lỗi + kết quả cho AI sửa, tối đa 2 lần.
        for _ in range(2):
            bad = [i for i, v in enumerate(vals) if not v or v.startswith(("#", "Err"))]
            if not bad:
                break
            for i in bad:
                q = QS[i][0]
                prompt = (first(q) + f"\n\nLần trước bạn viết {formulas[i]} nhưng Excel báo lỗi {vals[i] or 'không tính được'}. "
                          "Viết lại công thức đúng, sửa đúng chỗ gây lỗi.")
                formulas[i] = parse(ask(prompt)) or formulas[i]
            vals = evaluate(formulas)
    ok = 0
    for (q, want), f, v in zip(QS, formulas, vals + [""] * len(QS)):
        try: good = abs(float(v) - want) < 0.5
        except Exception: good = False
        ok += good
        print(("ĐÚNG" if good else "SAI "), q, "|", f, "→", v)
    print(f"== {name} {passes} lượt, lời dặn {variant}: {ok}/{len(QS)}")
finally:
    srv.terminate(); srv.wait(30)
