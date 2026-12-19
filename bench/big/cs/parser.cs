// Recursive descent parser: statement text to syntax tree.
// After the first error the parser sees only the end token, so every loop stops quickly.
namespace Minidb;

public sealed record Parsed(Stmt Stmt, string Err); // Err is "" when the statement is valid

public sealed class Parser
{
    readonly string src;
    readonly List<Token> toks;
    int pos;
    string err = "";

    Parser(string src)
    {
        this.src = src;
        toks = Lexer.Tokenize(src);
    }

    Token Peek() => err.Length > 0 ? toks[^1] : toks[pos];

    // records "unexpected TOKEN at N" for the current token, unless there is an error already
    void Fail()
    {
        if (err.Length == 0)
        {
            var t = toks[pos];
            err = $"unexpected {t.Text} at {t.Pos}";
        }
    }

    void Advance()
    {
        if (err.Length == 0 && Peek().Kind != Tok.End)
        {
            pos++;
        }
    }

    // end of the last token taken
    int LastEnd() => pos == 0 ? 0 : toks[pos - 1].End;

    bool IsKw(string w)
    {
        var t = Peek();
        return t.Kind == Tok.Keyword && t.Word == w;
    }

    bool IsSym(string s)
    {
        var t = Peek();
        return t.Kind == Tok.Sym && t.Text == s;
    }

    bool AcceptKw(string w)
    {
        if (IsKw(w))
        {
            Advance();
            return true;
        }
        return false;
    }

    bool AcceptSym(string s)
    {
        if (IsSym(s))
        {
            Advance();
            return true;
        }
        return false;
    }

    void ExpectKw(string w)
    {
        if (!AcceptKw(w))
        {
            Fail();
        }
    }

    void ExpectSym(string s)
    {
        if (!AcceptSym(s))
        {
            Fail();
        }
    }

    string ExpectIdent()
    {
        var t = Peek();
        if (t.Kind == Tok.Ident)
        {
            Advance();
            return t.Text;
        }
        Fail();
        return "";
    }

    long ExpectInt()
    {
        var t = Peek();
        if (t.Kind == Tok.Num)
        {
            Advance();
            return t.Num;
        }
        Fail();
        return 0;
    }

    // ---- expressions ----

    // expr := and {OR and}
    Node Expr()
    {
        var left = And();
        while (AcceptKw("OR"))
        {
            var right = And();
            left = new Node(new Binary(Op.Or, left, right), left.Start, right.End);
        }
        return left;
    }

    // and := not {AND not}
    Node And()
    {
        var left = Not();
        while (AcceptKw("AND"))
        {
            var right = Not();
            left = new Node(new Binary(Op.And, left, right), left.Start, right.End);
        }
        return left;
    }

    // not := NOT not | cmp
    Node Not()
    {
        int start = Peek().Pos;
        if (AcceptKw("NOT"))
        {
            var inner = Not();
            return new Node(new Unary(Op.Not, inner), start, inner.End);
        }
        return Cmp();
    }

    // the comparison operator at the current token, or 0
    int CmpOp()
    {
        var t = Peek();
        if (t.Kind == Tok.Keyword)
        {
            return t.Word switch
            {
                "CONTAINS" => Op.Contains,
                "STARTS" => Op.Starts,
                _ => 0,
            };
        }
        if (t.Kind != Tok.Sym)
        {
            return 0;
        }
        return t.Text switch
        {
            "=" => Op.Eq,
            "!=" => Op.Ne,
            "<" => Op.Lt,
            "<=" => Op.Le,
            ">" => Op.Gt,
            ">=" => Op.Ge,
            _ => 0,
        };
    }

    // cmp := sum [op sum]
    Node Cmp()
    {
        var left = Sum();
        int op = CmpOp();
        if (op == 0)
        {
            return left;
        }
        Advance();
        var right = Sum();
        return new Node(new Binary(op, left, right), left.Start, right.End);
    }

