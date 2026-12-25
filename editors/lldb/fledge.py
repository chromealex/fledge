"""lldb formatters for programs built with `fledge build -g` (spec/debugging.md).

    (lldb) command script import editors/lldb/fledge.py

`fledge dap` loads this file by itself. It shows Fledge values as Fledge writes them: a str as its text, an
array as its items, a map as its entries, an enum or `T?` as its variant and values, a bool as true or false.

The C of a debug build names what is inside each array, map and enum in the name of its type (see `code` in
src/debuginfo.rs): `A_i` is an [int], `M_zi` a {str: int}, `En3` enum number 3 behind a pointer.
"""

import lldb

MAX_ITEMS = 1000
MAX_TEXT = 2000

BASIC = {
    "a": lldb.eBasicTypeSignedChar,
    "h": lldb.eBasicTypeUnsignedChar,
    "s": lldb.eBasicTypeShort,
    "t": lldb.eBasicTypeUnsignedShort,
    "i": lldb.eBasicTypeInt,
    "j": lldb.eBasicTypeUnsignedInt,
    "l": lldb.eBasicTypeLongLong,
    "m": lldb.eBasicTypeUnsignedLongLong,
    "n": lldb.eBasicTypeInt128,
    "o": lldb.eBasicTypeUnsignedInt128,
    "f": lldb.eBasicTypeFloat,
    "d": lldb.eBasicTypeDouble,
    "b": lldb.eBasicTypeBool,
    "F": lldb.eBasicTypeVoid,
    "p": lldb.eBasicTypeVoid,
}


def _find(target, name):
    t = target.FindFirstType(name)
    return t if t.IsValid() else None


def _parse(code, i):
    """One type code from position i: (code of that type, next position)."""
    c = code[i]
    if c in "AM":
        j = _parse(code, i + 1)[1]
        if c == "M":
            j = _parse(code, j)[1]
        return code[i:j], j
    if c in "SV":
        j = i + 1
        while code[j].isdigit():
            j += 1
        n = int(code[i + 1 : j])
        return code[i : j + n], j + n
    if c == "E":
        j = i + 1
        while code[j].isdigit():
            j += 1
        return code[i : j + 1], j + 1
    return c, i + 1


def _basic(target, c):
    """The SBType of a number, bool or pointer. In lldb of Xcode 27.3 the types of the target are sometimes 0 bytes long
    for the whole session; those of a module are right."""
    for home in [target, *target.module_iter()]:
        t = home.GetBasicType(BASIC[c])
        if c in "Fp":
            t = t.GetPointerType()
        if t.GetByteSize():
            return t
    return None


def _type(target, code):
    """The SBType of an item, key or value with this code, and whether a map keeps it behind a pointer."""
    c = code[0]
    if c in BASIC:
        return _basic(target, c), c in "no"
    if c == "z":
        return _find(target, "tn_str").GetPointerType(), False
    if c in "AM":
        t = _find(target, c + "_" + code[1:])
        return (t.GetPointerType() if t else None), False
    if c in "SV":
        j = 1
        while code[j].isdigit():
            j += 1
        t = _find(target, code[j:])
        if t is None:
            return None, False
        return (t.GetPointerType(), False) if c == "S" else (t, True)
    if c == "E":
        num, how = code[1:-1], code[-1]
        if how == "p":
            t = _find(target, "En" + num)
            return (t.GetPointerType() if t else None), False
        if how == "v":
            return _find(target, "E" + num), True
        return _find(target, "En%s_%s" % (num, how)), False
    return None, False


def _plain(v):
    """The type without typedefs and pointers, as a name."""
    t = v.GetType()
    while t.IsPointerType() or t.IsTypedefType():
        if t.IsPointerType():
            t = t.GetPointeeType()
        else:
            name = t.GetName()
            if name.startswith(("A_", "M_", "En", "tn_")):
                return name
            t = t.GetTypedefedType()
    return t.GetName()


def _typedef(v):
    """The name of the first typedef of the type of v (through one pointer)."""
    t = v.GetType()
    if t.IsPointerType():
        t = t.GetPointeeType()
    return t.GetName()


def _addr(v):
    """The address that a value of pointer type holds, or the address of a struct value."""
    if v.GetType().IsPointerType():
        return v.GetValueAsUnsigned(0)
    return v.GetLoadAddress()


def _read(process, addr, n):
    if n <= 0:
        return b""
    err = lldb.SBError()
    b = process.ReadMemory(addr, n, err)
    return b if err.Success() else None


