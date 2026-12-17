// n-body, 5 bodies, 5M steps, AArch64 (Apple arm64), optimised: all 5 bodies stay in 25 registers
// for the whole run (x,y and vx,vy as NEON pairs), the step is fully unrolled, and memory is touched only
// before and after. Floating-point operations are the same, in the same order, as in C and Rust.
// one pair of bodies: x,y in one NEON register, z, vz and m as scalars; same operations and order as C, no FMA
.macro PAIR pa, va, za, wa, ma, pb, vb, zb, wb, mb
    fsub v26.2d, v\pa\().2d, v\pb\().2d   // dx dy
    fsub d27, d\za, d\zb                    // dz
    fmul v28.2d, v26.2d, v26.2d
    faddp d28, v28.2d                       // dx*dx + dy*dy
    fmul d29, d27, d27
    fadd d28, d28, d29                      // d2
    fsqrt d29, d28
    fmul d29, d28, d29
    fdiv d29, d25, d29                      // mag
    fmul d30, d\mb, d29                     // mb
    fmul d29, d\ma, d29                     // ma
    fmul v31.2d, v26.2d, v30.d[0]
    fsub v\va\().2d, v\va\().2d, v31.2d
    fmul d31, d27, d30
    fsub d\wa, d\wa, d31
    fmul v31.2d, v26.2d, v29.d[0]
    fadd v\vb\().2d, v\vb\().2d, v31.2d
    fmul d31, d27, d29
    fadd d\wb, d\wb, d31
.endm
.macro MOVE p, v, z, w
    fmul v26.2d, v\v\().2d, v25.d[0]
    fadd v\p\().2d, v\p\().2d, v26.2d
    fmul d27, d25, d\w
    fadd d\z, d\z, d27
.endm
    .section __DATA,__data
    .p2align 4
bodies:                         // x y z vx vy vz m, 56 bytes each, as the C struct
    .double 0.0, 0.0, 0.0, -0.0003876634071992132, -0.0032753590371765707, 2.3935734080003e-05, 39.47841760435743
    .double 4.841431442464721, -1.1603200440274284, -0.10362204447112311, 0.606326392995832, 2.81198684491626, -0.02521836165988763, 0.03769367487038949
    .double 8.34336671824458, 4.124798564124305, -0.4035234171143214, -1.0107743461771466, 1.8256623712304119, 0.008415761376584154, 0.011286326131968767
    .double 12.894369562139131, -15.111151401698631, -0.22330757889265573, 1.0827910064415354, 0.8687130181696082, -0.010832637401363636, 0.0017237240570597112
    .double 15.379697114850917, -25.919314609987964, 0.17925877295037118, 0.979090732243898, 0.5946989986476762, -0.034755955504078104, 0.0020336868699246304
    .section __TEXT,__cstring
fmt: .asciz "%lld\n"
    .section __TEXT,__literal8,8byte_literals
    .p2align 3
dtc: .double 0.01
e9c: .double 1000000000.0
    .text
    .globl _main
    .p2align 2
