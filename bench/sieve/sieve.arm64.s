// sieve of Eratosthenes up to 50M, byte flags, AArch64 (Apple arm64, Mach-O)
    .section __TEXT,__cstring
fmt: .asciz "%lld\n"
    .text
    .globl _main
    .p2align 2
_main:
    sub sp, sp, #32
    stp x29, x30, [sp, #16]
    add x29, sp, #16
    str x19, [sp, #8]           // callee-saved
    movz x19, #0xF080           // N = 50000000 = 0x2FAF080
    movk x19, #0x2FA, lsl #16
    add x0, x19, #1
    mov x1, #1
    bl _calloc
    mov x2, #0                  // count
    mov x3, #2                  // i
    mov w6, #1
outer:
    ldrb w4, [x0, x3]
    cbnz w4, next
    add x2, x2, #1
    mul x5, x3, x3              // j = i * i
    cmp x5, x19
    b.gt next
inner:
    strb w6, [x0, x5]
    add x5, x5, x3
    cmp x5, x19
    b.le inner
next:
    add x3, x3, #1
    cmp x3, x19
    b.le outer
    str x2, [sp]                // printf's variadic argument goes on the stack
    mov x1, x2                  // (in x1 on Linux)
    adrp x0, fmt@PAGE
    add x0, x0, fmt@PAGEOFF
    bl _printf
    mov w0, #0
    ldr x19, [sp, #8]
    ldp x29, x30, [sp, #16]
    add sp, sp, #32
    ret
