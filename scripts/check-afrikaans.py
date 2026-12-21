"""Transcribe public Afrikaans clips (FLEURS, CC BY 4.0) and fail when too many words are wrong.

Usage: check-afrikaans.py <whisper-cli> <model> <fleurs folder with test.tsv and test/> <clips> <limit in %>
"""
import re
import subprocess
import sys
import unicodedata

cli, model, folder, count, limit = sys.argv[1:6]


def words(text):
    return re.sub(r"[^\w\s]", " ", unicodedata.normalize("NFC", text).lower()).split()


def distance(a, b):
    row = list(range(len(b) + 1))
    for i, left in enumerate(a, 1):
        previous, row[0] = row[0], i
        for j, right in enumerate(b, 1):
            previous, row[j] = row[j], min(row[j] + 1, row[j - 1] + 1, previous + (left != right))
    return row[-1]


# Several people read each sentence. Use the first recording of each.
clips = {}
with open(f"{folder}/test.tsv", encoding="utf-8") as file:
    for line in file:
        columns = line.rstrip("\n").split("\t")
        clips.setdefault(columns[2], columns[1])
wrong = total = 0
for expected, name in list(clips.items())[: int(count)]:
    output = subprocess.run(
        [cli, "-m", model, "-f", f"{folder}/test/{name}", "-l", "af", "--beam-size", "1", "--best-of", "1",
         "--no-timestamps", "--no-prints"],
        check=True, capture_output=True,
    ).stdout.decode("utf-8")
    print(f"REF {expected}\nHYP {' '.join(output.split())}", flush=True)
    wrong += distance(words(expected), words(output))
    total += len(words(expected))
rate = 100 * wrong / total
print(f"Wrong words: {rate:.1f}% of {total}")
sys.exit(rate > float(limit))
