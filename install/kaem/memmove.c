typedef unsigned long size_t;

void *memmove(void *dst, const void *src, size_t n) {
    unsigned char *d = (unsigned char *)dst;
    const unsigned char *s = (const unsigned char *)src;
    if (d < s) {
        size_t i;
        for (i = 0; i < n; i++)
            d[i] = s[i];
    } else {
        size_t i;
        for (i = n; i > 0; i--)
            d[i - 1] = s[i - 1];
    }
    return dst;
}
