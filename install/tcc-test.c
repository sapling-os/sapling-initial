int result;

int
add (int a, int b)
{
	return a + b;
}

void
_start (void)
{
	result = add (40, 2) - 42;
	asm ("movl result, %ebx");
	asm ("movl $1, %eax");
	asm ("int $0x80");
}
