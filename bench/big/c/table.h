/* Tables stored column by column, with indexes from a key to the ascending rows that hold it. */
#ifndef MINIDB_TABLE_H
#define MINIDB_TABLE_H

#include "util.h"

typedef struct {
    char *name;
    bool is_text;
    LongVec ints; /* used when the column holds integers */
    StrVec texts; /* used when it holds text */
} Column;

DEFINE_VEC(ColumnVec, Column)

/* An index maps a key to the ascending list of live rows with that key (values: IntVec *). */
typedef struct {
    int col;
    bool is_text;
    IntMap by_int;
    StrMap by_text;
} Index;

DEFINE_VEC(IndexVec, Index *)

typedef struct {
    char *name;
    ColumnVec cols;
    BoolVec dead; /* one flag per row number */
    int live;     /* number of rows that are not dead */
    IndexVec indexes;
} Table;

DEFINE_VEC(TableVec, Table *)

typedef struct {
    TableVec tables;
} Db;

Db *new_db(void);
Table *new_table(const char *name);
void add_column(Table *t, const char *name, bool is_text);
int find_table(const Db *db, const char *name);
int col_index(const Table *t, const char *name);
int row_count(const Table *t);
bool is_live(const Table *t, int row);
int64_t get_int(const Table *t, int row, int col);
const char *get_text(const Table *t, int row, int col);
IntVec live_rows(const Table *t);
int add_row(Table *t, const int64_t *ints, char *const *texts);

int find_index(const Table *t, int col);
Index *build_index(const Table *t, int col);
void free_index(Index *ix);
bool create_index(Table *t, int col);
const IntVec *rows_of_int(const Index *ix, int64_t key);
const IntVec *rows_of_text(const Index *ix, const char *key);

void set_int(Table *t, int row, int col, int64_t v);
void set_text(Table *t, int row, int col, char *v);
void delete_row(Table *t, int row);

#endif
