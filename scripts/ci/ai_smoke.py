#!/usr/bin/env python3
"""Chạy thật các tính năng AI trên máy đang chạy (Windows / macOS / Linux) bằng example `ai_tool`:
tải gói thật (kiểm SHA-256), chạy bộ máy thật, kiểm kết quả. Dùng trong .github/workflows/ai-smoke.yml.

    python3 scripts/ci/ai_smoke.py <đường dẫn ai_tool> <thư mục làm việc> [--packs photo,lite,listen]
"""
import json
import re
import os
import shutil
import subprocess
import sys
import time
import unicodedata
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
FIXTURES = HERE / "fixtures"
# Ảnh chân dung phạm vi công cộng (ảnh chính thức của chính phủ Mỹ) — tải lúc chạy, không để trong repo.
PORTRAIT_URL = "https://upload.wikimedia.org/wikipedia/commons/thumb/8/8d/President_Barack_Obama.jpg/960px-President_Barack_Obama.jpg"

results: list[tuple[str, bool, str, float]] = []


def run(tool: Path, name: str, args: dict, timeout: int = 3600) -> dict:
    """Chạy một việc; trả JSON kết quả, ném lỗi kèm nhật ký nếu việc báo lỗi."""
    proc = subprocess.run([str(tool), name, json.dumps(args, ensure_ascii=False)], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout)
    err = proc.stderr
    if proc.returncode != 0 or "LỖI:" in err:
        raise RuntimeError(f"{name} lỗi (mã {proc.returncode}):\n{err[-3000:]}")
    start = err.rfind("\n---")
    body = err[err.find("\n", start + 1) + 1 :] if start >= 0 else err
    return json.loads(body[body.find("{") :])


def check(title: str, fn) -> None:
    started = time.time()
    try:
        detail = fn() or ""
        results.append((title, True, str(detail), time.time() - started))
        print(f"✓ {title} ({time.time() - started:.1f}s) {detail}", flush=True)
    except Exception as e:  # noqa: BLE001 — báo đủ mọi lỗi vào bảng tổng kết
        results.append((title, False, str(e)[-1500:], time.time() - started))
        print(f"✗ {title}: {e}", flush=True)


def words(s: str) -> list[str]:
    return re.sub(r"[^\w\s]", " ", unicodedata.normalize("NFC", s.lower())).split()


def edits(r: list[str], h: list[str]) -> int:
    prev = list(range(len(h) + 1))
    for i, a in enumerate(r, 1):
        cur = [i]
        for j, b in enumerate(h, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (a != b)))
        prev = cur
    return prev[-1]


def norm(s: str) -> str:
    return unicodedata.normalize("NFC", s).upper()


def image_size(path: Path) -> tuple[int, int]:
    """Cỡ ảnh JPEG đọc thẳng từ khung SOF (không cần thư viện ảnh)."""
    data = path.read_bytes()
    i = 2
    while i < len(data):
        if data[i] != 0xFF:
            i += 1
            continue
        marker = data[i + 1]
        if marker in (0xC0, 0xC1, 0xC2):
            h = int.from_bytes(data[i + 5 : i + 7], "big")
            w = int.from_bytes(data[i + 7 : i + 9], "big")
            return w, h
        i += 2 + int.from_bytes(data[i + 2 : i + 4], "big")
    raise ValueError("không đọc được cỡ ảnh")


