#!/usr/bin/env python3
"""Chọn take tốt nhất mỗi câu: Whisper large-v3-turbo nghe lại, so với lời đọc (say) theo sai số từ.
Ghi audio/pick.json {id: {take, wer, heard, dur, sps}}."""
import json, os, pathlib, re, site, unicodedata

for sp in site.getsitepackages() + [site.getusersitepackages()]:
    for sub in ("nvidia/cublas/lib", "nvidia/cudnn/lib"):
        p = pathlib.Path(sp) / sub
        if p.exists():
            os.environ["LD_LIBRARY_PATH"] = f"{p}:{os.environ.get('LD_LIBRARY_PATH', '')}"
from faster_whisper import WhisperModel

HERE = pathlib.Path(__file__).resolve().parent
VO_DIR = os.environ.get("VO_DIR", "audio")
lines = json.loads((HERE / "script.json").read_text())


def words(s):
    s = unicodedata.normalize("NFC", s.lower())
    return re.sub(r"[^\w\s]", " ", s).split()


def wer(ref, hyp):
    d = list(range(len(hyp) + 1))
    for i, a in enumerate(ref, 1):
        prev, d[0] = d[0], i
        for j, b in enumerate(hyp, 1):
            cur = min(d[j] + 1, d[j - 1] + 1, prev + (a != b))
            prev, d[j] = d[j], cur
    return d[-1] / max(1, len(ref))


m = WhisperModel("mobiuslabsgmbh/faster-whisper-large-v3-turbo", device="cuda", compute_type="int8_float16")
res = {}
for l in lines:
    # tên tiếng Anh đọc phiên âm: so phần còn lại (bỏ từ phiên âm khỏi cả hai phía)
    ref = [w for w in words(l["say"]) if w not in {"uốc", "uơ", "bi", "uốt", "ếch", "xeo", "pê", "đê", "ép", "phai", "kiu", "a", "uyn", "đâu", "mắc", "ô", "ét", "li", "nớt"}]
    best = None
    for p in sorted((HERE / VO_DIR / "takes").glob(f"{l['id']}-*.wav")):
        k = int(p.stem.split("-")[1])
        segs, info = m.transcribe(str(p), language="vi", beam_size=5)
        heard = " ".join(s.text for s in segs).strip()
        hyp = [w for w in words(heard)]
        # chỉ tính các từ thuần Việt có trong ref
        e = wer(ref, [w for w in hyp if w in set(ref)] if False else hyp)
        e2 = wer(ref, [w for w in hyp if w not in {"word", "excel", "pdf", "workbee", "qr", "windows", "macos", "linux", "file", "scan"}])
        score = min(e, e2)
        syl = len(words(l["say"]))
        cand = dict(take=k, wer=round(score, 3), heard=heard, dur=round(info.duration, 2), sps=round(syl / info.duration, 2))
        if best is None or cand["wer"] < best["wer"] - 1e-9:
            best = cand
    res[l["id"]] = best
    print(l["id"], best["take"], best["wer"], best["sps"], "|", best["heard"], flush=True)
(HERE / VO_DIR / "pick.json").write_text(json.dumps(res, ensure_ascii=False, indent=1))
