#ifndef PE_COMPAT_H
#define PE_COMPAT_H

#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static inline int dup(int fd) { return fd; }
static inline char *_getcwd(char *buf, size_t size) { return getcwd(buf, size); }

static inline double ldexp(double x, int exp) {
    while (exp > 0) { x = x * 2; exp--; }
    while (exp < 0) { x = x / 2; exp++; }
    return x;
}

static inline char *strerror(int errnum) {
    (void)errnum;
    return "error";
}

static inline int strcasecmp(const char *a, const char *b) {
    while (*a && *b) {
        int ca = (*a >= 'A' && *a <= 'Z') ? *a + 32 : *a;
        int cb = (*b >= 'A' && *b <= 'Z') ? *b + 32 : *b;
        if (ca != cb) return ca - cb;
        a++; b++;
    }
    return (unsigned char)*a - (unsigned char)*b;
}

static inline int strncasecmp(const char *a, const char *b, size_t n) {
    size_t i;
    for (i = 0; i < n; i++) {
        int ca = (a[i] >= 'A' && a[i] <= 'Z') ? a[i] + 32 : a[i];
        int cb = (b[i] >= 'A' && b[i] <= 'Z') ? b[i] + 32 : b[i];
        if (ca != cb || !a[i]) return ca - cb;
    }
    return 0;
}

static inline char *fgets(char *s, int size, FILE *stream) {
    int i = 0;
    if (size <= 0) return NULL;
    while (i < size - 1) {
        int c = fgetc(stream);
        if (c == EOF) break;
        s[i++] = (char)c;
        if (c == '\n') break;
    }
    if (i == 0) return NULL;
    s[i] = '\0';
    return s;
}

#endif
