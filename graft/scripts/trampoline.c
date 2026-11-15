#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#ifndef PRIMARY_INTERP
#error "PRIMARY_INTERP must be defined."
#endif

#ifndef HAS_ARGV0
#define HAS_ARGV0 0
#endif

int main(int argc, char **argv) {
    const char *base = strrchr(argv[0], '/');
    base = base ? base + 1 : argv[0];
    if (strcmp(base, "sh") == 0) {
        base = "bash";
    }

    char target[256];
    snprintf(target, sizeof(target), "/host/libexec/%s", base);

    char **new_argv = calloc((size_t)argc + 6, sizeof(char *));
    if (!new_argv) return 127;

    int idx = 0;
    new_argv[idx++] = PRIMARY_INTERP;
    new_argv[idx++] = "--library-path";
    new_argv[idx++] = "/host/lib";
    if (HAS_ARGV0) {
        new_argv[idx++] = "--argv0";
        new_argv[idx++] = argv[0];
    }
    new_argv[idx++] = target;
    for (int i = 1; i < argc; i++) {
        new_argv[idx++] = argv[i];
    }
    new_argv[idx] = NULL;

    execv(PRIMARY_INTERP, new_argv);
    perror("execv");
    return 127;
}
