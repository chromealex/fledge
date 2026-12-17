/* Test data: pseudo random numbers, generation of the four tables as CSV text, and the CSV loader. */
#ifndef MINIDB_DATA_H
#define MINIDB_DATA_H

#include "table.h"

typedef struct {
    int64_t state;
    StrVec syllables;
} Rng;

Rng *new_rng(void);
int64_t rng_next(Rng *r);
int rng_rand(Rng *r, int n);

typedef struct {
    char *cities;
    char *customers;
    char *products;
    char *orders;
} Dataset;

Dataset generate(void);
int64_t parse_long(const char *s);
/* Creates a table from CSV text, which it splits in place: text cells point into it. */
Table *load(const char *name, char *text);

#endif
