/* Syntax tree of the statements. */
#ifndef MINIDB_AST_H
#define MINIDB_AST_H

#include "util.h"

/* operators of Unary and Binary nodes */
enum {
    OP_ADD = 1,
    OP_SUB,
    OP_MUL,
    OP_DIV,
    OP_MOD,
    OP_EQ,
    OP_NE,
    OP_LT,
    OP_LE,
    OP_GT,
    OP_GE,
    OP_AND,
    OP_OR,
    OP_CONTAINS,
    OP_STARTS,
    OP_NEG,
    OP_NOT
};

/* aggregate functions */
enum { AGG_COUNT = 1, AGG_SUM, AGG_MIN, AGG_MAX, AGG_AVG };

typedef struct Node Node;

typedef enum { E_NUM, E_STR, E_COL, E_UNARY, E_BINARY, E_AGG, E_COUNT_STAR } ExprKind;

typedef struct {
    ExprKind kind;
    union {
        int64_t num; /* E_NUM */
        char *str;   /* E_STR */
        struct {
            char *table; /* "" when not given */
            char *col;
        } col;
        struct {
            int op; /* also the function of E_AGG */
            Node *a;
            Node *b; /* E_BINARY only */
        } op;
    } u;
} Expr;

/* An expression with the byte range of its source text. */
struct Node {
    Expr e;
    int start;
    int end;
};

DEFINE_VEC(NodeVec, Node *)

typedef struct {
    Node *expr;
    char *alias; /* "" when there is none */
    char *text;  /* source text of the item, without the alias */
} Item;

DEFINE_VEC(ItemVec, Item)

typedef struct {
    char *table;
    Node *cond; /* Binary(OP_EQ, Col, Col) */
} Join;

DEFINE_VEC(JoinVec, Join)

typedef struct {
    char *name; /* output column name, or "" when given by position */
    int64_t position;
    bool desc;
} OrderItem;

DEFINE_VEC(OrderItemVec, OrderItem)

typedef struct {
    bool star;
    ItemVec items;
    char *table;
    JoinVec joins;
    bool has_where;
    Node *cond;
    NodeVec group; /* Col nodes */
    OrderItemVec order;
    bool has_limit;
    int64_t limit;
} Select;

typedef struct {
    char *col;
    Node *expr;
} Assign;

DEFINE_VEC(AssignVec, Assign)

typedef struct {
    char *table;
    NodeVec values; /* Num or Str */
} Insert;

typedef struct {
    char *table;
    AssignVec sets;
    bool has_where;
    Node *cond;
} Update;

typedef struct {
    char *table;
    bool has_where;
    Node *cond;
} Delete;

typedef struct {
    char *table;
    char *col;
} CreateIndex;

typedef enum { S_SELECT, S_EXPLAIN, S_INSERT, S_UPDATE, S_DELETE, S_INDEX, S_NONE } StmtKind;

typedef struct {
    StmtKind kind;
    union {
        Select *select; /* S_SELECT, S_EXPLAIN */
        Insert *insert;
        Update *update;
        Delete *del;
        CreateIndex *index;
    } u;
} Stmt;

Node *node(Expr e, int start, int end);
Node *empty_node(void);
Expr num_expr(int64_t v);
Expr str_expr(char *s);
Expr col_expr(char *table, char *col);
Expr unary_expr(int op, Node *a);
Expr binary_expr(int op, Node *a, Node *b);
Expr agg_expr(int func, Node *a);
Expr count_star_expr(void);
Select *new_select(void);
const char *op_name(int op);
const char *agg_name(int f);
char *show(const Node *n);

#endif
