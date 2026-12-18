# Chấm model AI cục bộ cho Workbee: OCR (CER), bảng, hoá đơn → JSON, tác vụ văn bản tiếng Việt, tốc độ.
# Dùng: python3 eval.py <tên cấu hình> ; kết quả ghi results/<tên>.json
import base64, json, subprocess, sys, time, unicodedata, urllib.request
from pathlib import Path

LAB = Path.home() / "ai-lab"; M = LAB / "models"; S = LAB / "samples"
TRUTH = json.loads((S / "truth.json").read_text())
CONFIGS = {
    "paddle":    ("paddleocr-vl.gguf", "paddleocr-vl-mmproj.gguf", "paddle"),
    "paddle-vi": ("paddleocr-vl-vi.gguf", "paddleocr-vl-vi-mmproj.gguf", "paddle"),
    "qwen4b":    ("qwen35-4b.gguf", "qwen35-4b-mmproj.gguf", "general"),
    "qwen2b":    ("qwen35-2b.gguf", "qwen35-2b-mmproj.gguf", "general"),
    "minicpm47": ("minicpm47.gguf", "minicpm47-mmproj.gguf", "general"),
    "minicpm46": ("minicpm46.gguf", "minicpm46-mmproj.gguf", "general"),
    "qwen9b":    ("qwen35-9b.gguf", "qwen35-9b-mmproj.gguf", "general"),
}
PORT = 18733
import os; NGL = os.environ.get("NGL", "999")

def norm(s): return unicodedata.normalize("NFC", " ".join(s.split()))
def cer(ref, hyp):
    a, b = norm(ref), norm(hyp); prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1): cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1] / max(1, len(a))

def chat(content, max_tokens=1500, schema=None):
    body = {"messages": [{"role": "user", "content": content}], "temperature": 0, "max_tokens": max_tokens,
            "chat_template_kwargs": {"enable_thinking": False}}
    if schema: body["response_format"] = {"type": "json_object"}
    req = urllib.request.Request(f"http://127.0.0.1:{PORT}/v1/chat/completions", json.dumps(body).encode(), {"Content-Type": "application/json"})
    t = time.time(); r = json.loads(urllib.request.urlopen(req, timeout=600).read()); dt = time.time() - t
    tim = r.get("timings", {})
    return r["choices"][0]["message"]["content"] or "", round(dt, 2), round(tim.get("predicted_per_second", 0), 1)

def img(name, prompt):
    data = base64.b64encode((S / name).read_bytes()).decode(); mime = "image/jpeg" if name.endswith("jpg") else "image/png"
    return [{"type": "image_url", "image_url": {"url": f"data:{mime};base64,{data}"}}, {"type": "text", "text": prompt}]

def main(name):
    model, mmproj, kind = CONFIGS[name]
    srv = subprocess.Popen([str(LAB / "bin/llama-server"), "-m", str(M / model), "--mmproj", str(M / mmproj), "--port", str(PORT),
                            "-ngl", NGL, "-c", "16384", "--jinja", "--no-webui"] + (["--device", os.environ["DEV"]] if os.environ.get("DEV") else []) + (["-t", os.environ["THREADS"]] if os.environ.get("THREADS") else []), stdout=open(f"/tmp/srv-{name}.log", "w"), stderr=subprocess.STDOUT)
    try:
        for _ in range(240):
            try:
                if json.loads(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/health", timeout=2).read()).get("status") == "ok": break
            except Exception: pass
            time.sleep(1)
        res = {"model": name}
        ocr_p = "OCR:" if kind == "paddle" else "Chép lại chính xác toàn bộ chữ trong ảnh theo đúng thứ tự dòng. Chỉ trả về chữ, không giải thích."
        for s in ["cong-van", "cong-van-chup"]:
            out, dt, tps = chat(img(s + (".jpg" if "chup" in s else ".png"), ocr_p))
            res[s] = {"cer": round(cer(TRUTH[s], out), 4), "sec": dt, "tps": tps, "out": out}
        tab_p = "Table Recognition:" if kind == "paddle" else "Chuyển bảng trong ảnh thành bảng Markdown, giữ nguyên chữ."
        out, dt, tps = chat(img("bang-luong.png", tab_p))
        cells = [c for row in TRUTH["bang-luong"] for c in row]
        res["bang"] = {"cells_found": sum(norm(c) in norm(out) for c in cells), "cells": len(cells), "sec": dt, "out": out}
        if kind == "general":
            out, dt, tps = chat(img("hoa-don.png", 'Đọc hoá đơn và trả về JSON đúng các khoá: {"so": số hoá đơn, "ngay": "dd/mm/yyyy", "mst_ban": mã số thuế bên bán, "tong": tổng thanh toán (chỉ chữ số), "thue": tiền thuế (chỉ chữ số)}.'), schema=True)
            try: got = json.loads(out)
            except Exception: got = {}
            t = TRUTH["hoa-don"]
            res["hoa_don"] = {"dung": sum(str(got.get(k, "")).replace(".", "").replace(" ", "") == v for k, v in t.items()), "tong": len(t), "sec": dt, "out": out}
            text = TRUTH["cong-van"]
            for key, prompt in {
                "tom_tat": f"Tóm tắt công văn sau trong 3 gạch đầu dòng, nêu rõ việc phải làm và hạn chót:\n\n{text}",
                "soan": "Soạn một công văn hành chính đúng thể thức Nghị định 30/2020/NĐ-CP (chỉ phần nội dung, không cần quốc hiệu) từ ý chính: Phòng Tài chính đề nghị các phòng nộp dự toán ngân sách 2027 trước 10/12/2026; nộp bản giấy và file Excel qua email; liên hệ chị Lan 0912 345 678.",
                "sua_loi": "Sửa lỗi chính tả và văn phong hành chính cho đoạn sau, chỉ trả về đoạn đã sửa: 'Kính gữi các phòng ban. Hiện nay tình hình triễn khai còn chậm chể, đề nghị các đơn vị khẩn chương hoàn thành và báo cáo sớm nhứt.'",
                "dich": "Dịch sang tiếng Anh trang trọng: 'Đề nghị Thủ trưởng các đơn vị nghiêm túc thực hiện và báo cáo kết quả trước ngày 20/12/2026.'",
            }.items():
                out, dt, tps = chat(prompt, 900)
                res[key] = {"sec": dt, "tps": tps, "out": out}
        (LAB / "results").mkdir(exist_ok=True); (LAB / "results" / f"{name}.json").write_text(json.dumps(res, ensure_ascii=False, indent=1))
        print(json.dumps({k: ({kk: vv for kk, vv in v.items() if kk != "out"} if isinstance(v, dict) else v) for k, v in res.items()}, ensure_ascii=False))
    finally:
        srv.terminate(); srv.wait(30)

if __name__ == "__main__": main(sys.argv[1])