_main:
    sub sp, sp, #96             // [sp]: printf argument; then saved registers
    stp x29, x30, [sp, #80]
    add x29, sp, #80
    stp d8, d9, [sp, #16]       // v8-v15 are callee-saved (low halves)
    stp d10, d11, [sp, #32]
    stp d12, d13, [sp, #48]
    stp d14, d15, [sp, #64]
    adrp x8, bodies@PAGE
    add x8, x8, bodies@PAGEOFF
    add x14, x8, #280           // end of bodies
    adrp x9, dtc@PAGE
    ldr d25, [x9, dtc@PAGEOFF]  // dt
    movz w9, #0x4B40            // steps = 5000000 = 0x4C4B40
    movk w9, #0x4C, lsl #16
                                // body k: x,y in v(k), vx,vy in v(5+k), z d(10+k), vz d(15+k), m d(20+k)
    ldur q0, [x8, #0]
    ldr d10, [x8, #16]
    ldur q5, [x8, #24]
    ldr d15, [x8, #40]
    ldr d20, [x8, #48]
    ldur q1, [x8, #56]
    ldr d11, [x8, #72]
    ldur q6, [x8, #80]
    ldr d16, [x8, #96]
    ldr d21, [x8, #104]
    ldur q2, [x8, #112]
    ldr d12, [x8, #128]
    ldur q7, [x8, #136]
    ldr d17, [x8, #152]
    ldr d22, [x8, #160]
    ldur q3, [x8, #168]
    ldr d13, [x8, #184]
    ldur q8, [x8, #192]
    ldr d18, [x8, #208]
    ldr d23, [x8, #216]
    ldur q4, [x8, #224]
    ldr d14, [x8, #240]
    ldur q9, [x8, #248]
    ldr d19, [x8, #264]
    ldr d24, [x8, #272]
    .p2align 4
step:
    PAIR 0, 5, 10, 15, 20, 1, 6, 11, 16, 21
    PAIR 0, 5, 10, 15, 20, 2, 7, 12, 17, 22
    PAIR 0, 5, 10, 15, 20, 3, 8, 13, 18, 23
    PAIR 0, 5, 10, 15, 20, 4, 9, 14, 19, 24
    PAIR 1, 6, 11, 16, 21, 2, 7, 12, 17, 22
    PAIR 1, 6, 11, 16, 21, 3, 8, 13, 18, 23
    PAIR 1, 6, 11, 16, 21, 4, 9, 14, 19, 24
    PAIR 2, 7, 12, 17, 22, 3, 8, 13, 18, 23
    PAIR 2, 7, 12, 17, 22, 4, 9, 14, 19, 24
    PAIR 3, 8, 13, 18, 23, 4, 9, 14, 19, 24
    MOVE 0, 5, 10, 15
    MOVE 1, 6, 11, 16
    MOVE 2, 7, 12, 17
    MOVE 3, 8, 13, 18
    MOVE 4, 9, 14, 19
    subs w9, w9, #1
    b.ne step
    stur q0, [x8, #0]
    str d10, [x8, #16]
    stur q5, [x8, #24]
    str d15, [x8, #40]
    stur q1, [x8, #56]
    str d11, [x8, #72]
    stur q6, [x8, #80]
    str d16, [x8, #96]
    stur q2, [x8, #112]
    str d12, [x8, #128]
    stur q7, [x8, #136]
    str d17, [x8, #152]
    stur q3, [x8, #168]
    str d13, [x8, #184]
    stur q8, [x8, #192]
    str d18, [x8, #208]
    stur q4, [x8, #224]
    str d14, [x8, #240]
    stur q9, [x8, #248]
    str d19, [x8, #264]
                                // energy, in the order of the C version
    movi d0, #0                 // e
    fmov d30, #0.5
    mov x10, x8
eloop:
    ldr d6, [x10, #48]          // a.m
    ldp d3, d4, [x10, #24]
    ldr d5, [x10, #40]
    fmul d3, d3, d3
    fmul d4, d4, d4
    fadd d3, d3, d4
    fmul d5, d5, d5
    fadd d3, d3, d5
    fmul d7, d30, d6
    fmul d7, d7, d3
    fadd d0, d0, d7             // e += 0.5 * m * v^2
    add x11, x10, #56
ejloop:
    cmp x11, x14
    b.hs eiend
    ldp d1, d2, [x10]
    ldr d3, [x10, #16]
    ldp d4, d5, [x11]
    ldr d7, [x11, #16]
    fsub d1, d1, d4
    fsub d2, d2, d5
    fsub d3, d3, d7
    fmul d1, d1, d1
    fmul d2, d2, d2
    fadd d1, d1, d2
    fmul d3, d3, d3
    fadd d1, d1, d3
    fsqrt d1, d1
    ldr d4, [x11, #48]
    fmul d4, d6, d4
    fdiv d4, d4, d1
    fsub d0, d0, d4             // e -= a.m * b.m / distance
    add x11, x11, #56
    b ejloop
eiend:
    add x10, x10, #56
    cmp x10, x14
    b.lo eloop
    adrp x9, e9c@PAGE
    ldr d1, [x9, e9c@PAGEOFF]
    fmul d0, d0, d1
    fcvtzs x0, d0
    str x0, [sp]                // printf's variadic argument goes on the stack
    mov x1, x0                  // (in x1 on Linux)
    adrp x0, fmt@PAGE
    add x0, x0, fmt@PAGEOFF
    bl _printf
    mov w0, #0
    ldp d8, d9, [sp, #16]
    ldp d10, d11, [sp, #32]
    ldp d12, d13, [sp, #48]
    ldp d14, d15, [sp, #64]
    ldp x29, x30, [sp, #80]
    add sp, sp, #96
    ret
