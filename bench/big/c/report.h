/* Text output: result tables and the final region report. */
#ifndef MINIDB_REPORT_H
#define MINIDB_REPORT_H

#include "exec.h"
#include "table.h"

void pad_right(StrBuf *out, const char *s, int w);
void pad_left(StrBuf *out, const char *s, int w);
/* The lines printed for the result of a statement (new strings). */
StrVec format_result(const Result *res);
/* cents as dollars with two decimals: 123456 -> "1234.56", 5 -> "0.05" */
char *dollars(int64_t cents);
/* Customers and revenue per region, computed with the table functions directly. */
StrVec region_report(const Db *db);

#endif
