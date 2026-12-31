#ifdef TMP
#define SUB(c, x) ({ double t = (x); c - t; })
#else
#define SUB(c, x) (c - (x))
#endif
void a(double *o, const int *x, int n) { for (int i = 0; i < n; i++) o[i] = SUB(1.0, (double)x[i]); }
double b(const double *x, int n) { double s = 0; for (int i = 0; i < n; i++) s += SUB(2.5, x[i] * x[i]); return s; }
void c(double *o, const double *x, const double *y, int n) { for (int i = 0; i < n; i++) o[i] = SUB(1.0, x[i] * y[i]) * SUB(3.0, x[i] / y[i]); }
double d(double x) { for (int i = 0; i < 9; i++) x = x * SUB(2.0, x * 0.3); return x; }
