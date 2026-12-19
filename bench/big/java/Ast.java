// Syntax tree of the statements.
import java.util.ArrayList;
import java.util.List;

final class Ast {
    private Ast() {}

    // operators of Unary and Binary nodes
    static final int OP_ADD = 1, OP_SUB = 2, OP_MUL = 3, OP_DIV = 4, OP_MOD = 5;
    static final int OP_EQ = 6, OP_NE = 7, OP_LT = 8, OP_LE = 9, OP_GT = 10, OP_GE = 11;
    static final int OP_AND = 12, OP_OR = 13, OP_CONTAINS = 14, OP_STARTS = 15, OP_NEG = 16, OP_NOT = 17;

    // aggregate functions
    static final int AGG_COUNT = 1, AGG_SUM = 2, AGG_MIN = 3, AGG_MAX = 4, AGG_AVG = 5;
}

sealed interface Expr {
    record Num(long value) implements Expr {}
    record Str(String text) implements Expr {}
    record Col(String table, String name) implements Expr {} // table is "" when not given
    record Unary(int op, Node a) implements Expr {}
    record Binary(int op, Node a, Node b) implements Expr {}
    record Agg(int func, Node arg) implements Expr {}
    record CountStar() implements Expr {}
}

// An expression with the byte range of its source text.
record Node(Expr e, int start, int end) {
    // a placeholder for missing parts
    static Node empty() {
        return new Node(new Expr.Num(0), 0, 0);
    }
}

record Item(Node expr, String alias, String text) {} // alias "" when there is none; text without the alias

record Join(String table, Node cond) {} // cond: Binary(OP_EQ, Col, Col)

final class OrderItem {
    String name = ""; // output column name, or "" when given by position
    long position;
    boolean desc;
}

final class Select {
    boolean star;
    final List<Item> items = new ArrayList<>();
    String table = "";
    final List<Join> joins = new ArrayList<>();
    boolean hasWhere;
    Node cond = Node.empty();
    final List<Node> group = new ArrayList<>(); // Col nodes
    final List<OrderItem> order = new ArrayList<>();
    boolean hasLimit;
    long limit;
}

record Assign(String col, Node expr) {}

record Insert(String table, List<Node> values) {} // Num or Str

final class Update {
    String table = "";
    final List<Assign> sets = new ArrayList<>();
    boolean hasWhere;
    Node cond = Node.empty();
}

final class Delete {
    String table = "";
    boolean hasWhere;
    Node cond = Node.empty();
}

record CreateIndex(String table, String col) {}

sealed interface Stmt {
    record SelectStmt(Select s) implements Stmt {}
    record ExplainStmt(Select s) implements Stmt {}
    record InsertStmt(Insert i) implements Stmt {}
    record UpdateStmt(Update u) implements Stmt {}
    record DeleteStmt(Delete d) implements Stmt {}
    record IndexStmt(CreateIndex c) implements Stmt {}
    record NoStmt() implements Stmt {}
}
