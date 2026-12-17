// sieve of Eratosthenes up to 50M, byte flags, AArch64 (Apple arm64), optimised:
// the crossing-out loop stores four bytes a round, and once i * i > N nothing is crossed out any more,
// so the rest of the primes are counted 16 flags at a time with NEON.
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
    bl _calloc                  // x0 = flags
    add x8, x0, x19             // &flags[N]
    mov x2, #0                  // count
    mov x3, #2                  // i
    mov w6, #1
    mov x5, #4                  // i * i
outer:                          // phase 1: i * i <= N
    ldrb w4, [x0, x3]
    cbnz w4, next
    add x2, x2, #1
    add x7, x0, x5              // p = &flags[i * i]
    add x10, x3, x3             // 2i
    add x11, x10, x3            // 3i
    lsl x12, x3, #2             // 4i
    add x13, x7, x11
    cmp x13, x8
    b.hi tail
four:
    strb w6, [x7]
    strb w6, [x7, x3]
    strb w6, [x7, x10]
    strb w6, [x7, x11]
    add x7, x7, x12
    add x13, x7, x11
    cmp x13, x8
    b.ls four
tail:
    cmp x7, x8
    b.hi next
    strb w6, [x7]
    add x7, x7, x3
    b tail
next:
    add x5, x5, x3, lsl #1      // (i + 1)^2 = i^2 + 2i + 1
    add x5, x5, #1
    add x3, x3, #1
    cmp x5, x19
    b.le outer
                                // phase 2: count zero flags in [i, N]
    add x7, x0, x3              // p
    add x9, x8, #1              // end = &flags[N + 1]
    sub x14, x9, x7             // number of flags
    movi v2.2d, #0              // 8 x 16-bit sums
    movi v3.2d, #0              // 4 x 32-bit sums
blocks:
    mov x15, #2048              // rounds before the 16-bit sums are folded (2 per lane a round)
sixteen:
    sub x13, x9, x7
    cmp x13, #16
    b.lt fold
    ld1 {v0.16b}, [x7], #16
    uadalp v2.8h, v0.16b
    subs x15, x15, #1
    b.ne sixteen
    uadalp v3.4s, v2.8h
    movi v2.2d, #0
    b blocks
fold:
    uadalp v3.4s, v2.8h
    addv s3, v3.4s
    fmov w13, s3                // set flags among the counted
rest:
    cmp x7, x9
    b.hs done
    ldrb w4, [x7], #1
    add w13, w13, w4
    b rest
done:
    add x2, x2, x14
    sub x2, x2, x13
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
