// 800x800 matrix multiply in doubles, AArch64 (Apple arm64), optimised with NEON:
// a 4x8 block of c stays in 16 registers while k runs over the whole row, so c is written once
// and each b row piece loaded feeds 16 fused multiply-adds (all values are small integers, so exact).
// Needs n divisible by 8.
    .section __TEXT,__cstring
fmt: .asciz "%lld\n"
    .text
    .globl _main
    .p2align 2
_main:
    sub sp, sp, #144            // [sp]: printf argument; then saved registers
    stp x29, x30, [sp, #128]
    add x29, sp, #128
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    str x23, [sp, #48]
    stp d8, d9, [sp, #64]       // v8-v15 are callee-saved (low halves)
    stp d10, d11, [sp, #80]
    stp d12, d13, [sp, #96]
    stp d14, d15, [sp, #112]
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
    lsl x23, x22, #3            // n * 8, a row in bytes
    mov x9, #0                  // i0
iblk:
    mov x10, #0                 // j0
jblk:
    movi v0.2d, #0
    movi v1.2d, #0
    movi v2.2d, #0
    movi v3.2d, #0
    movi v4.2d, #0
    movi v5.2d, #0
    movi v6.2d, #0
    movi v7.2d, #0
    movi v8.2d, #0
    movi v9.2d, #0
    movi v10.2d, #0
    movi v11.2d, #0
    movi v12.2d, #0
    movi v13.2d, #0
    movi v14.2d, #0
    movi v15.2d, #0
    mul x12, x9, x23
    add x1, x19, x12            // &a[i0][0]
    add x2, x1, x23             // &a[i0 + 1][0]
    add x3, x2, x23
    add x4, x3, x23
    add x5, x20, x10, lsl #3    // &b[0][j0]
    mov x15, x22                // k count
k:
    ld1 {v16.2d, v17.2d, v18.2d, v19.2d}, [x5], x23
    ldr d20, [x1], #8
    ldr d21, [x2], #8
    ldr d22, [x3], #8
    ldr d23, [x4], #8
    fmla v0.2d, v16.2d, v20.d[0]
    fmla v1.2d, v17.2d, v20.d[0]
    fmla v2.2d, v18.2d, v20.d[0]
    fmla v3.2d, v19.2d, v20.d[0]
    fmla v4.2d, v16.2d, v21.d[0]
    fmla v5.2d, v17.2d, v21.d[0]
    fmla v6.2d, v18.2d, v21.d[0]
    fmla v7.2d, v19.2d, v21.d[0]
    fmla v8.2d, v16.2d, v22.d[0]
    fmla v9.2d, v17.2d, v22.d[0]
    fmla v10.2d, v18.2d, v22.d[0]
    fmla v11.2d, v19.2d, v22.d[0]
    fmla v12.2d, v16.2d, v23.d[0]
    fmla v13.2d, v17.2d, v23.d[0]
    fmla v14.2d, v18.2d, v23.d[0]
    fmla v15.2d, v19.2d, v23.d[0]
    subs x15, x15, #1
    b.ne k
    add x12, x21, x12           // &c[i0][0]
    add x12, x12, x10, lsl #3   // &c[i0][j0]
    st1 {v0.2d, v1.2d, v2.2d, v3.2d}, [x12], x23
    st1 {v4.2d, v5.2d, v6.2d, v7.2d}, [x12], x23
    st1 {v8.2d, v9.2d, v10.2d, v11.2d}, [x12], x23
    st1 {v12.2d, v13.2d, v14.2d, v15.2d}, [x12]
    add x10, x10, #8
    cmp x10, x22
    b.lt jblk
    add x9, x9, #4
    cmp x9, x22
    b.lt iblk
    movi v0.2d, #0              // sum, two lanes, then the halves
    mov x12, x21
    lsr x9, x14, #1
sum:
    ldr q1, [x12], #16
    fadd v0.2d, v0.2d, v1.2d
    subs x9, x9, #1
    b.ne sum
    faddp d0, v0.2d
    fcvtzs x0, d0
    str x0, [sp]                // printf's variadic argument goes on the stack
    mov x1, x0                  // (in x1 on Linux)
    adrp x0, fmt@PAGE
    add x0, x0, fmt@PAGEOFF
    bl _printf
    mov w0, #0
    ldp d8, d9, [sp, #64]
    ldp d10, d11, [sp, #80]
    ldp d12, d13, [sp, #96]
    ldp d14, d15, [sp, #112]
    ldr x23, [sp, #48]
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x29, x30, [sp, #128]
    add sp, sp, #144
    ret
