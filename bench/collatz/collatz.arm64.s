// longest Collatz chain below 5M, one step at a time, AArch64 (Apple arm64, Mach-O)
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
outer:
    mov x13, x12                // n
    mov w14, #0                 // steps
chain:
    cmp x13, #1
    b.eq done
    tbnz x13, #0, odd
    asr x13, x13, #1
    add w14, w14, #1
    b chain
odd:
    add x13, x13, x13, lsl #1   // 3n + 1
    add x13, x13, #1
    add w14, w14, #1
    b chain
done:
    cmp w14, w10
    b.le 1f
    mov w10, w14
    mov x11, x12
1:  add x12, x12, #1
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