def _int(process, addr, size, signed=True):
    b = _read(process, addr, size)
    return None if b is None else int.from_bytes(b, "little", signed=signed)


def _text(process, p):
    """The text of a tn_str at address p, as Fledge writes it."""
    if p == 0:
        return "null"
    n = _int(process, p, 4)
    if n is None or n < 0:
        return "<bad str>"
    b = _read(process, p + 4, min(n, MAX_TEXT))
    if b is None:
        return "<bad str>"
    s = b.decode("utf-8", "replace").replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t")
    return '"%s%s"' % (s, "..." if n > MAX_TEXT else "")


def str_summary(v, _dict):
    return _text(v.GetProcess(), _addr(v))


def short(v):
    """A one-line text of a value: its summary, else its value."""
    if not v.IsValid():
        return "?"
    s = v.GetSummary()
    if s:
        return s
    val = v.GetValue()
    if v.GetType().IsPointerType() and v.GetNumChildren() > 0 and v.GetValueAsUnsigned(0) != 0:
        pointee = v.Dereference()
        names = [pointee.GetChildAtIndex(i) for i in range(min(pointee.GetNumChildren(), 6))]
        return "{ %s }" % ", ".join("%s: %s" % (c.GetName(), short(c)) for c in names)
    if val is None and v.GetNumChildren() > 0:
        names = [v.GetChildAtIndex(i) for i in range(min(v.GetNumChildren(), 6))]
        return "{ %s }" % ", ".join("%s: %s" % (c.GetName(), short(c)) for c in names)
    return val if val is not None else "?"


class TextProvider:
    """str: no children; its summary is the text."""

    def __init__(self, v, _dict):
        pass

    def update(self):
        return False

    def num_children(self):
        return 0

    def get_child_index(self, name):
        return -1

    def get_child_at_index(self, i):
        return None

    def has_children(self):
        return False


class ArrayProvider:
    """[T]: its items as children [0], [1], ..."""

    def __init__(self, v, _dict):
        self.v = v
        self.update()

    def update(self):
        v, target = self.v, self.v.GetTarget()
        self.code = _typedef(v)[2:]
        self.item, _ = _type(target, self.code)
        p = _addr(v)
        self.n = 0
        self.data = 0
        if p and self.item is not None:
            n = _int(v.GetProcess(), p, 4)
            self.n = 0 if n is None or n < 0 else min(n, MAX_ITEMS)
            self.len = n or 0
            self.data = _int(v.GetProcess(), p + 8, 8, False) or 0
        return False

    def num_children(self):
        return self.n

    def get_child_index(self, name):
        try:
            return int(name.strip("[]"))
        except ValueError:
            return -1

    def get_child_at_index(self, i):
        if i < 0 or i >= self.n:
            return None
        size = self.item.GetByteSize()
        c = self.v.CreateValueFromAddress("[%d]" % i, self.data + i * size, self.item)
        if self.code[0] in "ah":
            c.SetFormat(lldb.eFormatDecimal)
        return c

    def has_children(self):
        return True


def array_summary(v, _dict):
    if _addr(v) == 0:
        return "null"
    n = _int(v.GetProcess(), _addr(v), 4)
    return "len=%s" % n


class MapProvider:
    """{K: V}: its entries in insertion order, each named by its key."""

    def __init__(self, v, _dict):
        self.v = v
        self.update()

    def update(self):
        v, target, process = self.v, self.v.GetTarget(), self.v.GetProcess()
        code = _typedef(v)[2:]
        kc, j = _parse(code, 0)
        vc, _ = _parse(code, j)
        self.kc = kc
        self.key, _ = _type(target, kc)
        self.val, self.boxed = _type(target, vc)
        self.entries = []
        p = _addr(v)
        if not p or self.key is None or self.val is None:
            return False
        # tn_map in src/runtime.c: n at 8, the slots at 24, their order (u32 slot numbers, ~0 once removed) at 32
        used = _int(process, p + 8, 8) or 0
        e = _int(process, p + 24, 8, False) or 0
        order = _int(process, p + 32, 8, False) or 0
        for i in range(min(used, MAX_ITEMS)):
            j = _int(process, order + 4 * i, 4, False)
            if j is None or j == 0xFFFFFFFF:
                continue
            self.entries.append(e + 16 * j)
        return False

    def num_children(self):
        return len(self.entries)

    def get_child_index(self, name):
        for i in range(len(self.entries)):
            if self.get_child_at_index(i).GetName() == name:
                return i
        return -1

    def get_child_at_index(self, i):
        if i < 0 or i >= len(self.entries):
            return None
        at = self.entries[i]
        k = self.v.CreateValueFromAddress("key", at, self.key)
        name = "[%s]" % short(k)
        if self.boxed:
            box = self.v.CreateValueFromAddress(name, at + 8, self.val.GetPointerType())
            return box.Dereference().Clone(name) if box.GetValueAsUnsigned(0) else box
        return self.v.CreateValueFromAddress(name, at + 8, self.val)

    def has_children(self):
        return True