def main() -> int:
    tool = Path(sys.argv[1]).resolve()
    work = Path(sys.argv[2]).resolve()
    packs = {"photo", "lite"}
    if "--packs" in sys.argv:
        packs = set(sys.argv[sys.argv.index("--packs") + 1].split(","))
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)

    def doc_photo():
        d = work / "scan"
        d.mkdir()
        shutil.copy(FIXTURES / "chup-tren-ban.jpg", d)
        r = run(tool, "scan_clean", {"files": [str(d / "chup-tren-ban.jpg")], "tone": "bw"})
        assert r["cropped"] == 1, f"không cắt được tờ giấy: {r}"
        pdf = Path(r["reports"][-1]["output"])
        assert pdf.exists() and pdf.read_bytes()[:5] == b"%PDF-", "không ra PDF"
        return f"{pdf.stat().st_size // 1024} KB"

    check("Làm sạch ảnh chụp tài liệu → PDF", doc_photo)

    if "photo" in packs:
        def photo():
            run(tool, "ai_install", {"pack": "photo"})
            d = work / "photo"
            d.mkdir()
            portrait = d / "chan-dung.jpg"
            req = urllib.request.Request(PORTRAIT_URL, headers={"User-Agent": "workbee-ci/1.0"})
            portrait.write_bytes(urllib.request.urlopen(req, timeout=60).read())
            r = run(tool, "id_photo", {"files": [str(portrait)], "size": "3x4", "background": "blue", "sheet": True})
            rep = r["reports"][0]
            assert rep["ok"], rep["message"]
            size = image_size(Path(rep["output"]))
            assert size == (354, 472), f"cỡ ảnh {size}"
            return f"{size[0]}×{size[1]} px, {rep['message']}"

        check("Gói ảnh thẻ: tải + tách nền + tìm mặt (tract)", photo)

    if "lite" in packs:
        def install_lite():
            r = run(tool, "ai_install", {"pack": "assistant_lite"}, timeout=5400)
            pack = next(p for p in r["status"]["packs"] if p["id"] == "assistant_lite")
            assert pack["installed"] and r["status"]["assistant"] is not None, pack
            return "đã tải, SHA-256 khớp"

        check("Gói trợ lý nhẹ: tải bộ máy + model", install_lite)

        def ocr():
            d = work / "ocr"
            d.mkdir()
            shutil.copy(FIXTURES / "cong-van.png", d)
            r = run(tool, "ai_read", {"files": [str(d / "cong-van.png")], "output": "md"})
            out = Path(r["reports"][0]["output"])
            # "HOÀ" và "HÒA" đều đúng chính tả: đưa về một kiểu trước khi so.
            text = norm(out.read_text(encoding="utf-8")).replace("HÒA", "HOÀ")
            want = ["CỘNG HOÀ XÃ HỘI CHỦ NGHĨA VIỆT NAM", "1234/QĐ-UBND", "CHUYỂN ĐỔI SỐ", "20/12/2026"]
            found = [w for w in want if norm(w) in text]
            assert len(found) >= 3, f"chỉ thấy {found} trong:\n{text[:800]}"
            return f"{len(found)}/{len(want)} cụm chính đúng"

        check("Đọc giấy tờ bằng AI (llama-server nhìn ảnh)", ocr)

        def command():
            d = work / "cmd"
            d.mkdir()
            files = []
            for n in ["a.pdf", "b.pdf"]:
                (d / n).write_bytes(b"")
                files.append(str(d / n))
            r = run(tool, "ai_command_plan", {"text": "gộp các pdf rồi đánh số trang ở góc dưới bên phải", "files": files})
            got = [s["action"] for s in r["steps"]]
            assert got == ["merge_pdf", "number_pages"] and not r["problems"], r
            return " → ".join(s["label"] for s in r["steps"])

        check("Ra lệnh bằng lời: lập các bước", command)

    if "listen" in packs:
        def install_listener():
            r = run(tool, "ai_install", {"pack": "listener"}, timeout=5400)
            assert r["status"]["listener"], r["status"]
            return "đã tải, SHA-256 khớp"

        check("Gói nghe ghi âm: tải bộ máy + model", install_listener)

        def listen():
            d = work / "listen"
            d.mkdir()
            shutil.copy(FIXTURES / "nghien-cuu-ai.wav", d)
            # Có gói trợ lý thì thêm dấu câu luôn: kiểm cả lớp chặn AI làm rơi chữ.
            punct = "lite" in packs
            r = run(tool, "ai_transcribe", {"files": [str(d / "nghien-cuu-ai.wav")], "outputs": ["txt"], "punctuate": punct})
            rep = r["reports"][0]
            assert rep["ok"], rep["message"]
            hyp = re.sub(r"\[\d+:\d+(:\d+)?\]", " ", Path(rep["output"]).read_text(encoding="utf-8"))
            ref = "Nghiên cứu Trí tuệ nhân tạo bao gồm tạo ra những cỗ máy tự động hóa các tác vụ đòi hỏi hành vi thông minh."
            wer = edits(words(ref), words(hyp)) / len(words(ref))
            assert wer <= 0.2, f"sai {wer:.0%}: {hyp.strip()}"
            return f"sai {wer:.0%} từ{' (có dấu câu)' if punct else ''}: {hyp.strip()[:120]}"

        check("Chép lời ghi âm tiếng Việt (giọng thật, FLEURS)", listen)

    summary = ["| Việc | Kết quả | Thời gian | Chi tiết |", "|---|---|---|---|"]
    for title, ok, detail, sec in results:
        summary.append(f"| {title} | {'✅' if ok else '❌'} | {sec:.0f} s | {detail.splitlines()[0][:160] if detail else ''} |")
    text = "\n".join(summary)
    print("\n" + text)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write(f"### AI trên {sys.platform}\n\n{text}\n")
    return 0 if all(ok for _, ok, _, _ in results) else 1


if __name__ == "__main__":
    sys.exit(main())
