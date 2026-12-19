// Recursive descent parser: statement text to syntax tree.
// After the first error the parser sees only the end token, so every loop stops quickly.
import java.util.ArrayList;
import java.util.List;

record Parsed(Stmt stmt, String err) {} // err is "" when the statement is valid

final class Parser {
    private final String src;
    private final List<Token> toks;
    private int pos;
    private String err = "";

    private Parser(String src) {
        this.src = src;
        this.toks = Lexer.tokenize(src);
    }

    private Token peek() {
        return err.isEmpty() ? toks.get(pos) : toks.get(toks.size() - 1);
    }

    // records "unexpected TOKEN at N" for the current token, unless there is an error already
    private void fail() {
        if (err.isEmpty()) {
            Token t = toks.get(pos);
            err = "unexpected " + t.text + " at " + t.pos;
        }
    }

    private void advance() {
        if (err.isEmpty() && peek().kind != Tok.END) {
            pos++;
        }
    }

    // end of the last token taken
    private int lastEnd() {
        return pos == 0 ? 0 : toks.get(pos - 1).end;
    }

    private boolean isKw(String w) {
        Token t = peek();
        return t.kind == Tok.KEYWORD && t.word.equals(w);
    }

    private boolean isSym(String s) {
        Token t = peek();
        return t.kind == Tok.SYM && t.text.equals(s);
    }

    private boolean acceptKw(String w) {
        if (isKw(w)) {
            advance();
            return true;
        }
        return false;
    }

    private boolean acceptSym(String s) {
        if (isSym(s)) {
            advance();
            return true;
        }
        return false;
    }

    private void expectKw(String w) {
        if (!acceptKw(w)) {
            fail();
        }
    }

    private void expectSym(String s) {
        if (!acceptSym(s)) {
            fail();
        }
    }

    private String expectIdent() {
        Token t = peek();
        if (t.kind == Tok.IDENT) {
            advance();
            return t.text;
        }
        fail();
        return "";
    }

    private long expectInt() {
        Token t = peek();
        if (t.kind == Tok.NUM) {
            advance();
            return t.num;
        }
        fail();
        return 0;
    }

    // ---- expressions ----

    // expr := and {OR and}
    private Node expr() {
        Node left = and();
        while (acceptKw("OR")) {
            Node right = and();
            left = new Node(new Expr.Binary(Ast.OP_OR, left, right), left.start(), right.end());
        }
        return left;
    }

    // and := not {AND not}
    private Node and() {
        Node left = not();
        while (acceptKw("AND")) {
            Node right = not();
            left = new Node(new Expr.Binary(Ast.OP_AND, left, right), left.start(), right.end());
        }
        return left;
    }

    // not := NOT not | cmp
    private Node not() {
        int start = peek().pos;
        if (acceptKw("NOT")) {
            Node inner = not();
            return new Node(new Expr.Unary(Ast.OP_NOT, inner), start, inner.end());
        }
        return cmp();
    }

    // the comparison operator at the current token, or 0
    private int cmpOp() {
        Token t = peek();
        if (t.kind == Tok.KEYWORD) {
            return switch (t.word) {
                case "CONTAINS" -> Ast.OP_CONTAINS;
                case "STARTS" -> Ast.OP_STARTS;
                default -> 0;
            };
        }
        if (t.kind != Tok.SYM) {
            return 0;
        }
        return switch (t.text) {
            case "=" -> Ast.OP_EQ;
            case "!=" -> Ast.OP_NE;
            case "<" -> Ast.OP_LT;
            case "<=" -> Ast.OP_LE;
            case ">" -> Ast.OP_GT;
            case ">=" -> Ast.OP_GE;
            default -> 0;
        };
    }

    // cmp := sum [op sum]
    private Node cmp() {
        Node left = sum();
        int op = cmpOp();
        if (op == 0) {
            return left;
        }
        advance();
        Node right = sum();
        return new Node(new Expr.Binary(op, left, right), left.start(), right.end());
    }

