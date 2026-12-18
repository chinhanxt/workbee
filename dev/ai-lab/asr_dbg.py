import csv, random, re, unicodedata
from pathlib import Path

LAB = Path.home() / "ai-lab"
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


rows = list(csv.reader(open(LAB / "asr-data/fleurs/dev.tsv", encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE))
seen, items = set(), []
rng.shuffle(rows)
for r in rows:
    if r[0] in seen:
        continue
    seen.add(r[0])
    items.append((r[1], r[2]))
    if len(items) == 40:
        break
for i, (name, ref) in enumerate(items[:5]):
    hyp = (LAB / f"asr-data/run-fleurs-0/{i:03d}-chep-loi.txt").read_text()
    print(i, name, edits(words(ref), words(hyp)), len(words(ref)))
    print("  REF", ref)
    print("  HYP", hyp.strip()[:220])
