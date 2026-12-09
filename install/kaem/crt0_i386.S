.text
.globl _start
_start:
    xorl %ebp, %ebp
    popl %eax
    movl %esp, %ebx
    leal 4(%ebx,%eax,4), %ecx
    pushl %ecx
    pushl %ebx
    pushl %eax
    call main
    addl $12, %esp
    pushl %eax
    call exit
1:
    jmp 1b

.globl exit
exit:
    movl 4(%esp), %ebx
    movl $1, %eax
    int $0x80
1:
    jmp 1b

.globl read
read:
    pushl %ebx
    movl 8(%esp), %ebx
    movl 12(%esp), %ecx
    movl 16(%esp), %edx
    movl $3, %eax
    int $0x80
    popl %ebx
    ret

.globl write
write:
    pushl %ebx
    movl 8(%esp), %ebx
    movl 12(%esp), %ecx
    movl 16(%esp), %edx
    movl $4, %eax
    int $0x80
    popl %ebx
    ret

.globl open
open:
    pushl %ebx
    movl 8(%esp), %ebx
    movl 12(%esp), %ecx
    movl 16(%esp), %edx
    movl $5, %eax
    int $0x80
    popl %ebx
    ret

.globl close
close:
    pushl %ebx
    movl 8(%esp), %ebx
    movl $6, %eax
    int $0x80
    popl %ebx
    ret

.globl lseek
lseek:
    pushl %ebx
    movl 8(%esp), %ebx
    movl 12(%esp), %ecx
    movl 16(%esp), %edx
    movl $19, %eax
    int $0x80
    popl %ebx
    ret

.globl access
access:
    pushl %ebx
    movl 8(%esp), %ebx
    movl 12(%esp), %ecx
    movl $33, %eax
    int $0x80
    popl %ebx
    ret

.globl _getcwd
_getcwd:
    pushl %ebx
    movl 8(%esp), %ebx
    movl 12(%esp), %ecx
    movl $183, %eax
    int $0x80
    popl %ebx
    ret

.globl mkdir
mkdir:
    pushl %ebx
    movl 8(%esp), %ebx
    movl 12(%esp), %ecx
    movl $39, %eax
    int $0x80
    popl %ebx
    ret

.globl unlink
unlink:
    pushl %ebx
    movl 8(%esp), %ebx
    movl $10, %eax
    int $0x80
    popl %ebx
    ret

.globl chmod
chmod:
    pushl %ebx
    movl 8(%esp), %ebx
    movl 12(%esp), %ecx
    movl $15, %eax
    int $0x80
    popl %ebx
    ret
