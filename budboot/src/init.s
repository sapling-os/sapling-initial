.code32
.globl _start
_start:
    movl $4, %eax
    movl $1, %ebx
    movl $msg, %ecx
    movl $msg_len, %edx
    int  $0x80

hang:
    movl $29, %eax
    int  $0x80
    jmp  hang

msg:
    .ascii "BOGOS BINTED OR SMTH\n"
    msg_len = . - msg
