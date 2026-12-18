# Chấm đọc chữ viết tay tiếng Việt (30 dòng thật, HenryBui/vietnamese_handwriting_line_ocr, phần test).
# Dùng: python3 hw_eval.py <cấu hình trong eval.py>; kết quả results/hw-<tên>.json
import base64, json, subprocess, sys, time, urllib.request
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import eval as E
name = sys.argv[1]
model, mmproj, kind = E.CONFIGS[name]
H = E.LAB / "samples/hw"; truth = json.loads((H / "truth.json").read_text())
srv = subprocess.Popen([str(E.LAB / "bin/llama-server"), "-m", str(E.M / model), "--mmproj", str(E.M / mmproj), "--port", str(E.PORT),
                        "-c", "8192", "--jinja", "--no-webui", "--device", "Vulkan0"], stdout=open(f"/tmp/hw-{name}.log", "w"), stderr=subprocess.STDOUT)
try:
    for _ in range(240):
        try:
            if json.loads(urllib.request.urlopen(f"http://127.0.0.1:{E.PORT}/health", timeout=2).read()).get("status") == "ok": break
        except Exception: pass
        time.sleep(1)
    prompt = "OCR:" if kind == "paddle" else "Chép lại chính xác dòng chữ viết tay tiếng Việt trong ảnh, giữ dấu thanh. Chỉ trả về chữ, không giải thích."
    rows, total_cer, t0 = [], 0.0, time.time()
    for img, ref in truth.items():
        data = base64.b64encode((H / img).read_bytes()).decode()
        out, dt, _ = E.chat([{"type": "image_url", "image_url": {"url": f"data:image/jpeg;base64,{data}"}}, {"type": "text", "text": prompt}], 300)
        c = E.cer(ref, out); total_cer += c
        rows.append({"img": img, "ref": ref, "out": out.strip(), "cer": round(c, 3)})
    res = {"model": name, "cer_tb": round(total_cer / len(truth), 4), "chinh_xac_ky_tu": round(1 - total_cer / len(truth), 4), "giay": round(time.time() - t0, 1), "rows": rows}
    (E.LAB / "results" / f"hw-{name}.json").write_text(json.dumps(res, ensure_ascii=False, indent=1))
    print(json.dumps({k: v for k, v in res.items() if k != "rows"}, ensure_ascii=False))
finally:
    srv.terminate(); srv.wait(30)
