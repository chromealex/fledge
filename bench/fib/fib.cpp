#include <cstdint>
#include <iostream>
static int32_t fib(int32_t n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
int main() { volatile int32_t n = 42; std::cout << fib(n) << "\n"; }
