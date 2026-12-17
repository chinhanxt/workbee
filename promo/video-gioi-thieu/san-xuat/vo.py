#!/usr/bin/env python3
"""Lồng tiếng video giới thiệu Workbee: mỗi câu trong script.json đọc 2 lần (giọng Thuyết Minh, VieNeu),
cắt lặng hai đầu, chậm 0.93×, ghi audio/takes/<id>-<k>.wav (48 kHz). Chọn take + voice_room ở bước sau."""
import json, os, pathlib, sys
import numpy as np
import soundfile as sf

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(pathlib.Path.home() / "video-studio/bin"))
import voice_engine as ve

VOICE = os.environ.get("VOICE", "Thuyết Minh")
VO_DIR = os.environ.get("VO_DIR", "audio")
SPEED = 0.93
TAKES = int(os.environ.get("TAKES", "2"))
lines = json.loads((HERE / "script.json").read_text())
# python3 vo.py L04 L06 … : thu lại các câu này (xoá take cũ, 3 take mới)
REDO = set(sys.argv[1:])
if REDO:
    TAKES = 3
    for f in (HERE / VO_DIR / "takes").glob("*.wav"):
        if f.stem.split("-")[0] in REDO:
            f.unlink()
    lines = [l for l in lines if l["id"] in REDO]
out = HERE / VO_DIR / "takes"
out.mkdir(parents=True, exist_ok=True)
eng = ve.Engines()
jobs, names = [], []
for l in lines:
    for k in range(TAKES):
        p = out / f"{l['id']}-{k}.wav"
        if p.exists():
            continue
        jobs.append(dict(spec=VOICE, text=l["say"], speed=SPEED, temperature=(0.7, 0.85, 0.95)[k]))
        names.append(p)
print(f"{len(jobs)} đoạn cần đọc", flush=True)
for i in range(0, len(jobs), 8):
    wavs = eng.synth_many(jobs[i:i + 8])
    for p, a in zip(names[i:i + 8], wavs):
        a = ve.trim_sil(np.asarray(a, dtype=np.float32))
        sf.write(p, a, ve.SR, subtype="PCM_16")
        print(p.name, f"{len(a) / ve.SR:.2f}s", flush=True)
eng.close()
