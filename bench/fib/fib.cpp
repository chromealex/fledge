#include <cstdint>
#include <iostream>
static int64_t fib(int64_t n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
int main() { volatile int64_t n = 42; std::cout << fib(n) << "\n"; }
