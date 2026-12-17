// fib(42), AArch64 (Apple arm64), optimised as clang does it: the second recursive call becomes a loop,
// fib(n) = fib(n-1) + fib(n-3) + ... + fib(n-1-2k) + (0 or 1), and leaf calls are not made at all.
    .section __TEXT,__cstring
fmt: .asciz "%lld\n"
    .text
    .p2align 4
fib:                            // w0 = n >= 2 -> w0; no frame pointer, two saved registers
    stp x19, x20, [sp, #-32]!
    str x30, [sp, #16]
    mov w19, w0                 // n
    mov w20, #0                 // sum
1:  sub w0, w19, #1             // fib(n - 1)
    cmp w0, #2
    b.lt 2f                     // leaf: fib(m) = m for m < 2
    bl fib
2:  add w20, w20, w0
    sub w19, w19, #2
    cmp w19, #2
    b.ge 1b
    add w0, w20, w19            // + fib(n) for the last n < 2
    ldr x30, [sp, #16]
    ldp x19, x20, [sp], #32
    ret

    .globl _main
    .p2align 2
_main:
    sub sp, sp, #32
    stp x29, x30, [sp, #16]
    add x29, sp, #16
    mov w0, #42
    bl fib
    sxtw x0, w0
    str x0, [sp]                // printf's variadic argument goes on the stack on Apple arm64
    mov x1, x0                  // (in x1 on Linux)
    adrp x0, fmt@PAGE
    add x0, x0, fmt@PAGEOFF
    bl _printf
    mov w0, #0
    ldp x29, x30, [sp, #16]
    add sp, sp, #32
    ret
