/* Runs statements: evaluates expressions, joins, filters, groups, sorts and changes tables. */
#ifndef MINIDB_EXEC_H
#define MINIDB_EXEC_H

#include "plan.h"
#include "table.h"

DEFINE_VEC(LongVecVec, LongVec)
DEFINE_VEC(StrVecVec, StrVec)

/* The result of one statement. */
typedef struct {
    char *err;          /* "" when the statement worked */
    bool is_table;      /* SELECT: names, columns and order are set; else lines */
    StrVec lines;       /* own strings */
    StrVec names;       /* borrowed from the plan */
    BoolVec is_text;
    LongVecVec ints;    /* per output column, used for integer columns */
    StrVecVec texts;    /* per output column, used for text columns (borrowed strings) */
    IntVec order;       /* the rows of the result, after ORDER BY and LIMIT */
} Result;

/* What an expression is evaluated on: one combination of rows, and the aggregates of a group. */
typedef struct {
    Table *const *tables;
    const int *rows; /* combinations, one row number per table, one after the other */
    int base;        /* where the current combination starts in rows; -1 for none */
    const int64_t *aggs;
    int agg_base;
} Ctx;

int result_row_count(const Result *r);
void free_result(Result *r);
int64_t eval_int(const Code *c, const Ctx *x);
const char *eval_text(const Code *c, const Ctx *x);
Result *run_select(const Query *q);
/* Parses, plans and runs one statement. */
Result *execute(Db *db, const char *src);

#endif