def map_summary(v, _dict):
    if _addr(v) == 0:
        return "null"
    return "len=%s" % _int(v.GetProcess(), _addr(v), 4)


def _variants(target, num):
    """Names of the variants of enum `num`, by tag."""
    t = _find(target, "En%s_names" % num) or _find(target, "enum En%s_names" % num)
    if t is None:
        return {}
    out = {}
    members = t.GetEnumMembers()
    for i in range(members.GetSize()):
        m = members.GetTypeEnumMemberAtIndex(i)
        name = m.GetName()
        out[m.GetValueAsUnsigned()] = name.split("__", 1)[1] if name.startswith("En%s__" % num) else name
    return out


class EnumProvider:
    """An enum or T? behind a pointer (`En<n> *`), a value enum (`E<n>`) or one kept as an integer: the
    variant's name, and its values as children."""

    def __init__(self, v, _dict):
        self.v = v
        self.update()

    def update(self):
        v, target, process = self.v, self.v.GetTarget(), self.v.GetProcess()
        name = _typedef(v)
        self.kids = []
        self.tag = None
        if name.startswith("En"):
            rest = name[2:]
            num, _, size = rest.partition("_")
            self.num = num
            if size:
                self.tag = v.GetValueAsUnsigned(0)
                return False
            p = _addr(v)
            if p == 0:
                return False
            self.tag = _int(process, p, 4)
            pay = _find(target, "V%s_%s" % (num, self.tag))
            if pay is not None:
                s = v.CreateValueFromAddress("payload", p, pay)
                for i in range(s.GetNumChildren()):
                    c = s.GetChildAtIndex(i)
                    if c.GetName() != "tag":
                        self.kids.append(c)
        else:
            # E<n>: a value enum, a struct of the tag and the values of all variants
            self.num = name[1:]
            self.tag = v.GetChildMemberWithName("tag").GetValueAsUnsigned(0)
            prefix = "v%s_" % self.tag
            for i in range(v.GetNumChildren()):
                c = v.GetChildAtIndex(i)
                if c.GetName().startswith(prefix):
                    self.kids.append(c)
        return False

    def num_children(self):
        return len(self.kids)

    def get_child_index(self, name):
        for i, c in enumerate(self.kids):
            if c.GetName() == name:
                return i
        return -1

    def get_child_at_index(self, i):
        if 0 <= i < len(self.kids):
            return self.kids[i].Clone("[%d]" % i)
        return None

    def has_children(self):
        return bool(self.kids)


def enum_summary(v, _dict):
    p = EnumProvider(v.GetNonSyntheticValue(), _dict)
    if p.tag is None:
        return "null"
    name = _variants(v.GetTarget(), p.num).get(p.tag, "tag %s" % p.tag)
    if not p.kids:
        return name
    return "%s(%s)" % (name, ", ".join(short(c) for c in p.kids))


def __lldb_init_module(debugger, _dict):
    run = debugger.HandleCommand
    # -v: the summary without the value (no pointer addresses, no '\x01' for a bool)
    run("type category define fledge")
    run("type summary add -w fledge -v -F fledge.str_summary tn_str")
    run("type synthetic add -w fledge -l fledge.TextProvider tn_str")
    run("type format add -w fledge -f boolean tn_bool")
    run('type synthetic add -w fledge -x "^A_" -l fledge.ArrayProvider')
    run('type summary add -w fledge -v -x "^A_" -F fledge.array_summary')
    run('type synthetic add -w fledge -x "^M_" -l fledge.MapProvider')
    run('type summary add -w fledge -v -x "^M_" -F fledge.map_summary')
    run('type synthetic add -w fledge -x "^(En[0-9]+|E[0-9]+)$" -l fledge.EnumProvider')
    run('type summary add -w fledge -v -x "^(En[0-9]+|E[0-9]+)$" -F fledge.enum_summary')
    run("type category enable fledge")
