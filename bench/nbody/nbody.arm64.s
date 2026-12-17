// n-body, 5 bodies, 5M steps, scalar, bodies in memory, AArch64 (Apple arm64, Mach-O)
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
step:
    mov x10, x8                 // a
iloop:
    add x11, x10, #56           // b
    cmp x11, x14
    b.hs iend
jloop:
    ldp d0, d1, [x10]
    ldr d2, [x10, #16]
    ldp d3, d4, [x11]
    ldr d5, [x11, #16]
    fsub d0, d0, d3             // dx
    fsub d1, d1, d4             // dy
    fsub d2, d2, d5             // dz
    fmul d3, d0, d0
    fmul d4, d1, d1
    fadd d3, d3, d4
    fmul d4, d2, d2
    fadd d3, d3, d4             // d2
    fsqrt d4, d3
    fmul d4, d3, d4
    fdiv d4, d25, d4            // mag
    ldr d5, [x11, #48]
    fmul d5, d5, d4             // mb
    ldr d6, [x10, #48]
    fmul d6, d6, d4             // ma
    ldp d16, d17, [x10, #24]
    ldr d18, [x10, #40]
    fmul d7, d0, d5
    fsub d16, d16, d7
    fmul d7, d1, d5
    fsub d17, d17, d7
    fmul d7, d2, d5
    fsub d18, d18, d7
    stp d16, d17, [x10, #24]
    str d18, [x10, #40]
    ldp d16, d17, [x11, #24]
    ldr d18, [x11, #40]
    fmul d7, d0, d6
    fadd d16, d16, d7
    fmul d7, d1, d6
    fadd d17, d17, d7
    fmul d7, d2, d6
    fadd d18, d18, d7
    stp d16, d17, [x11, #24]
    str d18, [x11, #40]
    add x11, x11, #56
    cmp x11, x14
    b.lo jloop
iend:
    add x10, x10, #56
    cmp x10, x14
    b.lo iloop
    mov x10, x8
ploop:                          // x += dt * vx, ...
    ldp d0, d1, [x10]
    ldr d2, [x10, #16]
    ldp d3, d4, [x10, #24]
    ldr d5, [x10, #40]
    fmul d3, d25, d3
    fadd d0, d0, d3
    fmul d4, d25, d4
    fadd d1, d1, d4
    fmul d5, d25, d5
    fadd d2, d2, d5
    stp d0, d1, [x10]
    str d2, [x10, #16]
    add x10, x10, #56
    cmp x10, x14
    b.lo ploop
    subs w9, w9, #1
    b.ne step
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
