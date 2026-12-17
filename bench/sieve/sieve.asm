default rel
extern printf, calloc
global main
section .rodata
fmt: db "%lld", 10, 0
N equ 50000000
section .text
main:
    push rbx
    mov edi, N + 1
    mov esi, 1
    call calloc wrt ..plt
    mov rbx, rax            ; flags
    xor esi, esi            ; count
    mov ecx, 2              ; i
.outer:
    cmp byte [rbx + rcx], 0
    jne .next
    inc rsi
    mov rdx, rcx
    imul rdx, rcx           ; j = i * i
    cmp rdx, N
    jg .next
.inner:
    mov byte [rbx + rdx], 1
    add rdx, rcx
    cmp rdx, N
    jle .inner
.next:
    inc rcx
    cmp rcx, N
    jle .outer
    lea rdi, [fmt]
    xor eax, eax
    call printf wrt ..plt
    xor eax, eax
    pop rbx
    ret
section .note.GNU-stack noalloc noexec nowrite progbits
