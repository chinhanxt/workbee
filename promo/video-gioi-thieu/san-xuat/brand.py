#!/usr/bin/env python3
"""Thử các cách phiên âm tên Workbee: mỗi cách đọc trong câu ngắn 3 lần, Whisper nghe lại."""
import pathlib, sys
import numpy as np, soundfile as sf
sys.path.insert(0, str(pathlib.Path.home() / "video-studio/bin"))
import voice_engine as ve
from faster_whisper import WhisperModel

HERE = pathlib.Path(__file__).resolve().parent
out = HERE / "audio/brand"; out.mkdir(parents=True, exist_ok=True)
variants = ["Uốc bi", "Uơ bi", "Uớt bi", "Guốc bi", "Uốt bi", "Quơ-c bi"]
eng = ve.Engines()
jobs, names = [], []
for vi, v in enumerate(variants):
    for k in range(3):
        jobs.append(dict(spec="Thuyết Minh", text=f"{v} gom tất cả vào một phần mềm.", speed=0.93, temperature=0.75))
        names.append(out / f"v{vi}-{k}.wav")
wavs = eng.synth_many(jobs)
for p, a in zip(names, wavs):
    sf.write(p, ve.trim_sil(np.asarray(a, dtype=np.float32)), ve.SR, subtype="PCM_16")
eng.close()
m = WhisperModel("mobiuslabsgmbh/faster-whisper-large-v3-turbo", device="cuda", compute_type="int8_float16")
for vi, v in enumerate(variants):
    heard = []
    for k in range(3):
        segs, _ = m.transcribe(str(out / f"v{vi}-{k}.wav"), language="vi", beam_size=5)
        heard.append(" ".join(s.text for s in segs).strip().split(" gom")[0])
    print(f"{v:10s} → {heard}", flush=True)