    // sum := prod {(+|-) prod}
    Node Sum()
    {
        var left = Prod();
        while (true)
        {
            int op;
            if (IsSym("+"))
            {
                op = Op.Add;
            }
            else if (IsSym("-"))
            {
                op = Op.Sub;
            }
            else
            {
                break;
            }
            Advance();
            var right = Prod();
            left = new Node(new Binary(op, left, right), left.Start, right.End);
        }
        return left;
    }

    // prod := unary {(*|/|%) unary}
    Node Prod()
    {
        var left = UnaryExpr();
        while (true)
        {
            int op;
            if (IsSym("*"))
            {
                op = Op.Mul;
            }
            else if (IsSym("/"))
            {
                op = Op.Div;
            }
            else if (IsSym("%"))
            {
                op = Op.Mod;
            }
            else
            {
                break;
            }
            Advance();
            var right = UnaryExpr();
            left = new Node(new Binary(op, left, right), left.Start, right.End);
        }
        return left;
    }

    // unary := - unary | atom
    Node UnaryExpr()
    {
        int start = Peek().Pos;
        if (AcceptSym("-"))
        {
            var inner = UnaryExpr();
            return new Node(new Unary(Op.Neg, inner), start, inner.End);
        }
        return Atom();
    }

    // colref := ident [. ident]
    Node ColRef()
    {
        int start = Peek().Pos;
        var first = ExpectIdent();
        if (AcceptSym("."))
        {
            var second = ExpectIdent();
            return new Node(new Col(first, second), start, LastEnd());
        }
        return new Node(new Col("", first), start, LastEnd());
    }

    // atom := int | 'text' | colref | agg ( expr ) | COUNT ( * ) | ( expr )
    Node Atom()
    {
        var t = Peek();
        if (t.Kind == Tok.Num)
        {
            Advance();
            return new Node(new Num(t.Num), t.Pos, t.End);
        }
        if (t.Kind == Tok.Str)
        {
            Advance();
            return new Node(new Str(t.Word), t.Pos, t.End);
        }
        if (t.Kind == Tok.Ident)
        {
            return ColRef();
        }
        if (t.Kind == Tok.Keyword && AggOf(t.Word) != 0)
        {
            int f = AggOf(t.Word);
            Advance();
            ExpectSym("(");
            if (f == AggFunc.Count && AcceptSym("*"))
            {
                ExpectSym(")");
                return new Node(new CountStar(), t.Pos, LastEnd());
            }
            var arg = Expr();
            ExpectSym(")");
            return new Node(new Agg(f, arg), t.Pos, LastEnd());
        }
        if (AcceptSym("("))
        {
            var inner = Expr();
            ExpectSym(")");
            return new Node(inner.E, t.Pos, LastEnd());
        }
        Fail();
        return Node.Empty();
    }

    // ---- statements ----

    Item Item()
    {
        int start = Peek().Pos;
        var e = Expr();
        var text = src[start..Math.Max(start, LastEnd())];
        var alias = "";
        if (AcceptKw("AS"))
        {
            alias = ExpectIdent();
        }
        return new Item(e, alias, text);
    }

    // oitem := (ident | ident.ident | int) [ASC | DESC]
    OrderItem OrderItem()
    {
        var o = new OrderItem();
        if (Peek().Kind == Tok.Num)
        {
            o.Position = ExpectInt();
        }
        else
        {
            o.Name = ExpectIdent();
            if (AcceptSym("."))
            {
                o.Name = o.Name + "." + ExpectIdent();
            }
        }
        if (AcceptKw("DESC"))
        {
            o.Desc = true;
        }
        else
        {
            AcceptKw("ASC");
        }
        return o;
    }

