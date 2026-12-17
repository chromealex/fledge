"""Writes text.txt, 16 MB of words in nine scripts on one line, and nfd.txt, the same in NFD."""
import os, random, sys, unicodedata

WORDS = ("the quick brown fox jumps over lazy dog Straße größe über Fußgänger Äpfel élève café naïve où garçon "
         "οδός καλημέρα ΣΟΦΙΑ λόγος ΟΔΟΣ привет мир Москва ёжик ЖУРНАЛ 日本語 中文 漢字 東京 한국어 서울 😀 🎉").split()
random.seed(1)
words, size = [], 0
while size < 16 << 20:
    w = random.choice(WORDS)
    words.append(w)
    size += len(w.encode()) + 1
text = " ".join(words)
open(os.path.join(sys.argv[1], "text.txt"), "w", encoding="utf-8").write(text)
open(os.path.join(sys.argv[1], "nfd.txt"), "w", encoding="utf-8").write(unicodedata.normalize("NFD", text))
