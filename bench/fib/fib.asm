default rel
extern printf
global main
section .rodata
fmt: db "%lld", 10, 0
section .text
fib:                        ; rdi = n -> rax
    cmp rdi, 2
    jl .base
    push rbx
    push r12
    sub rsp, 8
    lea rbx, [rdi - 2]
    dec rdi
    call fib
    mov r12, rax
    mov rdi, rbx
    call fib
    add rax, r12
    add rsp, 8
    pop r12
    pop rbx
    ret
.base:
    mov rax, rdi
    ret
main:
    sub rsp, 8
    mov edi, 42
    call fib
    lea rdi, [fmt]
    mov rsi, rax
    xor eax, eax
    call printf wrt ..plt
    xor eax, eax
    add rsp, 8
    ret
section .note.GNU-stack noalloc noexec nowrite progbits