    Select Select()
    {
        var s = new Select();
        ExpectKw("SELECT");
        if (AcceptSym("*"))
        {
            s.Star = true;
        }
        else
        {
            s.Items.Add(Item());
            while (AcceptSym(","))
            {
                s.Items.Add(Item());
            }
        }
        ExpectKw("FROM");
        s.Table = ExpectIdent();
        while (AcceptKw("JOIN"))
        {
            var name = ExpectIdent();
            ExpectKw("ON");
            var left = ColRef();
            ExpectSym("=");
            var right = ColRef();
            var cond = new Node(new Binary(Op.Eq, left, right), left.Start, right.End);
            s.Joins.Add(new Join(name, cond));
        }
        if (AcceptKw("WHERE"))
        {
            s.HasWhere = true;
            s.Cond = Expr();
        }
        if (AcceptKw("GROUP"))
        {
            ExpectKw("BY");
            s.Group.Add(ColRef());
            while (AcceptSym(","))
            {
                s.Group.Add(ColRef());
            }
        }
        if (AcceptKw("ORDER"))
        {
            ExpectKw("BY");
            s.Order.Add(OrderItem());
            while (AcceptSym(","))
            {
                s.Order.Add(OrderItem());
            }
        }
        if (AcceptKw("LIMIT"))
        {
            s.HasLimit = true;
            s.Limit = ExpectInt();
        }
        return s;
    }

    // literal := int | -int | 'text'
    Node Literal()
    {
        var t = Peek();
        if (t.Kind == Tok.Str)
        {
            Advance();
            return new Node(new Str(t.Word), t.Pos, t.End);
        }
        bool neg = AcceptSym("-");
        long v = ExpectInt();
        return new Node(new Num(neg ? -v : v), t.Pos, LastEnd());
    }

    Insert Insert()
    {
        ExpectKw("INSERT");
        ExpectKw("INTO");
        var name = ExpectIdent();
        ExpectKw("VALUES");
        ExpectSym("(");
        var values = new List<Node> { Literal() };
        while (AcceptSym(","))
        {
            values.Add(Literal());
        }
        ExpectSym(")");
        return new Insert(name, values);
    }

    Assign Assign()
    {
        var col = ExpectIdent();
        ExpectSym("=");
        return new Assign(col, Expr());
    }

    Update Update()
    {
        ExpectKw("UPDATE");
        var u = new Update { Table = ExpectIdent() };
        ExpectKw("SET");
        u.Sets.Add(Assign());
        while (AcceptSym(","))
        {
            u.Sets.Add(Assign());
        }
        if (AcceptKw("WHERE"))
        {
            u.HasWhere = true;
            u.Cond = Expr();
        }
        return u;
    }

    Delete Delete()
    {
        ExpectKw("DELETE");
        ExpectKw("FROM");
        var d = new Delete { Table = ExpectIdent() };
        if (AcceptKw("WHERE"))
        {
            d.HasWhere = true;
            d.Cond = Expr();
        }
        return d;
    }

    CreateIndex CreateIndex()
    {
        ExpectKw("CREATE");
        ExpectKw("INDEX");
        ExpectKw("ON");
        var name = ExpectIdent();
        ExpectSym("(");
        var col = ExpectIdent();
        ExpectSym(")");
        return new CreateIndex(name, col);
    }

    static int AggOf(string w) => w switch
    {
        "COUNT" => AggFunc.Count,
        "SUM" => AggFunc.Sum,
        "MIN" => AggFunc.Min,
        "MAX" => AggFunc.Max,
        "AVG" => AggFunc.Avg,
        _ => 0,
    };

    // Parses one statement. An optional ";" may end it; nothing may follow.
    public static Parsed Parse(string src)
    {
        var p = new Parser(src);
        Stmt stmt = new NoStmt();
        if (p.IsKw("SELECT"))
        {
            stmt = new SelectStmt(p.Select());
        }
        else if (p.AcceptKw("EXPLAIN"))
        {
            stmt = new ExplainStmt(p.Select());
        }
        else if (p.IsKw("INSERT"))
        {
            stmt = new InsertStmt(p.Insert());
        }
        else if (p.IsKw("UPDATE"))
        {
            stmt = new UpdateStmt(p.Update());
        }
        else if (p.IsKw("DELETE"))
        {
            stmt = new DeleteStmt(p.Delete());
        }
        else if (p.IsKw("CREATE"))
        {
            stmt = new IndexStmt(p.CreateIndex());
        }
        else
        {
            p.Fail();
        }
        p.AcceptSym(";");
        if (p.Peek().Kind != Tok.End)
        {
            p.Fail();
        }
        return new Parsed(stmt, p.err);
    }
}
