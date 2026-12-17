; x,y are handled as a pair in one SSE2 register, z as a scalar
default rel
extern printf
global main
section .data
align 16
bodies:                     ; x y z pad vx vy vz m  (64 bytes each)
    dq 0.0, 0.0, 0.0, 0.0, -0.0003876634071992132, -0.0032753590371765707, 2.3935734080003e-05, 39.47841760435743
    dq 4.841431442464721, -1.1603200440274284, -0.10362204447112311, 0.0, 0.606326392995832, 2.81198684491626, -0.02521836165988763, 0.03769367487038949
    dq 8.34336671824458, 4.124798564124305, -0.4035234171143214, 0.0, -1.0107743461771466, 1.8256623712304119, 0.008415761376584154, 0.011286326131968767
    dq 12.894369562139131, -15.111151401698631, -0.22330757889265573, 0.0, 1.0827910064415354, 0.8687130181696082, -0.010832637401363636, 0.0017237240570597112
    dq 15.379697114850917, -25.919314609987964, 0.17925877295037118, 0.0, 0.979090732243898, 0.5946989986476762, -0.034755955504078104, 0.0020336868699246304
bodies_end:
section .rodata
align 16
dt:   dq 0.01, 0.01
half: dq 0.5
e9:   dq 1000000000.0
fmt:  db "%lld", 10, 0
section .text
main:
    push rbx
    lea r8, [bodies]
    lea r9, [bodies_end]
    movapd xmm15, [dt]
    mov ebx, 5000000
.step:
    mov rdi, r8             ; a
.i:
    movapd xmm10, [rdi]     ; a.x a.y
    movsd  xmm11, [rdi + 16]
    movapd xmm12, [rdi + 32]
    movsd  xmm13, [rdi + 48]
    movsd  xmm14, [rdi + 56]
    lea rsi, [rdi + 64]     ; b
    cmp rsi, r9
    jae .i_end
.j:
    movapd xmm0, xmm10
    subpd  xmm0, [rsi]      ; dx dy
    movapd xmm1, xmm11
    subsd  xmm1, [rsi + 16] ; dz
    movapd xmm2, xmm0
    mulpd  xmm2, xmm2
    movapd xmm3, xmm2
    unpckhpd xmm3, xmm3
    addsd  xmm2, xmm3
    movapd xmm4, xmm1
    mulsd  xmm4, xmm4
    addsd  xmm2, xmm4       ; d2
    sqrtsd xmm3, xmm2
    mulsd  xmm3, xmm2
    movapd xmm5, xmm15
    divsd  xmm5, xmm3       ; mag
    movsd  xmm6, [rsi + 56]
    mulsd  xmm6, xmm5       ; mb
    mulsd  xmm5, xmm14      ; ma
    movapd xmm7, xmm1
    mulsd  xmm7, xmm6
    subsd  xmm13, xmm7
    mulsd  xmm1, xmm5
    addsd  xmm1, [rsi + 48]
    movsd  [rsi + 48], xmm1
    unpcklpd xmm6, xmm6
    unpcklpd xmm5, xmm5
    mulpd  xmm6, xmm0
    subpd  xmm12, xmm6
    mulpd  xmm0, xmm5
    addpd  xmm0, [rsi + 32]
    movapd [rsi + 32], xmm0
    add rsi, 64
    cmp rsi, r9
    jb .j
.i_end:
    movapd [rdi + 32], xmm12
    movsd  [rdi + 48], xmm13
    mulpd  xmm12, xmm15     ; a.velocity is final here
    mulsd  xmm13, xmm15
    addpd  xmm12, xmm10
    addsd  xmm13, xmm11
    movapd [rdi], xmm12
    movsd  [rdi + 16], xmm13
    add rdi, 64
    cmp rdi, r9
    jb .i
    dec ebx
    jnz .step
    ; energy
    xorpd xmm9, xmm9
    mov rdi, r8
.ei:
    movapd xmm0, [rdi + 32]
    mulpd  xmm0, xmm0
    movapd xmm1, xmm0
    unpckhpd xmm1, xmm1
    addsd  xmm0, xmm1
    movsd  xmm1, [rdi + 48]
    mulsd  xmm1, xmm1
    addsd  xmm0, xmm1
    movsd  xmm2, [half]
    mulsd  xmm2, [rdi + 56]
    mulsd  xmm0, xmm2
    addsd  xmm9, xmm0
    lea rsi, [rdi + 64]
.ej:
    cmp rsi, r9
    jae .ei_end
    movapd xmm0, [rdi]
    subpd  xmm0, [rsi]
    mulpd  xmm0, xmm0
    movapd xmm1, xmm0
    unpckhpd xmm1, xmm1
    addsd  xmm0, xmm1
    movsd  xmm1, [rdi + 16]
    subsd  xmm1, [rsi + 16]
    mulsd  xmm1, xmm1
    addsd  xmm0, xmm1
    sqrtsd xmm0, xmm0
    movsd  xmm1, [rdi + 56]
    mulsd  xmm1, [rsi + 56]
    divsd  xmm1, xmm0
    subsd  xmm9, xmm1
    add rsi, 64
    jmp .ej
.ei_end:
    add rdi, 64
    cmp rdi, r9
    jb .ei
    mulsd xmm9, [e9]
    cvttsd2si rsi, xmm9
    lea rdi, [fmt]
    xor eax, eax
    call printf wrt ..plt
    xor eax, eax
    pop rbx
    ret
section .note.GNU-stack noalloc noexec nowrite progbits
