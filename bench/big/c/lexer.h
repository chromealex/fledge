/* Splits a statement into tokens. */
#ifndef MINIDB_LEXER_H
#define MINIDB_LEXER_H

#include "util.h"

typedef enum {
    TNum,     /* digits */
    TStr,     /* 'text' */
    TIdent,   /* lower case name */
    TKeyword, /* a keyword in any case */
    TSym,     /* punctuation and operators */
    TBad,     /* anything the grammar never accepts */
    TEnd      /* end of the statement */
} Tok;

typedef struct {
    Tok kind;
    char *text;  /* as written */
    char *word;  /* keyword in upper case, or the contents of a string */
    int64_t num; /* value of a number */
    int pos;     /* byte offset of the first byte */
    int end;     /* byte offset after the last byte */
} Token;

DEFINE_VEC(TokenVec, Token)

bool is_keyword(const char *w);
/* All tokens of src; the last one is always TEnd. */
TokenVec tokenize(const char *src);

#endif
