"""Đo bộ nghe trên giọng người thật: FLEURS vi_vn (dev) và VIVOS (test), chạy đúng đường của app (ai_transcribe).
WER tính trên chữ thường, bỏ dấu câu (so được cả khi bật thêm dấu câu bằng AI).
    asr_real.py [số đoạn mỗi bộ]"""
import csv, json, random, re, shutil, subprocess, sys, time, unicodedata, wave
from pathlib import Path

LAB = Path.home() / "ai-lab"
BIN = Path.home() / "workbee/target/release/examples/ai_tool"
N = int(sys.argv[1]) if len(sys.argv) > 1 else 40
rng = random.Random(7)


def words(s):
    return re.sub(r"[^\w\s]", " ", unicodedata.normalize("NFC", s.lower())).split()


def edits(r, h):
    prev = list(range(len(h) + 1))
    for i, a in enumerate(r, 1):
        cur = [i]
        for j, b in enumerate(h, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (a != b)))
        prev = cur
    return prev[-1]


def fleurs():
    rows = list(csv.reader(open(LAB / "asr-data/fleurs/dev.tsv", encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE))
    seen, out = set(), []
    rng.shuffle(rows)
    for r in rows:  # mỗi câu một lần (cùng câu có nhiều người đọc)
        if r[0] in seen:
            continue
        seen.add(r[0])
        out.append((LAB / "asr-data/fleurs/dev" / r[1], r[2]))
        if len(out) == N:
            break
    return out


def vivos():
    base = LAB / "asr-data/vivos/vivos/test"
    truth = dict(line.strip().split(" ", 1) for line in open(base / "prompts.txt", encoding="utf-8") if " " in line)
    by_spk = {}
    for wav in sorted((base / "waves").glob("*/*.wav")):
        by_spk.setdefault(wav.parent.name, []).append(wav)
    out = []
    while len(out) < N:  # rải đều theo người đọc
        for spk in sorted(by_spk):
            if by_spk[spk] and len(out) < N:
                wav = by_spk[spk].pop(rng.randrange(len(by_spk[spk])))
                out.append((wav, truth[wav.stem]))
    return out


def seconds(p):
    out = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(p)], capture_output=True, text=True).stdout
    return float(out.strip() or 0)


def run(name, items, punctuate):
    work = LAB / f"asr-data/run-{name}-{int(punctuate)}"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir()
    files = []
    for i, (src, _) in enumerate(items):
        dst = work / f"{i:03d}.wav"
        shutil.copy(src, dst)
        files.append(str(dst))
    t = time.time()
    proc = subprocess.run([str(BIN), "ai_transcribe", json.dumps({"files": files, "outputs": ["txt"], "punctuate": punctuate})], capture_output=True, text=True)
    dt = time.time() - t
    err = proc.stderr
    body = err[err.rfind(chr(10) + "---"):]
    body = body[body.find("{"):]
    try:
        reps = json.loads(body).get("reports", [])
    except Exception:
        reps = []
        print("    không đọc được kết quả:", err[-800:])
    failed = [r for r in reps if not r["ok"]]
    if failed:
        print(f"    {len(failed)} đoạn lỗi, vd: {failed[0]['message'][:300]}")
    total_e = total_w = 0
    worst = []
    for i, (src, ref) in enumerate(items):
        txt = work / f"{i:03d}-chep-loi.txt"
        if not txt.exists():
            continue  # đoạn lỗi: đã đếm riêng ở trên
        hyp = re.sub(r"\[\d+:\d+(:\d+)?\]", " ", txt.read_text(encoding="utf-8"))
        r, h = words(ref), words(hyp)
        e = edits(r, h)
        total_e += e
        total_w += len(r)
        worst.append((e / max(1, len(r)), ref, hyp.strip()))
        if name == "vivos" and any(c.isdigit() for c in hyp):
            print(f"    ĐỔI SỐ: {ref} → {hyp.strip()}")
    audio = sum(seconds(s) for s, _ in items)
    worst.sort(reverse=True)
    return total_e / total_w, dt, audio, worst[:3]


for name, items in [("fleurs", fleurs()), ("vivos", vivos())]:
    for punct in (True,):
        wer, dt, audio, worst = run(name, items, punct)
        print(f"{name:7s} dấu câu={'có' if punct else 'không'}: WER {wer * 100:.1f}%  ({len(items)} đoạn, {audio:.0f}s âm thanh, chạy {dt:.0f}s)", flush=True)
        if punct:
            for w, ref, hyp in worst:
                print(f"    sai {w * 100:.0f}%  GỐC: {ref}\n              RA : {hyp}")