    // sum := prod {(+|-) prod}
    private Node sum() {
        Node left = prod();
        while (true) {
            int op;
            if (isSym("+")) {
                op = Ast.OP_ADD;
            } else if (isSym("-")) {
                op = Ast.OP_SUB;
            } else {
                break;
            }
            advance();
            Node right = prod();
            left = new Node(new Expr.Binary(op, left, right), left.start(), right.end());
        }
        return left;
    }

    // prod := unary {(*|/|%) unary}
    private Node prod() {
        Node left = unary();
        while (true) {
            int op;
            if (isSym("*")) {
                op = Ast.OP_MUL;
            } else if (isSym("/")) {
                op = Ast.OP_DIV;
            } else if (isSym("%")) {
                op = Ast.OP_MOD;
            } else {
                break;
            }
            advance();
            Node right = unary();
            left = new Node(new Expr.Binary(op, left, right), left.start(), right.end());
        }
        return left;
    }

    // unary := - unary | atom
    private Node unary() {
        int start = peek().pos;
        if (acceptSym("-")) {
            Node inner = unary();
            return new Node(new Expr.Unary(Ast.OP_NEG, inner), start, inner.end());
        }
        return atom();
    }

    // colref := ident [. ident]
    private Node colref() {
        int start = peek().pos;
        String first = expectIdent();
        if (acceptSym(".")) {
            String second = expectIdent();
            return new Node(new Expr.Col(first, second), start, lastEnd());
        }
        return new Node(new Expr.Col("", first), start, lastEnd());
    }

    // atom := int | 'text' | colref | agg ( expr ) | COUNT ( * ) | ( expr )
    private Node atom() {
        Token t = peek();
        if (t.kind == Tok.NUM) {
            advance();
            return new Node(new Expr.Num(t.num), t.pos, t.end);
        }
        if (t.kind == Tok.STR) {
            advance();
            return new Node(new Expr.Str(t.word), t.pos, t.end);
        }
        if (t.kind == Tok.IDENT) {
            return colref();
        }
        if (t.kind == Tok.KEYWORD && aggFunc(t.word) != 0) {
            int f = aggFunc(t.word);
            advance();
            expectSym("(");
            if (f == Ast.AGG_COUNT && acceptSym("*")) {
                expectSym(")");
                return new Node(new Expr.CountStar(), t.pos, lastEnd());
            }
            Node arg = expr();
            expectSym(")");
            return new Node(new Expr.Agg(f, arg), t.pos, lastEnd());
        }
        if (acceptSym("(")) {
            Node inner = expr();
            expectSym(")");
            return new Node(inner.e(), t.pos, lastEnd());
        }
        fail();
        return Node.empty();
    }

    // ---- statements ----

    private Item item() {
        int start = peek().pos;
        Node e = expr();
        String text = src.substring(start, Math.max(start, lastEnd()));
        String alias = "";
        if (acceptKw("AS")) {
            alias = expectIdent();
        }
        return new Item(e, alias, text);
    }

    // oitem := (ident | ident.ident | int) [ASC | DESC]
    private OrderItem orderItem() {
        OrderItem o = new OrderItem();
        if (peek().kind == Tok.NUM) {
            o.position = expectInt();
        } else {
            o.name = expectIdent();
            if (acceptSym(".")) {
                o.name = o.name + "." + expectIdent();
            }
        }
        if (acceptKw("DESC")) {
            o.desc = true;
        } else {
            acceptKw("ASC");
        }
        return o;
    }

