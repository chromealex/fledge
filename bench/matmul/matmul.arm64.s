// 800x800 matrix multiply in doubles, loop order i, k, j as in the C version, AArch64 (Apple arm64, Mach-O)
    .section __TEXT,__cstring
fmt: .asciz "%lld\n"
    .text
    .globl _main
    .p2align 2
_main:
    sub sp, sp, #64
    stp x29, x30, [sp, #48]
    add x29, sp, #48
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    mov x22, #800               // n
    mul x0, x22, x22
    lsl x0, x0, #3
    bl _malloc
    mov x19, x0                 // a
    mul x0, x22, x22
    lsl x0, x0, #3
    bl _malloc
    mov x20, x0                 // b
    mul x0, x22, x22
    mov x1, #8
    bl _calloc
    mov x21, x0                 // c
    mul x14, x22, x22           // n * n
    mov x9, #0
    mov x10, #7
    mov x11, #5
init:                           // a[i] = i % 7, b[i] = i % 5
    udiv x12, x9, x10
    msub x12, x12, x10, x9
    scvtf d0, x12
    str d0, [x19, x9, lsl #3]
    udiv x12, x9, x11
    msub x12, x12, x11, x9
    scvtf d0, x12
    str d0, [x20, x9, lsl #3]
    add x9, x9, #1
    cmp x9, x14
    b.lt init
    mov x9, #0                  // i
iloop:
    mov x10, #0                 // k
kloop:
    madd x12, x9, x22, x10
    ldr d0, [x19, x12, lsl #3]  // x = a[i * n + k]
    mul x12, x9, x22
    add x12, x21, x12, lsl #3   // &c[i * n]
    mul x13, x10, x22
    add x13, x20, x13, lsl #3   // &b[k * n]
    mov x15, x22                // j count
jloop:
    ldr d1, [x13], #8
    ldr d2, [x12]
    fmul d1, d0, d1
    fadd d2, d2, d1
    str d2, [x12], #8
    subs x15, x15, #1
    b.ne jloop
    add x10, x10, #1
    cmp x10, x22
    b.lt kloop
    add x9, x9, #1
    cmp x9, x22
    b.lt iloop
    movi d0, #0                 // sum
    mov x9, #0
sum:
    ldr d1, [x21, x9, lsl #3]
    fadd d0, d0, d1
    add x9, x9, #1
    cmp x9, x14
    b.lt sum
    fcvtzs x0, d0
    str x0, [sp]                // printf's variadic argument goes on the stack
    mov x1, x0                  // (in x1 on Linux)
    adrp x0, fmt@PAGE
    add x0, x0, fmt@PAGEOFF
    bl _printf
    mov w0, #0
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x29, x30, [sp, #48]
    add sp, sp, #64
    ret
