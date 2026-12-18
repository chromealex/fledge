"""The 20 agent tasks on minidb (experiments/indent/corpus).

Each task: id, kind, text (what the agent reads), hidden (a Fledge test in braces form, appended to
main.fdg by the checker; the agent never sees it), golden (the output of `fledge run main.fdg` must not
change), plant (edits to the starting code: planted bugs), diff (edits that the task gives as a diff),
grep (file, regex, must match) checked on the braces form of the answer, newtest (name, file).
"""

LOAD = "    let db = load_db()\n"

TASKS = [
    dict(id="t01-offset", kind="feature", golden=True, text="""\
Add OFFSET to SELECT: `... LIMIT n OFFSET m` skips the first m rows of the ordered result, then LIMIT
takes at most n of the rest. OFFSET may only follow a LIMIT (`LIMIT n` alone keeps working). OFFSET is a
keyword in any case, like LIMIT. Add a test for it next to the other parser tests.""",
         hidden=LOAD + """\
    let r = exec.execute(db, "SELECT id FROM cities ORDER BY id LIMIT 3 OFFSET 2")
    assert r.err == ""
    assert len(r.order) == 3
    assert r.ints[0][r.order[0]] == 3 && r.ints[0][r.order[2]] == 5
    let e = exec.execute(db, "select id from cities order by id desc limit 3 offset 38")
    assert len(e.order) == 2 && e.ints[0][e.order[1]] == 1
"""),
    dict(id="t02-between", kind="feature", golden=True, text="""\
Add the condition `a BETWEEN b AND c` (true when b <= a <= c; all three ints, or all three texts,
else "type mismatch in E" for the whole BETWEEN expression, as for other comparisons). It sits at the
level of the comparisons: its three operands are sums (`+ -` level), and it binds tighter than NOT,
AND and OR, so `x BETWEEN 1 AND 3 AND y = 2` is `(x BETWEEN 1 AND 3) AND (y = 2)`. BETWEEN is a keyword.""",
         hidden=LOAD + """\
    let r = exec.execute(db, "SELECT COUNT(*) FROM cities WHERE id BETWEEN 3 AND 7")
    assert r.err == "" && r.ints[0][r.order[0]] == 5
    let s = exec.execute(db, "SELECT COUNT(*) FROM cities WHERE id BETWEEN 3 AND 7 AND id != 5 OR id = 40")
    assert s.err == "" && s.ints[0][s.order[0]] == 5
    let t = exec.execute(db, "SELECT COUNT(*) FROM cities WHERE NOT id BETWEEN 2 AND 39")
    assert t.err == "" && t.ints[0][t.order[0]] == 2
    let u = exec.execute(db, "SELECT COUNT(*) FROM cities WHERE id BETWEEN 1 + 1 AND 2 * 2")
    assert u.ints[0][u.order[0]] == 3
"""),
    dict(id="t03-ends", kind="feature", golden=True, text="""\
Add the text operator ENDS, the counterpart of STARTS: `name ENDS 'ra'` is 1 when name ends with 'ra'.
Same precedence and type rules as STARTS (both sides texts, else "type mismatch in E"). ast.op_name
and ast.show must know it too.""",
         hidden=LOAD + """\
    let r = exec.execute(db, "SELECT COUNT(*) FROM cities WHERE name ENDS 'a'")
    let c = db.tables[table.find_table(db, "cities")]
    var want: long = 0
    for row in table.live_rows(c) {
        if ends_with(table.get_text(c, row, 1), "a") {
            want += 1
        }
    }
    assert r.err == "" && r.ints[0][r.order[0]] == want
    assert exec.execute(db, "SELECT id FROM cities WHERE id ENDS 'a'").err == "type mismatch in id ENDS 'a'"
    let s = exec.execute(db, "SELECT COUNT(*) FROM cities WHERE name ENDS 'a' OR name STARTS 'U'")
    assert s.err == "" && s.ints[0][s.order[0]] > want
"""),
    dict(id="t04-singular", kind="feature", golden=False, text="""\
Say "row" for exactly one row: format_result ends with "(1 row)" instead of "(1 rows)", and the messages
of INSERT, UPDATE and DELETE read "(1 row inserted)", "(1 row updated)", "(1 row deleted)". Every other
count, also 0, keeps "rows".""",
         hidden=LOAD + """\
    let r = report.format_result(exec.execute(db, "SELECT id FROM cities LIMIT 1"))
    assert r[len(r) - 1] == "(1 row)"
    let r2 = report.format_result(exec.execute(db, "SELECT id FROM cities LIMIT 2"))
    assert r2[len(r2) - 1] == "(2 rows)"
    assert exec.execute(db, "UPDATE cities SET pop = 1 WHERE id = 3").lines[0] == "(1 row updated)"
    assert exec.execute(db, "UPDATE cities SET pop = 1 WHERE id = 300").lines[0] == "(0 rows updated)"
    assert exec.execute(db, "DELETE FROM cities WHERE id < 3").lines[0] == "(2 rows deleted)"
    assert exec.execute(db, "INSERT INTO cities VALUES (41, 'Nowhere', 'north', 5)").lines[0] == "(1 row inserted)"
"""),
    dict(id="t05-limit-bug", kind="bug", golden=True, text="""\
Bug report: `SELECT id FROM cities ORDER BY id LIMIT 5` returns only 4 rows, and the row with id 1 is
missing. Find and fix the bug.""",
         plant=[("exec.fdg", "for i in 0..int(q.limit) {", "for i in 1..int(q.limit) {")],
         hidden=LOAD + """\
    let r = exec.execute(db, "SELECT id FROM cities ORDER BY id LIMIT 5")
    assert len(r.order) == 5 && r.ints[0][r.order[0]] == 1 && r.ints[0][r.order[4]] == 5
"""),
    dict(id="t06-max-bug", kind="bug", golden=True, text="""\
Bug report: MAX(...) gives wrong results, often smaller than the real maximum, for example in
`SELECT status, MAX(qty) FROM orders GROUP BY status`. MIN, SUM, COUNT and AVG are right. Find and fix the bug.""",
         plant=[("exec.fdg", "if cnt[at] == 1 || v > high[at] {", "if cnt[at] == 1 || v > low[at] {")],
         hidden=LOAD + """\
    let o = db.tables[table.find_table(db, "orders")]
    let qc = table.col_index(o, "qty")
    var want: long = 0
    for row in table.live_rows(o) {
        want = max(want, table.get_int(o, row, qc))
    }
    let r = exec.execute(db, "SELECT MAX(qty), MIN(qty) FROM orders")
    assert r.ints[0][r.order[0]] == want
    let sc = table.col_index(o, "status")
    let g = exec.execute(db, "SELECT status, MAX(qty), MAX(day) FROM orders GROUP BY status")
    let dc = table.col_index(o, "day")
    for i in g.order {
        var m: long = 0
        var md: long = 0
        for row in table.live_rows(o) {
            if table.get_text(o, row, sc) == g.texts[0][i] {
                m = max(m, table.get_int(o, row, qc))
                md = max(md, table.get_int(o, row, dc))
            }
        }
        assert g.ints[1][i] == m && g.ints[2][i] == md
    }
"""),
    dict(id="t07-lexer-bug", kind="bug", golden=False, text="""\
Bug report: `SELECT id FROM customers WHERE age >= 70` fails with "unexpected = at 37", and so does
every query with `>=`. Find and fix the bug.""",
         plant=[("lexer.fdg", "if (c == '!' || c == '<' || c == '>') && next == '=' {",
                 "if (c == '!' || c == '<') && next == '=' {")],
         hidden=LOAD + """\
    let r = exec.execute(db, "SELECT COUNT(*) FROM customers WHERE age >= 70 AND age <= 70")
    let s = exec.execute(db, "SELECT COUNT(*) FROM customers WHERE age = 70")
    assert r.err == "" && r.ints[0][r.order[0]] == s.ints[0][s.order[0]]
"""),
    dict(id="t08-dollars-bug", kind="bug", golden=True, text="""\
The test "dollars" in report.fdg fails. Fix the bug in the program (the test is right).""",
         plant=[("report.fdg", "    if frac < 10 {", "    if frac < 1 {")],
         hidden="""\
    assert report.dollars(5) == "0.05"
    assert report.dollars(-105) == "-1.05"
    assert report.dollars(123456) == "1234.56"
    assert report.dollars(-99) == "-0.99"
"""),
    dict(id="t09-join-bug", kind="bug", golden=True, text="""\
Bug report: queries that join three or more tables (two JOINs or more) return wrong rows, for example
`SELECT cities.region, COUNT(*) FROM orders JOIN customers ON orders.cust = customers.id JOIN cities ON
customers.city = cities.id GROUP BY cities.region` counts far too many rows. Queries with one JOIN are
fine. Find and fix the bug.""",
         plant=[("exec.fdg", """            for i in 0..w {
                push(out, rows[base + i])
            }
            push(out, m)""", """            for i in 0..w {
                push(out, rows[base + i])
                push(out, m)
            }""")],
         hidden=LOAD + """\
    let r = exec.execute(db, "SELECT orders.id, customers.id, cities.id, customers.city FROM orders JOIN customers ON orders.cust = customers.id JOIN cities ON customers.city = cities.id WHERE orders.cust = 4242")
    let s = exec.execute(db, "SELECT COUNT(*) FROM orders WHERE cust = 4242")
    assert r.err == "" && long(len(r.order)) == s.ints[0][s.order[0]]
    for i in r.order {
        assert r.ints[1][i] == 4242 && r.ints[2][i] == r.ints[3][i]
    }
"""),
    dict(id="t10-repeat", kind="refactor", golden=True, text="""\
Refactor report.fdg: replace _spaces and _dashes by one function `_repeat(s: str, n: int) -> str` that
returns s repeated n times (n <= 0 gives ""), use it everywhere, and remove _spaces and _dashes.
The output must not change.""",
         grep=[("report.fdg", r"fn _repeat\(s: str, n: int\) -> str", True),
               ("report.fdg", r"_spaces|_dashes", False)],
         hidden="""\
    assert report.pad_left("7", 3) == "  7"
    assert report.pad_right("ab", 4) == "ab  "
    assert report.pad_right("abc", 2) == "abc"
"""),
    dict(id="t11-extract", kind="refactor", golden=True, text="""\
Refactor exec.fdg: move the loop at the end of _grouped that turns cnt, total, low and high into the
aggregate values (the code that fills `values`) into a new function
`_finish_aggs(q: plan.Query, cnt: [long], total: [long], low: [long], high: [long]) -> [long]`
and call it from _grouped. The output must not change.""",
         grep=[("exec.fdg", r"fn _finish_aggs\(q: plan\.Query, cnt: \[long\], total: \[long\], low: \[long\], high: \[long\]\) -> \[long\]", True),
               ("exec.fdg", r"= _finish_aggs\(q, cnt, total, low, high\)", True)],
         hidden=""),
    dict(id="t12-rename", kind="refactor", golden=True, text="""\
Refactor parser.fdg: rename the field `pos` of struct Parser to `at` (the index of the current token)
everywhere. Token positions (`Token.pos`) keep their name. The output must not change.""",
         grep=[("parser.fdg", r"struct Parser \{[^}]*\bat: int", True),
               ("parser.fdg", r"\bp\.pos\b", False),
               ("parser.fdg", r"_peek\(p\)\.pos", True)],
         hidden=""),
    dict(id="t13-avg-round", kind="deep-edit", golden=False, text="""\
AVG(x) now truncates towards zero. Make it round to the nearest integer, halves away from zero:
the average of 1 and 2 is 2, of -1 and -2 is -2, of 1, 1 and 2 is 1. Change only how AVG is computed.""",
         hidden=LOAD + """\
    exec.execute(db, "INSERT INTO cities VALUES (41, 'A', 'zz', 1)")
    exec.execute(db, "INSERT INTO cities VALUES (42, 'B', 'zz', 2)")
    exec.execute(db, "INSERT INTO cities VALUES (43, 'C', 'yy', -1)")
    exec.execute(db, "INSERT INTO cities VALUES (44, 'D', 'yy', -2)")
    exec.execute(db, "INSERT INTO cities VALUES (45, 'E', 'xx', 1)")
    exec.execute(db, "INSERT INTO cities VALUES (46, 'F', 'xx', 1)")
    exec.execute(db, "INSERT INTO cities VALUES (47, 'G', 'xx', 2)")
    let r = exec.execute(db, "SELECT region, AVG(pop) FROM cities WHERE id > 40 GROUP BY region ORDER BY 1")
    assert r.err == "" && len(r.order) == 3
    assert r.ints[1][r.order[0]] == 1 && r.ints[1][r.order[1]] == -2 && r.ints[1][r.order[2]] == 2
"""),
    dict(id="t14-quote", kind="deep-edit", golden=True, text="""\
In string literals of statements, two single quotes stand for one quote: `'O''Brien'` is the text
O'Brien (Token.word holds the text with one quote; Token.text stays as written). A string without its
closing quote is still a bad token.""",
         hidden=LOAD + """\
    let i = exec.execute(db, "INSERT INTO cities VALUES (41, 'O''Brien', 'north', 5)")
    assert i.err == ""
    let r = exec.execute(db, "SELECT COUNT(*) FROM cities WHERE name = 'O''Brien'")
    assert r.err == "" && r.ints[0][r.order[0]] == 1
    let s = exec.execute(db, "SELECT name FROM cities WHERE id = 41")
    assert s.texts[0][s.order[0]] == "O'Brien"
    assert starts_with(exec.execute(db, "SELECT id FROM cities WHERE name = 'it''s").err, "unexpected 'it''s")
    assert exec.execute(db, "SELECT COUNT(*) FROM cities WHERE name = ''''").err == ""
"""),
    dict(id="t15-diff-explain", kind="diff", golden=False, text="""\
Apply this diff to plan.fdg (it is in the same syntax as the code you were given):""",
         diff=[("plan.fdg", 'push(lines, "scan " + t.name)', 'push(lines, "full scan " + t.name)'),
               ("plan.fdg", """        if j.index >= 0 {
            how = "index"
        }""", """        if j.index >= 0 {
            how = "index"
        } else if j.is_text {
            how = "text hash"
        }"""),
               ("plan.fdg", 'push(lines, "limit " + str(q.limit))', 'push(lines, "limit " + str(q.limit) + " rows")')],
         hidden=LOAD + """\
    let a = exec.execute(db, "EXPLAIN SELECT id FROM customers WHERE age > 30 LIMIT 3")
    assert a.lines[0] == "full scan customers" && a.lines[len(a.lines) - 1] == "limit 3 rows"
    let b = exec.execute(db, "EXPLAIN SELECT cities.id FROM cities JOIN customers ON customers.name = cities.name")
    assert b.lines[1] == "join customers by text hash customers.name"
    let c = exec.execute(db, "EXPLAIN SELECT orders.id FROM orders JOIN products ON products.stock = orders.qty")
    assert c.lines[1] == "join products by hash products.stock"
"""),
    dict(id="t16-diff-report", kind="diff", golden=False, text="""\
Apply this diff to report.fdg (it is in the same syntax as the code you were given):""",
         diff=[("report.fdg", """    for c in 0..nc {
        var w = len(res.names[c])
        for i in 0..shown {
            w = max(w, len(_cell(res, c, res.order[i])))
        }
        push(widths, w)
    }""", """    for c in 0..nc {
        var w = max(len(res.names[c]), 1)
        for i in 0..shown {
            let cell = _cell(res, c, res.order[i])
            if len(cell) > w {
                w = len(cell)
            }
        }
        push(widths, w)
    }"""),
               ("report.fdg", """    if n > MAX_SHOWN {
        push(lines, "...")
    }""", """    if n > MAX_SHOWN {
        push(lines, "... (" + str(n - MAX_SHOWN) + " more)")
    }""")],
         hidden=LOAD + """\
    let r = report.format_result(exec.execute(db, "SELECT id FROM cities LIMIT 25"))
    assert r[len(r) - 2] == "... (5 more)"
    assert r[2] == " 1"
"""),
    dict(id="t17-move", kind="move", golden=True, text="""\
In exec._join, table.build_index runs for every join, even when the joined table already has an index
on the column (j.index >= 0) and the built one is thrown away. Restructure the code so build_index is
only called when j.index < 0. The output must not change.""",
         grep=[("exec.fdg", r"(?m)^    var ix = table\.build_index", False),
               ("exec.fdg", r"j\.index\s*(<|>=)\s*0[^\n]*\{\n(?:[^\n]*\n){0,6}[^\n]*table\.build_index\(", True)],
         hidden=""),
    dict(id="t18-test-plan", kind="test", golden=True, text="""\
Add a test named "explain of a join" to plan.fdg. In the test, build a small database with the table
functions (two tables, an index on the join column of one of them), plan a SELECT with a JOIN and a
WHERE (you may add `use parser` to plan.fdg to parse the statement), and check every line of
explain() for it.""",
         newtest=("explain of a join", "plan.fdg"), hidden=""),
    dict(id="t19-test-exec", kind="test", golden=True, text="""\
Add a test named "changes" to exec.fdg. In the test, build a small database with one table made with
the table functions, run INSERT, UPDATE and DELETE statements through execute, check their messages,
and check the rows that are left with a SELECT.""",
         newtest=("changes", "exec.fdg"), hidden=""),
    dict(id="t20-table-hint", kind="feature", golden=False, text="""\
When a statement names an unknown table, the error should list the tables of the database in their
order: "unknown table users (tables: cities, customers, products, orders)". This holds for SELECT and
JOIN, INSERT, UPDATE, DELETE and CREATE INDEX.""",
         hidden=LOAD + """\
    let tail = " (tables: cities, customers, products, orders)"
    assert exec.execute(db, "SELECT * FROM users").err == "unknown table users" + tail
    assert exec.execute(db, "SELECT cities.id FROM cities JOIN x ON x.a = cities.id").err == "unknown table x" + tail
    assert exec.execute(db, "INSERT INTO x VALUES (1)").err == "unknown table x" + tail
    assert exec.execute(db, "UPDATE x SET a = 1").err == "unknown table x" + tail
    assert exec.execute(db, "DELETE FROM x").err == "unknown table x" + tail
    assert exec.execute(db, "CREATE INDEX ON x (a)").err == "unknown table x" + tail
"""),
]