    private Select select() {
        Select s = new Select();
        expectKw("SELECT");
        if (acceptSym("*")) {
            s.star = true;
        } else {
            s.items.add(item());
            while (acceptSym(",")) {
                s.items.add(item());
            }
        }
        expectKw("FROM");
        s.table = expectIdent();
        while (acceptKw("JOIN")) {
            String name = expectIdent();
            expectKw("ON");
            Node left = colref();
            expectSym("=");
            Node right = colref();
            Node cond = new Node(new Expr.Binary(Ast.OP_EQ, left, right), left.start(), right.end());
            s.joins.add(new Join(name, cond));
        }
        if (acceptKw("WHERE")) {
            s.hasWhere = true;
            s.cond = expr();
        }
        if (acceptKw("GROUP")) {
            expectKw("BY");
            s.group.add(colref());
            while (acceptSym(",")) {
                s.group.add(colref());
            }
        }
        if (acceptKw("ORDER")) {
            expectKw("BY");
            s.order.add(orderItem());
            while (acceptSym(",")) {
                s.order.add(orderItem());
            }
        }
        if (acceptKw("LIMIT")) {
            s.hasLimit = true;
            s.limit = expectInt();
        }
        return s;
    }

    // literal := int | -int | 'text'
    private Node literal() {
        Token t = peek();
        if (t.kind == Tok.STR) {
            advance();
            return new Node(new Expr.Str(t.word), t.pos, t.end);
        }
        boolean neg = acceptSym("-");
        long v = expectInt();
        return new Node(new Expr.Num(neg ? -v : v), t.pos, lastEnd());
    }

    private Insert insert() {
        expectKw("INSERT");
        expectKw("INTO");
        String name = expectIdent();
        expectKw("VALUES");
        expectSym("(");
        List<Node> values = new ArrayList<>();
        values.add(literal());
        while (acceptSym(",")) {
            values.add(literal());
        }
        expectSym(")");
        return new Insert(name, values);
    }

    private Assign assign() {
        String col = expectIdent();
        expectSym("=");
        return new Assign(col, expr());
    }

    private Update update() {
        expectKw("UPDATE");
        Update u = new Update();
        u.table = expectIdent();
        expectKw("SET");
        u.sets.add(assign());
        while (acceptSym(",")) {
            u.sets.add(assign());
        }
        if (acceptKw("WHERE")) {
            u.hasWhere = true;
            u.cond = expr();
        }
        return u;
    }

    private Delete delete() {
        expectKw("DELETE");
        expectKw("FROM");
        Delete d = new Delete();
        d.table = expectIdent();
        if (acceptKw("WHERE")) {
            d.hasWhere = true;
            d.cond = expr();
        }
        return d;
    }

    private CreateIndex createIndex() {
        expectKw("CREATE");
        expectKw("INDEX");
        expectKw("ON");
        String name = expectIdent();
        expectSym("(");
        String col = expectIdent();
        expectSym(")");
        return new CreateIndex(name, col);
    }

    private static int aggFunc(String w) {
        return switch (w) {
            case "COUNT" -> Ast.AGG_COUNT;
            case "SUM" -> Ast.AGG_SUM;
            case "MIN" -> Ast.AGG_MIN;
            case "MAX" -> Ast.AGG_MAX;
            case "AVG" -> Ast.AGG_AVG;
            default -> 0;
        };
    }

    // Parses one statement. An optional ";" may end it; nothing may follow.
    static Parsed parse(String src) {
        Parser p = new Parser(src);
        Stmt stmt = new Stmt.NoStmt();
        if (p.isKw("SELECT")) {
            stmt = new Stmt.SelectStmt(p.select());
        } else if (p.acceptKw("EXPLAIN")) {
            stmt = new Stmt.ExplainStmt(p.select());
        } else if (p.isKw("INSERT")) {
            stmt = new Stmt.InsertStmt(p.insert());
        } else if (p.isKw("UPDATE")) {
            stmt = new Stmt.UpdateStmt(p.update());
        } else if (p.isKw("DELETE")) {
            stmt = new Stmt.DeleteStmt(p.delete());
        } else if (p.isKw("CREATE")) {
            stmt = new Stmt.IndexStmt(p.createIndex());
        } else {
            p.fail();
        }
        p.acceptSym(";");
        if (p.peek().kind != Tok.END) {
            p.fail();
        }
        return new Parsed(stmt, p.err);
    }
}
