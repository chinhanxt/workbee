#!/usr/bin/env python3
"""Ghép giọng: take đã chọn → chậm 0.92× (atempo) → voice_room → cân −18 LUFS từng câu → nối với khoảng lặng
(0.55 s trong cùng ý, 1.0 s khi sang ý mới, 0.35 s đệm đầu). Ghi audio/vo.wav + audio/timing.json."""
import json, pathlib, subprocess, tempfile
import numpy as np, soundfile as sf

HERE = pathlib.Path(__file__).resolve().parent
ROOM = pathlib.Path.home() / "video-studio/youtube_AI/bin/voice_room.py"
SR = 48000
TEMPO = 0.92
lines = json.loads((HERE / "script.json").read_text())
pick = json.loads((HERE / "audio/pick.json").read_text())
parts, timing, t = [np.zeros(int(0.35 * SR), np.float32)], [], 0.35
prev_beat = None
tmp = pathlib.Path(tempfile.mkdtemp())
for l in lines:
    src = HERE / f"audio/takes/{l['id']}-{pick[l['id']]['take']}.wav"
    slow, roomed = tmp / f"{l['id']}-slow.wav", tmp / f"{l['id']}-room.wav"
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", str(src), "-af", f"atempo={TEMPO}", "-ar", str(SR), "-ac", "1", str(slow)], check=True)
    subprocess.run(["/usr/bin/python3", str(ROOM), str(slow), str(roomed)], check=True, capture_output=True)
    norm = tmp / f"{l['id']}-norm.wav"
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", str(roomed), "-af", "loudnorm=I=-18:TP=-1.5:LRA=11:linear=true", "-ar", str(SR), "-ac", "1", str(norm)], check=True)
    a, sr = sf.read(norm, dtype="float32")
    if a.ndim > 1:
        a = a.mean(axis=1)
    peak = np.abs(a).max()
    if peak > 0.95:
        a *= 0.95 / peak
    if prev_beat is not None:
        gap = 0.55 if l["beat"] == prev_beat else 1.0
        parts.append(np.zeros(int(gap * SR), np.float32))
        t += gap
    dur = len(a) / SR
    timing.append({"id": l["id"], "beat": l["beat"], "text": l["text"], "start": round(t, 3), "end": round(t + dur, 3)})
    parts.append(a)
    t += dur
    prev_beat = l["beat"]
parts.append(np.zeros(int(1.0 * SR), np.float32))
vo = np.concatenate(parts)
sf.write(HERE / "audio/vo.wav", vo, SR, subtype="PCM_16")
(HERE / "audio/timing.json").write_text(json.dumps(timing, ensure_ascii=False, indent=1))
lufs = subprocess.run(["ffmpeg", "-nostats", "-i", str(HERE / "audio/vo.wav"), "-af", "ebur128", "-f", "null", "-"], capture_output=True, text=True).stderr
print(f"vo.wav {len(vo) / SR:.2f}s ·", [l.strip() for l in lufs.splitlines() if l.strip().startswith("I:")][-1])
for x in timing:
    print(f"{x['id']} {x['start']:6.2f}–{x['end']:6.2f}  {x['beat']:9s} {x['text'][:60]}")
