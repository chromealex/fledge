/* Recursive descent parser: statement text to syntax tree. */
#ifndef MINIDB_PARSER_H
#define MINIDB_PARSER_H

#include "ast.h"

typedef struct {
    Stmt stmt;
    char *err; /* "" when the statement is valid */
} Parsed;

/* Parses one statement. An optional ";" may end it; nothing may follow. */
Parsed parse(const char *src);

#endif
