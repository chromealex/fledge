func fib(_ n: Int32) -> Int32 {
    n < 2 ? n : fib(n - 1) + fib(n - 2)
}

print(fib(Int32("42")!))
