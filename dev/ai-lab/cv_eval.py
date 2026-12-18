"""Rút tiêu chí từ tin tuyển dụng rồi sàng lọc 8 CV; so với đáp án."""
import json, subprocess, sys, time

BIN = "/home/chinhan/workbee/target/release/examples/ai_tool"
D = "/tmp/cvtest"


def call(name, args):
    r = subprocess.run([BIN, name, json.dumps(args, ensure_ascii=False)], capture_output=True, text=True)
    e = r.stderr
    body = e[e.rfind("\n---"):]
    body = body[body.find("{"):]
    if "LỖI" in e[-500:]:
        print(e[-800:])
        sys.exit(1)
    return json.loads(body)


t = time.time()
crit = call("ai_cv_criteria", {"requirements": open(f"{D}/tin-tuyen-dung.txt").read()})["criteria"]
print(f"Tiêu chí ({time.time() - t:.0f}s):")
for c in crit:
    print("  ", "[BẮT BUỘC]" if c["must"] else "[ưu tiên] ", c["text"])
t = time.time()
r = call("ai_cv_screen", {"files": [D], "criteria": crit, "position": "Kế toán tổng hợp"})
print(f"\nSàng lọc {len(r['candidates'])} CV ({time.time() - t:.0f}s) → {r['output']}")
# Đáp án: đạt đủ bắt buộc = A, B, H; thiếu bắt buộc: C (2 năm), D (không MISA), E (trái ngành), F (cao đẳng), G (mới ra trường)
should_pass = {"Trần Thị Mai", "Lê Văn Hùng", "Hoàng Ngọc Ánh"}
ok = 0
for i, c in enumerate(r["candidates"], 1):
    good = c["mustOk"] == (c["name"] in should_pass)
    ok += good
    miss = [k["criterion"] for k in c["checks"] if k["verdict"] == "missing"]
    unclear = [k["criterion"] for k in c["checks"] if k["verdict"] == "unclear"]
    print(f"{'✓' if good else '✗'} {i}. {c['name']:<18} {c['score']:>3} điểm  đủ bắt buộc={c['mustOk']}  {c['phone']} {c['email']}  năm KN={c['years']}")
    if miss:
        print("      không đạt:", "; ".join(miss))
    if unclear:
        print("      chưa rõ:", "; ".join(unclear))
print(f"\nĐúng đủ/thiếu tiêu chí bắt buộc: {ok}/{len(r['candidates'])}")
top3 = {c["name"] for c in r["candidates"][:3]}
print("Top 3 đúng:", top3 == should_pass, top3)
