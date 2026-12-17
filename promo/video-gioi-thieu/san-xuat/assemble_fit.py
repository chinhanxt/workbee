#!/usr/bin/env python3
"""Ghép giọng MỚI vào đúng mốc bắt đầu của bản cũ (audio/timing.json) để hình đã dựng vẫn khớp.
VO_DIR=audio/thanh-binh: take chọn trong <VO_DIR>/pick.json → chậm 0.92× → voice_room → −18 LUFS từng câu;
câu dài hơn chỗ trống (tới câu sau trừ 0.3 s) thì co lại vừa (atempo, tối đa 1.12×). Ghi <VO_DIR>/vo.wav + timing.json."""
import json, os, pathlib, subprocess, tempfile
import numpy as np, soundfile as sf

HERE = pathlib.Path(__file__).resolve().parent
VO = HERE / os.environ.get("VO_DIR", "audio/thanh-binh")
ROOM = pathlib.Path.home() / "video-studio/youtube_AI/bin/voice_room.py"
SR, TEMPO, TOTAL = 48000, 0.92, 100.44
old = json.loads((HERE / "audio/timing.json").read_text())
pick = json.loads((VO / "pick.json").read_text())
tmp = pathlib.Path(tempfile.mkdtemp())
out = np.zeros(int((TOTAL + 2) * SR), np.float32)
timing, end_max = [], 0


def ff(src, dst, af):
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", str(src), "-af", af, "-ar", str(SR), "-ac", "1", str(dst)], check=True)


for i, l in enumerate(old):
    src = VO / f"takes/{l['id']}-{pick[l['id']]['take']}.wav"
    slot = (old[i + 1]["start"] if i + 1 < len(old) else TOTAL - 0.6) - l["start"] - 0.3
    raw = sf.info(str(src)).duration / TEMPO
    tempo = TEMPO * max(1.0, min(1.12, raw / slot))
    a1, a2, a3 = tmp / f"{l['id']}-1.wav", tmp / f"{l['id']}-2.wav", tmp / f"{l['id']}-3.wav"
    ff(src, a1, f"atempo={tempo:.4f}")
    subprocess.run(["/usr/bin/python3", str(ROOM), str(a1), str(a2)], check=True, capture_output=True)
    ff(a2, a3, "loudnorm=I=-18:TP=-1.5:LRA=11:linear=true")
    a, _ = sf.read(a3, dtype="float32")
    a = a.mean(axis=1) if a.ndim > 1 else a
    a *= min(1.0, 0.95 / max(1e-6, np.abs(a).max()))
    s0 = int(l["start"] * SR)
    out[s0:s0 + len(a)] += a
    d = len(a) / SR
    end_max = max(end_max, l["start"] + d)
    flag = " !!tràn" if d > slot + 0.3 else ""
    timing.append({"id": l["id"], "beat": l["beat"], "text": l["text"], "start": l["start"], "end": round(l["start"] + d, 3)})
    print(f"{l['id']} {l['start']:6.2f}–{l['start'] + d:6.2f} (cũ –{l['end']:6.2f}, chỗ {slot:.2f}s, tempo {tempo:.3f}){flag}")
out = out[: int(max(TOTAL, end_max + 0.5) * SR)]
sf.write(VO / "vo.wav", out, SR, subtype="PCM_16")
(VO / "timing.json").write_text(json.dumps(timing, ensure_ascii=False, indent=1))
print(f"vo.wav {len(out) / SR:.2f}s")
