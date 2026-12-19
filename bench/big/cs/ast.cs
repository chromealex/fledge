// Syntax tree of the statements.
namespace Minidb;

// operators of Unary and Binary nodes
public static class Op
{
    public const int Add = 1, Sub = 2, Mul = 3, Div = 4, Mod = 5;
    public const int Eq = 6, Ne = 7, Lt = 8, Le = 9, Gt = 10, Ge = 11;
    public const int And = 12, Or = 13, Contains = 14, Starts = 15, Neg = 16, Not = 17;
}

// aggregate functions
public static class AggFunc
{
    public const int Count = 1, Sum = 2, Min = 3, Max = 4, Avg = 5;
}

public abstract record Expr;
public sealed record Num(long Value) : Expr;
public sealed record Str(string Text) : Expr;
public sealed record Col(string Table, string Name) : Expr; // Table is "" when not given
public sealed record Unary(int Op, Node A) : Expr;
public sealed record Binary(int Op, Node A, Node B) : Expr;
public sealed record Agg(int Func, Node Arg) : Expr;
public sealed record CountStar : Expr;

// An expression with the byte range of its source text.
public sealed record Node(Expr E, int Start, int End)
{
    // a placeholder for missing parts
    public static Node Empty() => new(new Num(0), 0, 0);
}

public sealed record Item(Node Expr, string Alias, string Text); // Alias "" when there is none; Text without the alias

public sealed record Join(string Table, Node Cond); // Cond: Binary(Op.Eq, Col, Col)

public sealed class OrderItem
{
    public string Name = ""; // output column name, or "" when given by position
    public long Position;
    public bool Desc;
}

public sealed class Select
{
    public bool Star;
    public List<Item> Items = new();
    public string Table = "";
    public List<Join> Joins = new();
    public bool HasWhere;
    public Node Cond = Node.Empty();
    public List<Node> Group = new(); // Col nodes
    public List<OrderItem> Order = new();
    public bool HasLimit;
    public long Limit;
}

public sealed record Assign(string Col, Node Expr);

public sealed record Insert(string Table, List<Node> Values); // Num or Str

public sealed class Update
{
    public string Table = "";
    public List<Assign> Sets = new();
    public bool HasWhere;
    public Node Cond = Node.Empty();
}

public sealed class Delete
{
    public string Table = "";
    public bool HasWhere;
    public Node Cond = Node.Empty();
}

public sealed record CreateIndex(string Table, string Col);

public abstract record Stmt;
public sealed record SelectStmt(Select S) : Stmt;
public sealed record ExplainStmt(Select S) : Stmt;
public sealed record InsertStmt(Insert I) : Stmt;
public sealed record UpdateStmt(Update U) : Stmt;
public sealed record DeleteStmt(Delete D) : Stmt;
public sealed record IndexStmt(CreateIndex C) : Stmt;
public sealed record NoStmt : Stmt;
