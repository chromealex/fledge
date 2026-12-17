// fib(42), plain recursion with two calls, AArch64 (Apple arm64, Mach-O)
    .section __TEXT,__cstring
fmt: .asciz "%lld\n"
    .text
    .p2align 2
fib:                            // w0 = n -> w0
    cmp w0, #2
    b.lt 1f
    stp x29, x30, [sp, #-32]!
    stp x19, x20, [sp, #16]
    mov x29, sp
    sub w19, w0, #2
    sub w0, w0, #1
    bl fib
    mov w20, w0
    mov w0, w19
    bl fib
    add w0, w0, w20
    ldp x19, x20, [sp, #16]
    ldp x29, x30, [sp], #32
1:  ret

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
