.text
.globl _start
_start:
    mov (%rsp), %rdi
    lea 8(%rsp), %rsi
    and $-16, %rsp
    call main
    mov %eax, %edi
    call exit

.globl exit
exit:
    mov $60, %eax
    syscall
1:
    jmp 1b

.globl read
read:
    mov $0, %eax
    syscall
    ret

.globl write
write:
    mov $1, %eax
    syscall
    ret

.globl open
open:
    mov $2, %eax
    syscall
    ret

.globl close
close:
    mov $3, %eax
    syscall
    ret

.globl lseek
lseek:
    mov $8, %eax
    syscall
    ret

.globl access
access:
    mov $21, %eax
    syscall
    ret

.globl _getcwd
_getcwd:
    mov $79, %eax
    syscall
    ret

.globl mkdir
mkdir:
    mov $83, %eax
    syscall
    ret

.globl unlink
unlink:
    mov $87, %eax
    syscall
    ret

.globl chmod
chmod:
    mov $90, %eax
    syscall
    ret
