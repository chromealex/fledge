import random


def visible():
    t = "This is an example of text justification. It shows how the words are spread.\n\nA second   paragraph\nhere.\n"
    return [(t, ["16"]), ("   \n\n", ["10"])]


WORDS = ("the of and to in is was for on that with as by at from it his an be are this which or had not but "
         "justification paragraph extraordinarily a I x lorem ipsum dolor sit amet consectetur adipiscing elit "
         "sed do eiusmod tempor incididunt ut labore et dolore magna aliqua").split()


def text(r, paras, words):
    out = []
    for _ in range(paras):
        ws = [r.choice(WORDS) for _ in range(r.randint(1, words))]
        lines, cur = [], []
        for w in ws:
            cur.append(w)
            if r.random() < 0.1:
                lines.append(r.choice([" ", "\t", "  "]).join(cur))
                cur = []
        lines.append(" ".join(cur))
        out.append("\n".join(lines))
    return r.choice(["", "\n", "  \n"]) + "".join(p + r.choice(["\n\n", "\n \n", "\n\n\n", "\r\n\r\n"]) for p in out)


def hidden():
    r = random.Random(7)
    out = [("one\n", ["10"]), ("abcdefghijklmnop qrs\n", ["10"]), ("aaaa bbbb cccc\n", ["14"]), ("aaaa bbbb cccc\n", ["13"]),
           ("a b c d e f g h i j k l m n o p q r s t u v w x y z\n", ["10"]), ("", ["20"]),
           ("tab\tseparated\twords and a verylongwordthatdoesnotfit end\n\n\n\nlast", ["12"])]
    for w in (10, 17, 33, 80, 200):
        out.append((text(r, 6, 120), [str(w)]))
    out.append((text(r, 300, 200), ["60"]))
    return out
