; inner loop uses baseline SSE2 (2 doubles at a time, unrolled by 4)
default rel
extern printf, calloc
global main
section .rodata
fmt: db "%lld", 10, 0
N equ 800
section .text
main:
    push rbx
    push r12
    push r13
    push r14
    push r15
    mov edi, N * N
    mov esi, 8
    call calloc wrt ..plt
    mov r12, rax            ; a
    mov edi, N * N
    mov esi, 8
    call calloc wrt ..plt
    mov r13, rax            ; b
    mov edi, N * N
    mov esi, 8
    call calloc wrt ..plt
    mov r14, rax            ; c
    xor ecx, ecx
.init:
    mov eax, ecx
    xor edx, edx
    mov esi, 7
    div esi
    cvtsi2sd xmm0, edx
    movsd [r12 + rcx * 8], xmm0
    mov eax, ecx
    xor edx, edx
    mov esi, 5
    div esi
    cvtsi2sd xmm0, edx
    movsd [r13 + rcx * 8], xmm0
    inc ecx
    cmp ecx, N * N
    jl .init
    mov rdi, r14            ; row of c
    mov rsi, r12            ; walks a
    mov r8d, N
.i:
    mov rdx, r13            ; row of b
    mov r9d, N
.k:
    movsd xmm0, [rsi]
    unpcklpd xmm0, xmm0
    xor ecx, ecx
.j:
    movupd xmm1, [rdx + rcx * 8]
    movupd xmm2, [rdx + rcx * 8 + 16]
    movupd xmm3, [rdx + rcx * 8 + 32]
    movupd xmm4, [rdx + rcx * 8 + 48]
    mulpd xmm1, xmm0
    mulpd xmm2, xmm0
    mulpd xmm3, xmm0
    mulpd xmm4, xmm0
    movupd xmm5, [rdi + rcx * 8]
    movupd xmm6, [rdi + rcx * 8 + 16]
    movupd xmm7, [rdi + rcx * 8 + 32]
    movupd xmm8, [rdi + rcx * 8 + 48]
    addpd xmm1, xmm5
    addpd xmm2, xmm6
    addpd xmm3, xmm7
    addpd xmm4, xmm8
    movupd [rdi + rcx * 8], xmm1
    movupd [rdi + rcx * 8 + 16], xmm2
    movupd [rdi + rcx * 8 + 32], xmm3
    movupd [rdi + rcx * 8 + 48], xmm4
    add ecx, 8
    cmp ecx, N
    jl .j
    add rsi, 8
    add rdx, N * 8
    dec r9d
    jnz .k
    add rdi, N * 8
    dec r8d
    jnz .i
    xorpd xmm0, xmm0
    xor ecx, ecx
.sum:
    addsd xmm0, [r14 + rcx * 8]
    inc ecx
    cmp ecx, N * N
    jl .sum
    cvttsd2si rsi, xmm0
    lea rdi, [fmt]
    xor eax, eax
    call printf wrt ..plt
    xor eax, eax
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    ret
section .note.GNU-stack noalloc noexec nowrite progbits
