default rel
extern printf
global main
section .rodata
fmt: db "%lld", 10, 0
section .text
main:
    sub rsp, 8
    xor r8d, r8d            ; best
    xor esi, esi            ; best_n
    mov ecx, 1              ; i
.outer:
    mov rax, rcx            ; n
    xor edx, edx            ; steps
    cmp rax, 1
    je .done
.step:
    lea r9, [rax + rax * 2 + 1]
    mov r10, rax
    sar r10, 1
    test al, 1
    mov rax, r10
    cmovnz rax, r9
    inc rdx
    cmp rax, 1
    jne .step
.done:
    cmp rdx, r8
    jle .next
    mov r8, rdx
    mov rsi, rcx
.next:
    inc rcx
    cmp rcx, 5000000
    jl .outer
    lea rdi, [fmt]
    xor eax, eax
    call printf wrt ..plt
    xor eax, eax
    add rsp, 8
    ret
section .note.GNU-stack noalloc noexec nowrite progbits
