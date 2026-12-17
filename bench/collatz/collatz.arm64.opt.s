// longest Collatz chain below 5M, AArch64 (Apple arm64), optimised: all halvings in a row are done at once
// (count trailing zeros, shift), and since 3n + 1 is always even the next round starts with them again.
// The step count is the same as one step at a time.
    .section __TEXT,__cstring
fmt: .asciz "%lld\n"
    .text
    .globl _main
    .p2align 2
_main:
    sub sp, sp, #32
    stp x29, x30, [sp, #16]
    add x29, sp, #16
    movz w9, #0x4B40            // limit = 5000000 = 0x4C4B40
    movk w9, #0x4C, lsl #16
    mov w10, #0                 // best
    mov x11, #0                 // best_n
    mov x12, #1                 // i
    .p2align 4
outer:
    rbit x15, x12               // n = i with its trailing zeros removed
    clz x15, x15
    lsr x13, x12, x15
    mov w14, w15                // steps
    cmp x13, #1
    b.eq done
    .p2align 4
chain:                          // n odd and > 1
    add x13, x13, x13, lsl #1
    add x13, x13, #1            // 3n + 1
    rbit x15, x13
    clz x15, x15
    lsr x13, x13, x15
    add w14, w14, w15
    add w14, w14, #1
    cmp x13, #1
    b.ne chain
done:
    cmp w14, w10
    csel w10, w14, w10, gt
    csel x11, x12, x11, gt
    add x12, x12, #1
    cmp x12, x9
    b.lt outer
    str x11, [sp]               // printf's variadic argument goes on the stack
    mov x1, x11                  // (in x1 on Linux)
    adrp x0, fmt@PAGE
    add x0, x0, fmt@PAGEOFF
    bl _printf
    mov w0, #0
    ldp x29, x30, [sp, #16]
    add sp, sp, #32
    ret
