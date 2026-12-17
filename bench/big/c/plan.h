/* Binds names of a statement to tables and columns, checks types and picks the access path. */
#ifndef MINIDB_PLAN_H
#define MINIDB_PLAN_H

#include "ast.h"
#include "table.h"

typedef enum {
    C_INT_LIT,
    C_TEXT_LIT,
    C_INT_COL,  /* slot of the table in the query, column */
    C_TEXT_COL,
    C_AGG_VAL,  /* value of the aggregate with this number in the current group */
    C_NEG,
    C_NOT,
    C_AND,
    C_OR,
    C_ARITH,    /* OP_ADD .. OP_MOD */
    C_CMP_INT,  /* OP_EQ .. OP_GE */
    C_CMP_TEXT,
    C_CONTAINS,
    C_STARTS
} CodeKind;

/* An expression with columns resolved and types checked. */
typedef struct Code Code;
struct Code {
    CodeKind kind;
    union {
        int64_t num;      /* C_INT_LIT */
        const char *text; /* C_TEXT_LIT */
        struct {
            int slot;
            int col;
        } col;            /* C_INT_COL, C_TEXT_COL */
        int agg;          /* C_AGG_VAL */
        struct {
            int op;
            Code *a;
            Code *b;
        } op;             /* the others */
    } u;
};

DEFINE_VEC(CodeVec, Code *)

typedef struct {
    int func;  /* AGG_* */
    Code *arg; /* not used by COUNT */
} AggSpec;

DEFINE_VEC(AggSpecVec, AggSpec)

/* where the rows of the first table come from */
typedef struct {
    bool use_index;
    int index; /* position in the table's indexes */
    int col;
    bool is_text;
    int64_t key_int;
    const char *key_text;
} Access;

typedef struct {
    int slot;       /* slot of the joined table */
    int col;        /* its ON column */
    int other_slot; /* the earlier table of the ON condition */
    int other_col;
    bool is_text;
    int index;      /* index of the joined table on col, or -1 for a temporary hash table */
} JoinPlan;

DEFINE_VEC(JoinPlanVec, JoinPlan)

typedef struct {
    const char *name;
    Code *code;
    bool is_text;
} OutCol;

DEFINE_VEC(OutColVec, OutCol)

typedef struct {
    int col; /* output column */
    bool desc;
} SortKey;

DEFINE_VEC(SortKeyVec, SortKey)

typedef struct {
    char *err;
    TableVec tables; /* FROM table, then the joined ones (the slots) */
    StrVec names;
    Access access;
    JoinPlanVec joins;
    bool has_filter;
    Code *filter;
    CodeVec group;
    BoolVec group_text;
    bool grouped; /* GROUP BY or aggregates: output rows are groups */
    AggSpecVec aggs;
    OutColVec outs; /* output columns; for UPDATE the new values */
    IntVec set_cols; /* UPDATE: the column each of outs goes to */
    SortKeyVec keys;
    bool has_limit;
    int64_t limit;
} Query;

/* Plans a SELECT. Errors are found in the order: tables, items, ON, WHERE, GROUP BY, ORDER BY. */
Query *plan_select(const Db *db, const Select *s, const char *src);
/* Plans UPDATE: outs[i] is the new value of column set_cols[i]. */
Query *plan_update(const Db *db, const Update *u, const char *src);
Query *plan_delete(const Db *db, const Delete *d, const char *src);
/* The lines EXPLAIN prints. */
StrVec explain(const Query *q);

#endif
