#define DUMMY(x) const char x = 0xcc;

typedef int Wtype;
typedef unsigned int UWtype;
typedef unsigned int USItype;
typedef long long DWtype;
typedef unsigned long long UDWtype;

struct DWstruct {
	Wtype low, high;
};

typedef union
{
	struct DWstruct s;
	DWtype ll;
}	DWunion;

int abs(int a)
{
	if (a < 0)
		return -a;
	else
		return a;
}

long long __sardi3(long long a, int b)
{
#ifdef __TINYC__
	DWunion u;
	u.ll = a;
	if (b >= 32) {
		u.s.low = u.s.high >> (b - 32);
		u.s.high = u.s.high >> 31;
	} else if (b != 0) {
		u.s.low = ((unsigned)u.s.low >> b) | (u.s.high << (32 - b));
		u.s.high = u.s.high >> b;
    	}
    	return u.ll;
#else
    	return a >> b;
#endif
}

long long __shldi3(long long a, int b)
{
#ifdef __TINYC__
    	DWunion u;
    	u.ll = a;
    	if (b >= 32) {
        	u.s.high = (unsigned)u.s.low << (b - 32);
        	u.s.low = 0;
    	} else if (b != 0) {
        	u.s.high = ((unsigned)u.s.high << b) | (u.s.low >> (32 - b));
        	u.s.low = (unsigned)u.s.low << b;
    	}
    	return u.ll;
#else
    	return a << b;
#endif
}

long long __ashrdi3(long long a, int b)
{
    	return __sardi3(a, b);
}

long long __ashldi3(long long a, int b)
{
    	return __shldi3(a, b);
}

long long __lshrdi3(unsigned long long a, int b)
{
#ifdef __TINYC__
	DWunion u;
    	u.ll = a;
    	if (b >= 32) {
        	u.s.low = u.s.high >> (b - 32);
        	u.s.high = 0;
    	} else if (b != 0) {
        	u.s.low = ((unsigned)u.s.low >> b) | (u.s.high << (32 - b));
        	u.s.high = (unsigned)u.s.high >> b;
    	}
    	return u.ll;
#else
    	return a >> b;
#endif
}

void *__builtin_return_address(int a)
{
    	return 0;
}

DUMMY(__skb_cb_too_small_for_tcp)
DUMMY(cookie_v4_init_sequence)
DUMMY(save_i387_soft)
DUMMY(restore_i387_soft)
DUMMY(__this_fixmap_does_not_exist)
DUMMY(__bad_udelay)
DUMMY(__bad_ndelay)
DUMMY(__get_user_bad)
DUMMY(__put_user_bad)
DUMMY(__buggy_fxsr_alignment)
DUMMY(__get_user_X)
