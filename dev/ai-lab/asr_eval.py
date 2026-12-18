# Chấm nhận giọng nói tiếng Việt: WER so với lời gốc, thời gian chạy. Dùng: asr_eval.py <model.bin> [luồng]
import re, subprocess, sys, time, unicodedata
from pathlib import Path
LAB = Path.home() / "ai-lab"
def words(s): return re.sub(r"[^\w\s]", " ", unicodedata.normalize("NFC", s.lower())).split()
def wer(r, h):
    prev = list(range(len(h) + 1))
    for i, a in enumerate(r, 1):
        cur = [i]
        for j, b in enumerate(h, 1): cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (a != b)))
        prev = cur
    return prev[-1] / max(1, len(r))
model, threads = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "8"
t = time.time()
out = subprocess.run([str(LAB / "whisper/whisper-cli"), "-m", str(LAB / "models" / model), "-l", "vi", "-t", threads, "-nt", "-np",
                      "-f", str(LAB / "samples/audio/narration.wav")], capture_output=True, text=True,
                     env={"LD_LIBRARY_PATH": str(LAB / "whisper")}).stdout
dt = time.time() - t
truth = (LAB / "samples/audio/truth.txt").read_text()
print(f"{model}: WER {wer(words(truth), words(out)):.3f}  thời gian {dt:.0f}s cho 243s âm thanh (luồng={threads})")
print(out[:400].strip())
