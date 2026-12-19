#define SYS_exit        1
#define SYS_fork        2
#define SYS_read        3
#define SYS_write       4
#define SYS_open        5
#define SYS_close       6
#define SYS_waitpid     7
#define SYS_unlink      10
#define SYS_execve      11
#define SYS_chdir       12
#define SYS_mknod       14
#define SYS_chmod       15
#define SYS_getpid      20
#define SYS_mount       21
#define SYS_pause       29
#define SYS_access      33
#define SYS_sync        36
#define SYS_kill        37
#define SYS_rename      38
#define SYS_mkdir       39
#define SYS_rmdir       40
#define SYS_pipe        42
#define SYS_umount2     52
#define SYS_chroot      61
#define SYS_dup2        63
#define SYS_symlink     83
#define SYS_readlink    85
#define SYS_reboot      88
#define SYS_syslog      103
#define SYS_stat        106
#define SYS_lstat       107
#define SYS_uname       122
#define SYS_getcwd      183
#define SYS_getdents64  220

#define O_RDONLY        0
#define O_WRONLY        1
#define O_RDWR          2
#define O_CREAT         0100
#define O_TRUNC         01000
#define O_APPEND        02000
#define O_DIRECTORY     0200000

#define S_IFMT          0170000
#define S_IFLNK         0120000
#define S_IFREG         0100000
#define S_IFBLK         0060000
#define S_IFDIR         0040000
#define S_IFCHR         0020000

#define S_ISDIR(m)      (((m) & S_IFMT) == S_IFDIR)
#define S_ISLNK(m)      (((m) & S_IFMT) == S_IFLNK)
#define S_ISREG(m)      (((m) & S_IFMT) == S_IFREG)

#define WNOHANG         1
#define X_OK            1
#define EEXIST          17
#define EXDEV           18

#define LINUX_REBOOT_MAGIC1         0xfee1dead
#define LINUX_REBOOT_MAGIC2         0x28121969
#define LINUX_REBOOT_CMD_RESTART    0x01234567
#define LINUX_REBOOT_CMD_HALT       0xcdef0123
#define LINUX_REBOOT_CMD_POWER_OFF  0x4321fedc

#define SYSLOG_ACTION_READ_ALL      3

#define MAX_ARGS        64
#define MAX_ENV         64
#define MAX_ENV_LEN     256
#define PATH_MAX        512
#define LINE_MAX        2048
#define ARG_POOL_MAX    4096

void *memset(void *dst, int c, unsigned int n) {
    unsigned char *p = (unsigned char *)dst;
    while (n--) *p++ = (unsigned char)c;
    return dst;
}

void *memcpy(void *dst, const void *src, unsigned int n) {
    unsigned char *d = (unsigned char *)dst;
    const unsigned char *s = (const unsigned char *)src;
    while (n--) *d++ = *s++;
    return dst;
}

struct new_utsname {
    char sysname[65];
    char nodename[65];
    char release[65];
    char version[65];
    char machine[65];
    char domainname[65];
};

struct linux_dirent64 {
    unsigned long long d_ino;
    long long          d_off;
    unsigned short     d_reclen;
    unsigned char      d_type;
    char               d_name[];
};

/* Exact i386 Linux 2.4 struct stat */
struct linux_stat {
    unsigned short st_dev;
    unsigned short __pad1;
    unsigned long  st_ino;
    unsigned short st_mode;
    unsigned short st_nlink;
    unsigned short st_uid;
    unsigned short st_gid;
    unsigned short st_rdev;
    unsigned short __pad2;
    unsigned long  st_size;
    unsigned long  st_blksize;
    unsigned long  st_blocks;
    unsigned long  st_atime;
    unsigned long  __unused1;
    unsigned long  st_mtime;
    unsigned long  __unused2;
    unsigned long  st_ctime;
    unsigned long  __unused3;
    unsigned long  __unused4;
    unsigned long  __unused5;
};

int c_main(int argc, char **argv, char **envp);

__asm__(
    ".globl _start\n"
    "_start:\n"
    "    xor %ebp, %ebp\n"
    "    pop %esi\n"
    "    mov %esp, %ecx\n"
    "    lea 4(%ecx,%esi,4), %edx\n"
    "    and $-16, %esp\n"
    "    push %edx\n"
    "    push %ecx\n"
    "    push %esi\n"
    "    call c_main\n"
    "    mov %eax, %ebx\n"
    "    mov $1, %eax\n"
    "    int $0x80\n"
);



/* --- Syscall Wrappers --- */
static inline int syscall0(int num) {
    int ret;
    __asm__ volatile ("int $0x80" : "=a"(ret) : "a"(num) : "memory");
    return ret;
}

static inline int syscall1(int num, int a1) {
    int ret;
    __asm__ volatile ("int $0x80" : "=a"(ret) : "a"(num), "b"(a1) : "memory");
    return ret;
}

static inline int syscall2(int num, int a1, int a2) {
    int ret;
    __asm__ volatile ("int $0x80" : "=a"(ret) : "a"(num), "b"(a1), "c"(a2) : "memory");
    return ret;
}

static inline int syscall3(int num, int a1, int a2, int a3) {
    int ret;
    __asm__ volatile ("int $0x80" : "=a"(ret) : "a"(num), "b"(a1), "c"(a2), "d"(a3) : "memory");
    return ret;
}

static inline int syscall5(int num, int a1, int a2, int a3, int a4, int a5) {
    int ret;
    __asm__ volatile ("int $0x80"
        : "=a"(ret)
        : "a"(num), "b"(a1), "c"(a2), "d"(a3), "S"(a4), "D"(a5)
        : "memory");
    return ret;
}

/* --- String & Number Helpers --- */
static int str_len(const char *s) {
    int n = 0;
    while (s[n]) n++;
    return n;
}

static int str_eq(const char *a, const char *b) {
    while (*a && *b && *a == *b) { a++; b++; }
    return *a == *b;
}

static int str_starts_with(const char *s, const char *prefix) {
    while (*prefix) {
        if (*s++ != *prefix++) return 0;
    }
    return 1;
}

static const char *str_chr(const char *s, char c) {
    while (*s) {
        if (*s == c) return s;
        s++;
    }
    return (const char *)0;
}

static int is_alpha(char c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_';
}

static int is_alnum(char c) {
    return is_alpha(c) || (c >= '0' && c <= '9');
}

static int mem_eq(const unsigned char *a, const char *b, int n) {
    for (int i = 0; i < n; i++) {
        if (a[i] != (unsigned char)b[i]) return 0;
    }
    return 1;
}


/*
 * Returns:
 *   NULL      -> device not present / cannot be opened
 *   "vfat"    -> FAT12 / FAT16 / FAT32
 *   "ext2"    -> ext2 / ext3
 *   "ntfs"    -> NTFS
 *   "mbr"     -> partitioned whole disk (not a raw filesystem)
 *   "unknown" -> present, but unrecognized filesystem
 */
static const char *probe_dev(const char *path) {
    unsigned char buf[2048];
    int fd = syscall3(SYS_open, (int)path, O_RDONLY, 0);
    if (fd < 0) {
        return (const char *)0; /* Device not present (ENXIO/ENOENT/ENOMEDIUM) */
    }

    int n = syscall3(SYS_read, fd, (int)buf, sizeof(buf));
    syscall1(SYS_close, fd);
    if (n < 512) return "unknown";

    /* Check ext2/ext3 superblock at offset 1024 + 56 (magic 0xEF53) */
    if (n >= 1082 && buf[1080] == 0x53 && buf[1081] == 0xEF) {
        return "ext2";
    }

    /* Check NTFS OEM ID at offset 3 */
    if (mem_eq(buf + 3, "NTFS    ", 8)) {
        return "ntfs";
    }

    /* Check FAT32 (offset 82) and FAT12/16 (offset 54) */
    if (buf[510] == 0x55 && buf[511] == 0xAA) {
        if (mem_eq(buf + 82, "FAT32", 5) || mem_eq(buf + 54, "FAT", 3)) {
            return "vfat";
        }
        /* Has boot signature but no FAT string: likely a partitioned disk (MBR) */
        return "mbr";
    }

    return "unknown";
}

static const char *str_str(const char *hay, const char *needle) {
    int nlen = str_len(needle);
    if (nlen == 0) return hay;
    for (; *hay; hay++) {
        int i = 0;
        while (i < nlen && hay[i] == needle[i]) i++;
        if (i == nlen) return hay;
    }
    return (const char *)0;
}

static int is_numeric(const char *s) {
    if (!*s) return 0;
    while (*s) {
        if (*s < '0' || *s > '9') return 0;
        s++;
    }
    return 1;
}

static int parse_int(const char *s) {
    int neg = 0, val = 0;
    if (*s == '-') { neg = 1; s++; }
    while (*s >= '0' && *s <= '9') {
        val = val * 10 + (*s - '0');
        s++;
    }
    return neg ? -val : val;
}

static int parse_octal(const char *s) {
    int val = 0;
    while (*s >= '0' && *s <= '7') {
        val = (val << 3) | (*s - '0');
        s++;
    }
    return val;
}

static void int_to_str(int v, char *buf) {
    char tmp[16];
    int i = 0, pos = 0;
    unsigned int uv;
    if (v < 0) {
        buf[pos++] = '-';
        uv = (unsigned int)(-(v + 1)) + 1;
    } else {
        uv = (unsigned int)v;
    }
    if (uv == 0) {
        buf[pos++] = '0';
        buf[pos] = '\0';
        return;
    }
    while (uv > 0) { tmp[i++] = '0' + (uv % 10); uv /= 10; }
    while (i--) buf[pos++] = tmp[i];
    buf[pos] = '\0';
}

 /* --- Shell State: Environment & Script Positional Args --- */
 static char env_storage[MAX_ENV][MAX_ENV_LEN];
 static int  env_count = 0;
 
static const char *script_argv[MAX_ARGS];
static int         script_argc = 0; /* count of $1..$N (excludes $0) */
static int         last_status = 0;

static int is_valid_var_assign(const char *s) {
    if (!is_alpha(*s)) return 0;
    s++;
    while (*s && *s != '=') {
        if (!is_alnum(*s)) return 0;
        s++;
    }
    return *s == '=';
}


static void str_copy(char *dst, const char *src, int max) {
    int i = 0;
    while (i < max - 1 && src[i]) {
        dst[i] = src[i];
        i++;
    }
    dst[i] = '\0';
}

static void str_cat(char *dst, const char *src, int max) {
    int d = str_len(dst);
    int i = 0;
    while (d + i < max - 1 && src[i]) {
        dst[d + i] = src[i];
        i++;
    }
    dst[d + i] = '\0';
}

static const char *base_name(const char *path) {
    const char *last = path;
    while (*path) {
        if (*path == '/' && path[1] != '\0') last = path + 1;
        path++;
    }
    return last;
}

static void join_path(char *out, int max, const char *dir, const char *name) {
    str_copy(out, dir, max);
    int len = str_len(out);
    if (len > 0 && out[len - 1] != '/') str_cat(out, "/", max);
    str_cat(out, name, max);
}

static void print(const char *s) {
    syscall3(SYS_write, 1, (int)s, str_len(s));
}

static void print_uint(unsigned long v) {
    char tmp[16];
    int i = 0;
    if (v == 0) { print("0"); return; }
    while (v > 0) {
        tmp[i++] = '0' + (v % 10);
        v /= 10;
    }
    while (i--) syscall3(SYS_write, 1, (int)&tmp[i], 1);
}


static void print_int(int v) {
    char buf[16];
    int i = 0;
    if (v < 0) { print("-"); v = -v; }
    if (v == 0) { print("0"); return; }
    while (v > 0) { buf[i++] = '0' + (v % 10); v /= 10; }
    while (i--) { char c[2] = { buf[i], 0 }; print(c); }
}

static void print_pad(const char *s, int width) {
    int len = str_len(s);
    print(s);
    while (len++ < width) print(" ");
}

static void env_set(const char *kv) {
    const char *eq = str_chr(kv, '=');
    if (!eq) return;
    int klen = (int)(eq - kv);

    for (int i = 0; i < env_count; i++) {
        if (str_len(env_storage[i]) > klen && env_storage[i][klen] == '=') {
            int match = 1;
            for (int j = 0; j < klen; j++) {
                if (env_storage[i][j] != kv[j]) { match = 0; break; }
            }
            if (match) {
                str_copy(env_storage[i], kv, MAX_ENV_LEN);
                return;
            }
        }
    }
    if (env_count < MAX_ENV) {
        str_copy(env_storage[env_count++], kv, MAX_ENV_LEN);
    }
}

static const char *env_get(const char *key) {
    int klen = str_len(key);
    for (int i = 0; i < env_count; i++) {
        if (str_len(env_storage[i]) > klen && env_storage[i][klen] == '=') {
            int match = 1;
            for (int j = 0; j < klen; j++) {
                if (env_storage[i][j] != key[j]) { match = 0; break; }
            }
            if (match) return env_storage[i] + klen + 1;
        }
    }
    return (const char *)0;
}

static void env_unset(const char *key) {
    int klen = str_len(key);
    for (int i = 0; i < env_count; i++) {
        if (str_len(env_storage[i]) > klen && env_storage[i][klen] == '=') {
            int match = 1;
            for (int j = 0; j < klen; j++) {
                if (env_storage[i][j] != key[j]) { match = 0; break; }
            }
            if (match) {
                for (int k = i; k < env_count - 1; k++) {
                    str_copy(env_storage[k], env_storage[k + 1], MAX_ENV_LEN);
                }
                env_count--;
                return;
            }
        }
    }
}

static void init_env(char **parent_envp) {
    if (parent_envp) {
        for (int i = 0; parent_envp[i]; i++) {
            env_set(parent_envp[i]);
        }
    }
    if (!env_get("PATH")) {
        env_set("PATH=/root/bin:/mnt/esp/root/bin:/usr/local/bin:/bin:/sbin:/usr/bin:/usr/sbin");
    }
    if (!env_get("HOME")) env_set("HOME=/root");
    if (!env_get("TERM")) env_set("TERM=linux");
}

static void pool_append_str(char *pool, int *pos, int max, const char *s) {
    while (*s && *pos < max - 1) {
        pool[(*pos)++] = *s++;
    }
}

static void expand_dollar(const char **pp, char *pool, int *pos, int max) {
    const char *p = *pp;
    char numbuf[16];

    if (*p == '?') {
        int_to_str(last_status, numbuf);
        pool_append_str(pool, pos, max, numbuf);
        *pp = p + 1;
    } else if (*p == '#') {
        int_to_str(script_argc, numbuf);
        pool_append_str(pool, pos, max, numbuf);
        *pp = p + 1;
    } else if (*p == '$') {
        int_to_str(syscall0(SYS_getpid), numbuf);
        pool_append_str(pool, pos, max, numbuf);
        *pp = p + 1;
    } else if (*p >= '0' && *p <= '9') {
        int idx = *p - '0';
        if (idx <= script_argc && script_argv[idx]) {
            pool_append_str(pool, pos, max, script_argv[idx]);
        }
        *pp = p + 1;
    } else if (*p == '{') {
        p++;
        char name[128];
        int nlen = 0;
        while (*p && *p != '}' && nlen < (int)sizeof(name) - 1) name[nlen++] = *p++;
        name[nlen] = '\0';
        if (*p == '}') p++;
        *pp = p;

        if (nlen == 1 && name[0] >= '0' && name[0] <= '9') {
            int idx = name[0] - '0';
            if (idx <= script_argc && script_argv[idx]) {
                pool_append_str(pool, pos, max, script_argv[idx]);
            }
        } else {
            const char *val = env_get(name);
            if (val) pool_append_str(pool, pos, max, val);
        }
    } else if (is_alpha(*p)) {
        char name[128];
        int nlen = 0;
        while (is_alnum(*p) && nlen < (int)sizeof(name) - 1) name[nlen++] = *p++;
        name[nlen] = '\0';
        *pp = p;
        const char *val = env_get(name);
        if (val) pool_append_str(pool, pos, max, val);
    } else {
        if (*pos < max - 1) pool[(*pos)++] = '$';
    }
}

static int parse_args(const char *line, char **argv, char *was_quoted, char *pool, int pool_max) {
    int argc = 0;
    int pos = 0;
    const char *p = line;

    while (*p && argc < MAX_ARGS - 1) {
        while (*p == ' ' || *p == '\t') p++;
        if (!*p || *p == '#') break;

        argv[argc] = &pool[pos];
        was_quoted[argc] = 0;

        while (*p && *p != ' ' && *p != '\t') {
            if (*p == '\'') {
                was_quoted[argc] = 1;
                p++;
                while (*p && *p != '\'') {
                    if (pos < pool_max - 1) pool[pos++] = *p;
                    p++;
                }
                if (*p == '\'') p++;
            } else if (*p == '"') {
                was_quoted[argc] = 1;
                p++;
                while (*p && *p != '"') {
                    if (*p == '\\' && (p[1] == '"' || p[1] == '\\' || p[1] == '$')) {
                        p++;
                        if (pos < pool_max - 1) pool[pos++] = *p++;
                    } else if (*p == '$') {
                        p++;
                        expand_dollar(&p, pool, &pos, pool_max);
                    } else {
                        if (pos < pool_max - 1) pool[pos++] = *p;
                        p++;
                    }
                }
                if (*p == '"') p++;
            } else if (*p == '\\' && p[1]) {
                was_quoted[argc] = 1;
                p++;
                if (pos < pool_max - 1) pool[pos++] = *p++;
            } else if (*p == '$') {
                p++;
                expand_dollar(&p, pool, &pos, pool_max);
            } else {
                if (pos < pool_max - 1) pool[pos++] = *p;
                p++;
            }
        }
        if (pos < pool_max) pool[pos++] = '\0';
        argc++;
     }
     argv[argc] = (char *)0;
     return argc;
 }

static void reap_zombies(void) {
    while (syscall3(SYS_waitpid, -1, 0, WNOHANG) > 0) {}
}

/* --- Recursive File Operations --- */
static int rm_recursive(const char *path, int recursive, int force) {
    struct linux_stat st;
    if (syscall2(SYS_lstat, (int)path, (int)&st) < 0) {
        if (!force) { print("rm: cannot stat "); print(path); print("\n"); }
        return -1;
    }

    if (S_ISDIR(st.st_mode)) {
        if (!recursive) {
            print("rm: is a directory: "); print(path); print("\n");
            return -1;
        }
        int fd = syscall3(SYS_open, (int)path, O_RDONLY | O_DIRECTORY, 0);
        if (fd < 0) return -1;

        char buf[1024];
        int nread;
        while ((nread = syscall3(SYS_getdents64, fd, (int)buf, sizeof(buf))) > 0) {
            int bpos = 0;
            while (bpos < nread) {
                struct linux_dirent64 *d = (struct linux_dirent64 *)(buf + bpos);
                if (!str_eq(d->d_name, ".") && !str_eq(d->d_name, "..")) {
                    char child[PATH_MAX];
                    join_path(child, sizeof(child), path, d->d_name);
                    rm_recursive(child, 1, force);
                }
                bpos += d->d_reclen;
            }
        }
        syscall1(SYS_close, fd);
        return syscall1(SYS_rmdir, (int)path);
    }

    return syscall1(SYS_unlink, (int)path);
}

static int cp_file(const char *src, const char *dst, unsigned short mode) {
    int in = syscall3(SYS_open, (int)src, O_RDONLY, 0);
    if (in < 0) {
        print("cp: cannot open "); print(src); print("\n");
        return -1;
    }
    int out = syscall3(SYS_open, (int)dst, O_WRONLY | O_CREAT | O_TRUNC, mode & 0777);
    if (out < 0) {
        syscall1(SYS_close, in);
        print("cp: cannot create "); print(dst); print("\n");
        return -1;
    }

    static char copy_buf[4096];
    int n;
    while ((n = syscall3(SYS_read, in, (int)copy_buf, sizeof(copy_buf))) > 0) {
        int written = 0;
        while (written < n) {
            int w = syscall3(SYS_write, out, (int)(copy_buf + written), n - written);
            if (w <= 0) {
                syscall1(SYS_close, in);
                syscall1(SYS_close, out);
                return -1;
            }
            written += w;
        }
    }
    syscall1(SYS_close, in);
    syscall1(SYS_close, out);
    syscall2(SYS_chmod, (int)dst, mode & 0777);
    return 0;
}

static int cp_recursive(const char *src, const char *dst, int recursive) {
    struct linux_stat st;
    if (syscall2(SYS_lstat, (int)src, (int)&st) < 0) {
        print("cp: cannot stat "); print(src); print("\n");
        return -1;
    }

    if (S_ISLNK(st.st_mode)) {
        char target[PATH_MAX];
        int len = syscall3(SYS_readlink, (int)src, (int)target, sizeof(target) - 1);
        if (len < 0) return -1;
        target[len] = '\0';
        syscall1(SYS_unlink, (int)dst);
        return syscall2(SYS_symlink, (int)target, (int)dst);
    }

    if (S_ISDIR(st.st_mode)) {
        if (!recursive) {
            print("cp: omitting directory "); print(src); print("\n");
            return -1;
        }
        int r = syscall2(SYS_mkdir, (int)dst, st.st_mode & 0777);
        if (r < 0 && r != -EEXIST) {
            print("cp: cannot mkdir "); print(dst); print("\n");
            return -1;
        }
        int fd = syscall3(SYS_open, (int)src, O_RDONLY | O_DIRECTORY, 0);
        if (fd < 0) return -1;

        char buf[1024];
        int nread;
        while ((nread = syscall3(SYS_getdents64, fd, (int)buf, sizeof(buf))) > 0) {
            int bpos = 0;
            while (bpos < nread) {
                struct linux_dirent64 *d = (struct linux_dirent64 *)(buf + bpos);
                if (!str_eq(d->d_name, ".") && !str_eq(d->d_name, "..")) {
                    char s_child[PATH_MAX], d_child[PATH_MAX];
                    join_path(s_child, sizeof(s_child), src, d->d_name);
                    join_path(d_child, sizeof(d_child), dst, d->d_name);
                    cp_recursive(s_child, d_child, 1);
                }
                bpos += d->d_reclen;
            }
        }
        syscall1(SYS_close, fd);
        return 0;
    }

    return cp_file(src, dst, st.st_mode);
}

/* --- External Execution --- */
static void exec_binary(char **argv) {
    char *envp[MAX_ENV + 1];
    for (int i = 0; i < env_count; i++) envp[i] = env_storage[i];
    envp[env_count] = (char *)0;

    if (str_chr(argv[0], '/')) {
        syscall3(SYS_execve, (int)argv[0], (int)argv, (int)envp);
    } else {
        const char *path = env_get("PATH");
        if (!path) path = "/bin:/sbin:/usr/bin:/usr/sbin";
        while (*path) {
            char candidate[PATH_MAX];
            int clen = 0;
            while (path[clen] && path[clen] != ':') clen++;
            if (clen > 0 && clen < PATH_MAX - 2) {
                memcpy(candidate, path, clen);
                candidate[clen] = '/';
                str_copy(candidate + clen + 1, argv[0], PATH_MAX - clen - 1);
                if (syscall2(SYS_access, (int)candidate, X_OK) == 0) {
                    syscall3(SYS_execve, (int)candidate, (int)argv, (int)envp);
                }
            }
            path += clen;
            if (*path == ':') path++;
        }
    }
    print("exec failed: "); print(argv[0]); print("\n");
    syscall1(SYS_exit, 127);
}

/* --- Built-in Commands --- */
static int cmd_help(int argc, char **argv);
static void dispatch(const char *line);

static int cmd_uname(int argc, char **argv) {
    (void)argc; (void)argv;
    struct new_utsname u;
    if (syscall1(SYS_uname, (int)&u) == 0) {
        print(u.sysname);  print(" ");
        print(u.nodename); print(" ");
        print(u.release);  print(" ");
        print(u.machine);  print("\n");
    }
    return 0;
}

static int cmd_echo(int argc, char **argv) {
    for (int i = 1; i < argc; i++) {
        print(argv[i]);
        if (i + 1 < argc) print(" ");
    }
    print("\n");
    return 0;
}

static int cmd_clear(int argc, char **argv) {
    (void)argc; (void)argv;
    print("\033[2J\033[H");
    return 0;
}

static int cmd_pwd(int argc, char **argv) {
    (void)argc; (void)argv;
    char cwd[PATH_MAX];
    if (syscall2(SYS_getcwd, (int)cwd, sizeof(cwd)) > 0) {
        print(cwd); print("\n");
        return 0;
    }
    return 1;
}

static int cmd_cd(int argc, char **argv) {
    const char *target = (argc > 1) ? argv[1] : env_get("HOME");
    if (!target) target = "/";
    if (syscall1(SYS_chdir, (int)target) < 0) {
        print("cd: failed: "); print(target); print("\n");
        return 1;
    }
    return 0;
}

static int cmd_mkdir(int argc, char **argv) {
    int parents = 0, start = 1;
    if (argc > 1 && str_eq(argv[1], "-p")) { parents = 1; start = 2; }
    if (start >= argc) { print("usage: mkdir [-p] <dir>...\n"); return 0; }

    for (int i = start; i < argc; i++) {
        if (!parents) {
            if (syscall2(SYS_mkdir, (int)argv[i], 0755) < 0) {
                print("mkdir: failed: "); print(argv[i]); print("\n");
                return 1;
            }
        } else {
            char tmp[PATH_MAX];
            str_copy(tmp, argv[i], sizeof(tmp));
            for (char *p = tmp + 1; *p; p++) {
                if (*p == '/') {
                    *p = '\0';
                    syscall2(SYS_mkdir, (int)tmp, 0755);
                    *p = '/';
                }
            }
            int r = syscall2(SYS_mkdir, (int)tmp, 0755);
            if (r < 0 && r != -EEXIST) {
                print("mkdir: failed: "); print(argv[i]); print("\n");
            }
        }
    }
    return 0;
}

static int cmd_rmdir(int argc, char **argv) {
    for (int i = 1; i < argc; i++) {
        if (syscall1(SYS_rmdir, (int)argv[i]) < 0) {
            print("rmdir: failed: "); print(argv[i]); print("\n");
            return 1;
        }
    }
    return 0;
}

static int cmd_rm(int argc, char **argv) {
    int rec = 0, force = 0, i = 1;
    while (i < argc && argv[i][0] == '-') {
        for (const char *f = argv[i] + 1; *f; f++) {
            if (*f == 'r' || *f == 'R') rec = 1;
            else if (*f == 'f') force = 1;
        }
        i++;
    }
    if (i >= argc) { print("usage: rm [-rf] <path>...\n"); return 0; }
    for (; i < argc; i++) rm_recursive(argv[i], rec, force);
    return 0;
}

static int cmd_cp(int argc, char **argv) {
    int rec = 0, i = 1;
    while (i < argc && argv[i][0] == '-') {
        for (const char *f = argv[i] + 1; *f; f++) {
            if (*f == 'r' || *f == 'R' || *f == 'a') rec = 1;
        }
        i++;
    }
    if (argc - i < 2) { print("usage: cp [-r] <src>... <dst>\n"); return 0; }

    const char *dst = argv[argc - 1];
    struct linux_stat dst_st;
    int dst_is_dir = (syscall2(SYS_stat, (int)dst, (int)&dst_st) == 0 && S_ISDIR(dst_st.st_mode));

    for (; i < argc - 1; i++) {
        char final_dst[PATH_MAX];
        if (dst_is_dir) {
            join_path(final_dst, sizeof(final_dst), dst, base_name(argv[i]));
        } else {
            str_copy(final_dst, dst, sizeof(final_dst));
        }
        cp_recursive(argv[i], final_dst, rec);
    }
    return 0;
}

static int cmd_mv(int argc, char **argv) {
    if (argc < 3) { print("usage: mv <src>... <dst>\n"); return 0; }
    const char *dst = argv[argc - 1];
    struct linux_stat dst_st;
    int dst_is_dir = (syscall2(SYS_stat, (int)dst, (int)&dst_st) == 0 && S_ISDIR(dst_st.st_mode));

    for (int i = 1; i < argc - 1; i++) {
        char final_dst[PATH_MAX];
        if (dst_is_dir) {
            join_path(final_dst, sizeof(final_dst), dst, base_name(argv[i]));
        } else {
            str_copy(final_dst, dst, sizeof(final_dst));
        }
        int r = syscall2(SYS_rename, (int)argv[i], (int)final_dst);
        if (r == -EXDEV) {
            if (cp_recursive(argv[i], final_dst, 1) == 0) {
                rm_recursive(argv[i], 1, 1);
            }
        } else if (r < 0) {
            print("mv: failed: "); print(argv[i]); print("\n");
        }
    }
    return 0;
}

static int cmd_ln(int argc, char **argv) {
    if (argc == 4 && str_eq(argv[1], "-s")) {
        if (syscall2(SYS_symlink, (int)argv[2], (int)argv[3]) < 0) {
            print("ln: symlink failed\n");
            return 1;
        }
    } else {
        print("usage: ln -s <target> <linkname>\n");
    }
    return 0;
}

static int cmd_chmod(int argc, char **argv) {
    if (argc < 3) { print("usage: chmod <octal_mode> <file>...\n"); return 0; }
    int mode = parse_octal(argv[1]);
    for (int i = 2; i < argc; i++) {
        if (syscall2(SYS_chmod, (int)argv[i], mode) < 0) {
            print("chmod: failed: "); print(argv[i]); print("\n");
            return 1;
        }
    }
    return 0;
}

static int cmd_touch(int argc, char **argv) {
    for (int i = 1; i < argc; i++) {
        int fd = syscall3(SYS_open, (int)argv[i], O_WRONLY | O_CREAT, 0644);
        if (fd >= 0) syscall1(SYS_close, fd);
        else { print("touch: failed: "); print(argv[i]); print("\n"); return 1; }
    }
    return 0;
}

static int cmd_cat(int argc, char **argv) {
    if (argc < 2) {
        char buf[512];
        int n;
        while ((n = syscall3(SYS_read, 0, (int)buf, sizeof(buf))) > 0) {
            syscall3(SYS_write, 1, (int)buf, n);
        }
        return 0;
    }
    for (int i = 1; i < argc; i++) {
        int fd = syscall3(SYS_open, (int)argv[i], O_RDONLY, 0);
        if (fd < 0) { print("cat: cannot open "); print(argv[i]); print("\n"); continue; }
        char buf[1024];
        int n;
        while ((n = syscall3(SYS_read, fd, (int)buf, sizeof(buf))) > 0) {
            syscall3(SYS_write, 1, (int)buf, n);
        }
        syscall1(SYS_close, fd);
    }
    return 0;
}

static int cmd_head(int argc, char **argv) {
    int lines = 10, idx = 1;
    if (argc > 2 && str_eq(argv[1], "-n")) { lines = parse_int(argv[2]); idx = 3; }
    int fd = (idx < argc) ? syscall3(SYS_open, (int)argv[idx], O_RDONLY, 0) : 0;
    if (fd < 0) { print("head: cannot open file\n"); return 0; }

    char c;
    int count = 0;
    while (count < lines && syscall3(SYS_read, fd, (int)&c, 1) == 1) {
        syscall3(SYS_write, 1, (int)&c, 1);
        if (c == '\n') count++;
    }
    if (fd > 0) syscall1(SYS_close, fd);

    return 0;
}

static int cmd_grep(int argc, char **argv) {
    if (argc < 2) { print("usage: grep <pattern> [file]\n"); return 0; }
    const char *pat = argv[1];
    int fd = (argc > 2) ? syscall3(SYS_open, (int)argv[2], O_RDONLY, 0) : 0;
    if (fd < 0) { print("grep: cannot open file\n"); return 1; }

    char line[1024];
    int pos = 0;
    char c;
    while (syscall3(SYS_read, fd, (int)&c, 1) == 1) {
        if (c == '\n' || pos == sizeof(line) - 1) {
            line[pos] = '\0';
            if (str_str(line, pat)) { print(line); print("\n"); }
            pos = 0;
        } else {
            line[pos++] = c;
        }
    }
    if (pos > 0) {
        line[pos] = '\0';
        if (str_str(line, pat)) { print(line); print("\n"); }
    }
    if (fd > 0) syscall1(SYS_close, fd);
    return 0;
}

static void print_mode(unsigned short m) {
    char s[11];
    s[0] = S_ISDIR(m) ? 'd' : (S_ISLNK(m) ? 'l' : '-');
    s[1] = (m & 0400) ? 'r' : '-';
    s[2] = (m & 0200) ? 'w' : '-';
    s[3] = (m & 0100) ? 'x' : '-';
    s[4] = (m & 0040) ? 'r' : '-';
    s[5] = (m & 0020) ? 'w' : '-';
    s[6] = (m & 0010) ? 'x' : '-';
    s[7] = (m & 0004) ? 'r' : '-';
    s[8] = (m & 0002) ? 'w' : '-';
    s[9] = (m & 0001) ? 'x' : '-';
    s[10] = '\0';
    print(s);
}

static int cmd_ls(int argc, char **argv) {
    int show_all = 0, long_fmt = 0, i = 1;
    while (i < argc && argv[i][0] == '-') {
        for (const char *f = argv[i] + 1; *f; f++) {
            if (*f == 'a') show_all = 1;
            else if (*f == 'l') long_fmt = 1;
        }
        i++;
    }
    const char *path = (i < argc) ? argv[i] : ".";
    int fd = syscall3(SYS_open, (int)path, O_RDONLY | O_DIRECTORY, 0);
    if (fd < 0) { print("ls: cannot open "); print(path); print("\n"); return 1; }

    char buf[1024];
    int nread;
    while ((nread = syscall3(SYS_getdents64, fd, (int)buf, sizeof(buf))) > 0) {
        int bpos = 0;
        while (bpos < nread) {
            struct linux_dirent64 *d = (struct linux_dirent64 *)(buf + bpos);
            if (show_all || d->d_name[0] != '.') {
                if (long_fmt) {
                    char full[PATH_MAX];
                    struct linux_stat st;
                    join_path(full, sizeof(full), path, d->d_name);
                    if (syscall2(SYS_lstat, (int)full, (int)&st) == 0) {
                        print_mode(st.st_mode);
                        print(" ");
                        print_uint(st.st_size);
                        print("\t");
                        print(d->d_name);
                        if (S_ISLNK(st.st_mode)) {
                            char tgt[PATH_MAX];
                            int l = syscall3(SYS_readlink, (int)full, (int)tgt, sizeof(tgt) - 1);
                            if (l > 0) { tgt[l] = '\0'; print(" -> "); print(tgt); }
                        }
                        print("\n");
                    }
                } else {
                    print(d->d_name);
                    if (d->d_type == 4) print("/");
                    print("  ");
                }
            }
            bpos += d->d_reclen;
        }
    }
    if (!long_fmt) print("\n");
    syscall1(SYS_close, fd);

    return 0;
}

static int cmd_ps(int argc, char **argv) {
    (void)argc; (void)argv;
    int fd = syscall3(SYS_open, (int)"/proc", O_RDONLY | O_DIRECTORY, 0);
    if (fd < 0) { print("ps: /proc not mounted\n"); return 1; }

    print_pad("PID", 8);
    print("COMMAND\n");

    char buf[1024];
    int nread;
    while ((nread = syscall3(SYS_getdents64, fd, (int)buf, sizeof(buf))) > 0) {
        int bpos = 0;
        while (bpos < nread) {
            struct linux_dirent64 *d = (struct linux_dirent64 *)(buf + bpos);
            if (is_numeric(d->d_name)) {
                char spath[64], sbuf[256];
                str_copy(spath, "/proc/", sizeof(spath));
                str_cat(spath, d->d_name, sizeof(spath));
                str_cat(spath, "/status", sizeof(spath));

                int sfd = syscall3(SYS_open, (int)spath, O_RDONLY, 0);
                if (sfd >= 0) {
                    int n = syscall3(SYS_read, sfd, (int)sbuf, sizeof(sbuf) - 1);
                    syscall1(SYS_close, sfd);
                    if (n > 0) {
                        sbuf[n] = '\0';
                        if (str_starts_with(sbuf, "Name:\t")) {
                            char *name = sbuf + 6;
                            char *nl = (char *)str_chr(name, '\n');
                            if (nl) *nl = '\0';
                            print_pad(d->d_name, 8);
                            print(name);
                            print("\n");
                        }
                    }
                }
            }
            bpos += d->d_reclen;
        }
    }
    syscall1(SYS_close, fd);
    return 0;
}

static int cmd_mount(int argc, char **argv) {
    if (argc < 4) { print("usage: mount <dev> <dir> <fstype> [opts]\n"); return 0; }
    const char *opts = (argc > 4) ? argv[4] : (const char *)0;
    int ret = syscall5(SYS_mount, (int)argv[1], (int)argv[2], (int)argv[3], 0, (int)opts);
    if (ret < 0) {
        print("mount failed, errno=");
        print_int(-ret);
        print("\n");
    }
    return 0;
}

static int cmd_umount(int argc, char **argv) {
    if (argc < 2) { print("usage: umount <dir>\n"); return 0; }
    if (syscall2(SYS_umount2, (int)argv[1], 0) < 0) { print("umount failed\n"); return 1;}
    return 0;
}

static int cmd_mknod(int argc, char **argv) {
    if (argc < 5) { print("usage: mknod <path> <c|b> <major> <minor>\n"); return 0; }
    int mode = 0666 | (argv[2][0] == 'b' ? S_IFBLK : S_IFCHR);
    int dev = ((parse_int(argv[3]) & 0xff) << 8) | (parse_int(argv[4]) & 0xff);
    if (syscall3(SYS_mknod, (int)argv[1], mode, dev) < 0) {print("mknod failed\n"); return 1;}
    return 0;
}

static int cmd_chroot(int argc, char **argv) {
    if (argc < 2) { print("usage: chroot <dir> [cmd...]\n"); return 0; }
    int pid = syscall0(SYS_fork);
    if (pid == 0) {
        if (syscall1(SYS_chroot, (int)argv[1]) < 0 || syscall1(SYS_chdir, (int)"/") < 0) {
            print("chroot failed\n");
            syscall1(SYS_exit, 1);
        }
        if (argc > 2) {
            exec_binary(&argv[2]);
        } else {
            char *sh[] = { "/bin/sh", (char *)0 };
            exec_binary(sh);
        }
    } else if (pid > 0) {
        int status = 0;
        while (syscall3(SYS_waitpid, pid, (int)&status, 0) != pid) {}
    }
    return 0;
}

static int cmd_kill(int argc, char **argv) {
    int sig = 15, idx = 1;
    if (argc > 2 && argv[1][0] == '-') { sig = parse_int(argv[1] + 1); idx = 2; }
    if (idx >= argc) { print("usage: kill [-sig] <pid>\n"); return 0; }
    if (syscall2(SYS_kill, parse_int(argv[idx]), sig) < 0) { print("kill failed\n"); return 1; }
    return 0;
}

static int cmd_export(int argc, char **argv) {
    if (argc < 2) {
        for (int i = 0; i < env_count; i++) { print(env_storage[i]); print("\n"); }
        return 0;
    }
    for (int i = 1; i < argc; i++) env_set(argv[i]);
    return 0;
}

static int cmd_unset(int argc, char **argv) {
    for (int i = 1; i < argc; i++) env_unset(argv[i]);
    return 0;
}

static int cmd_shift(int argc, char **argv) {
    int n = (argc > 1) ? parse_int(argv[1]) : 1;
    if (n < 0 || n > script_argc) return 1;
    for (int i = 1; i + n <= script_argc; i++) {
        script_argv[i] = script_argv[i + n];
    }
    script_argc -= n;
    return 0;
}

static int run_script_file(const char *path) {
    int fd = syscall3(SYS_open, (int)path, O_RDONLY, 0);
    if (fd < 0) {
        print("cannot open script: "); print(path); print("\n");
        return 1;
    }

    char line[LINE_MAX];
    int pos = 0;
    char c;
    while (syscall3(SYS_read, fd, (int)&c, 1) == 1) {
        if (c == '\r') continue;
        if (c == '\n') {
            if (pos > 0 && line[pos - 1] == '\\') {
                pos--;
                continue;
            }
            line[pos] = '\0';
            dispatch(line);
            pos = 0;
        } else if (pos < (int)sizeof(line) - 1) {
            line[pos++] = c;
        }
    }
    if (pos > 0) { line[pos] = '\0'; dispatch(line); }
    syscall1(SYS_close, fd);
    return last_status;
}

static int cmd_source(int argc, char **argv) {
    if (argc < 2) { print("usage: source <script> [args...]\n"); return 1; }

    const char *saved_argv[MAX_ARGS];
    int saved_argc = script_argc;
    for (int i = 0; i <= script_argc; i++) saved_argv[i] = script_argv[i];

    script_argv[0] = argv[1];
    if (argc > 2) {
        script_argc = 0;
        for (int i = 2; i < argc && script_argc < MAX_ARGS - 1; i++) {
            script_argv[++script_argc] = argv[i];
        }
    }

    int ret = run_script_file(argv[1]);

    script_argc = saved_argc;
    for (int i = 0; i <= saved_argc; i++) script_argv[i] = saved_argv[i];
    return ret;
}

static int cmd_dmesg(int argc, char **argv) {
    (void)argc; (void)argv;
    static char klog[8192];
    int n = syscall3(SYS_syslog, SYSLOG_ACTION_READ_ALL, (int)klog, sizeof(klog) - 1);
    if (n > 0) {
        syscall3(SYS_write, 1, (int)klog, n);
        if (klog[n - 1] != '\n') print("\n");
    }
    return 0;
}

static void do_power(int cmd, const char *msg) {
    print("Syncing filesystems...\n");
    syscall0(SYS_sync);
    print(msg);
    syscall3(SYS_reboot, LINUX_REBOOT_MAGIC1, LINUX_REBOOT_MAGIC2, cmd);
    for (;;) syscall0(SYS_pause);
}

static int cmd_sync(int argc, char **argv)     { (void)argc; (void)argv; syscall0(SYS_sync); return 0; }
static int cmd_reboot(int argc, char **argv)   { (void)argc; (void)argv; do_power(LINUX_REBOOT_CMD_RESTART, "Rebooting...\n"); return 0; }
static int cmd_halt(int argc, char **argv)     { (void)argc; (void)argv; do_power(LINUX_REBOOT_CMD_HALT, "Halting...\n"); return 0; }
static int cmd_poweroff(int argc, char **argv) { (void)argc; (void)argv; do_power(LINUX_REBOOT_CMD_POWER_OFF, "Powering off...\n"); return 0; }

struct command {
    const char *name;
    const char *desc;
    int (*fn)(int argc, char **argv);
};

static const struct command commands[] = {
    { "help",     "Show built-in commands",            cmd_help     },
    { "ls",       "List directory [-la] [dir]",        cmd_ls       },
    { "cd",       "Change directory [dir]",            cmd_cd       },
    { "pwd",      "Print working directory",           cmd_pwd      },
    { "cp",       "Copy files/dirs [-r] <src> <dst>",  cmd_cp       },
    { "mv",       "Move/rename <src> <dst>",           cmd_mv       },
    { "rm",       "Remove [-rf] <path>...",            cmd_rm       },
    { "mkdir",    "Create dir [-p] <dir>...",          cmd_mkdir    },
    { "rmdir",    "Remove empty dir <dir>...",         cmd_rmdir    },
    { "ln",       "Symlink -s <target> <link>",        cmd_ln       },
    { "chmod",    "Change mode <octal> <file>...",     cmd_chmod    },
    { "touch",    "Create empty file <file>...",       cmd_touch    },
    { "cat",      "Concatenate files [file...]",       cmd_cat      },
    { "head",     "First lines [-n N] [file]",         cmd_head     },
    { "grep",     "Search pattern <pat> [file]",       cmd_grep     },
    { "echo",     "Print arguments",                   cmd_echo     },
    { "export",   "Set/show env [KEY=VAL]",            cmd_export   },
    { "env",      "Show environment",                  cmd_export   },
    { "unset",    "Unset env var <KEY>",               cmd_unset    },
    { "source",   "Run commands from <script>",        cmd_source   },
    { "mount",    "Mount <dev> <dir> <fs> [opts]",     cmd_mount    },
    { "umount",   "Unmount <dir>",                     cmd_umount   },
    { "mknod",    "Make device <path> <c|b> <M> <m>",  cmd_mknod    },
    { "chroot",   "Chroot <dir> [cmd...]",             cmd_chroot   },
    { "ps",       "List processes via /proc",          cmd_ps       },
    { "kill",     "Send signal [-sig] <pid>",          cmd_kill     },
    { "uname",    "Print kernel info",                 cmd_uname    },
    { "dmesg",    "Print kernel ring buffer",          cmd_dmesg    },
    { "clear",    "Clear screen",                      cmd_clear    },
    { "sync",     "Flush filesystem buffers",          cmd_sync     },
    { "reboot",   "Sync and restart",                  cmd_reboot   },
    { "halt",     "Sync and halt",                     cmd_halt     },
    { "poweroff", "Sync and power off",                cmd_poweroff },
    { (char *)0,  (char *)0,                           0            }
};

static int cmd_help(int argc, char **argv) {
    (void)argc; (void)argv;
    print("Built-in commands (supports <, >, >>, and |):\n");
    for (int i = 0; commands[i].name; i++) {
        print("  "); print_pad(commands[i].name, 10);
        print("- "); print(commands[i].desc); print("\n");
    }
    return 0;
}

/* --- Command Execution with Redirection & Pipes --- */
static void exec_single(int argc, char **argv, const char *was_quoted) {
    char *in_file = 0, *out_file = 0;
    int append = 0;
    int clean_argc = 0;
    char *clean_argv[MAX_ARGS];

    for (int i = 0; i < argc; i++) {
        if (!was_quoted[i] && str_eq(argv[i], "<") && i + 1 < argc) {
            in_file = argv[++i];
        } else if (!was_quoted[i] && str_eq(argv[i], ">") && i + 1 < argc) {
            out_file = argv[++i]; append = 0;
        } else if (!was_quoted[i] && str_eq(argv[i], ">>") && i + 1 < argc) {
            out_file = argv[++i]; append = 1;
        } else {
            clean_argv[clean_argc++] = argv[i];
        }
    }
    clean_argv[clean_argc] = (char *)0;
    if (clean_argc == 0) return;

    if (!in_file && !out_file) {
        int all_assign = 1;
        for (int i = 0; i < clean_argc; i++) {
            if (!is_valid_var_assign(clean_argv[i])) { all_assign = 0; break; }
        }
        if (all_assign) {
            for (int i = 0; i < clean_argc; i++) env_set(clean_argv[i]);
            last_status = 0;
            return;
        }
    }

    if (!in_file && !out_file) {
        if (str_eq(clean_argv[0], "cd"))       { last_status = cmd_cd(clean_argc, clean_argv); return; }
        if (str_eq(clean_argv[0], "export"))   { last_status = cmd_export(clean_argc, clean_argv); return; }
        if (str_eq(clean_argv[0], "unset"))    { last_status = cmd_unset(clean_argc, clean_argv); return; }
        if (str_eq(clean_argv[0], "shift"))    { last_status = cmd_shift(clean_argc, clean_argv); return; }
        if (str_eq(clean_argv[0], "source") || str_eq(clean_argv[0], ".")) {
            last_status = cmd_source(clean_argc, clean_argv);
            return;
        }
        if (str_eq(clean_argv[0], "reboot"))   { cmd_reboot(clean_argc, clean_argv); return; }
        if (str_eq(clean_argv[0], "halt"))     { cmd_halt(clean_argc, clean_argv); return; }
        if (str_eq(clean_argv[0], "poweroff")) { cmd_poweroff(clean_argc, clean_argv); return; }
        if (str_eq(clean_argv[0], "exit")) {
            int code = (clean_argc > 1) ? parse_int(clean_argv[1]) : last_status;
            if (syscall0(SYS_getpid) == 1) {
                print("exit: refusing to exit PID 1 (use reboot/halt/poweroff)\n");
                last_status = 1;
                return;
            }
            syscall1(SYS_exit, code);
        }
    }

    int pid = syscall0(SYS_fork);
    if (pid == 0) {
        if (in_file) {
            int fd = syscall3(SYS_open, (int)in_file, O_RDONLY, 0);
            if (fd < 0) { print("cannot open input: "); print(in_file); print("\n"); syscall1(SYS_exit, 1); }
            syscall2(SYS_dup2, fd, 0);
            syscall1(SYS_close, fd);
        }
        if (out_file) {
            int flags = O_WRONLY | O_CREAT | (append ? O_APPEND : O_TRUNC);
            int fd = syscall3(SYS_open, (int)out_file, flags, 0644);
            if (fd < 0) { print("cannot open output: "); print(out_file); print("\n"); syscall1(SYS_exit, 1); }
            syscall2(SYS_dup2, fd, 1);
            syscall1(SYS_close, fd);
        }

        for (int i = 0; commands[i].name; i++) {
            if (str_eq(clean_argv[0], commands[i].name)) {
                syscall1(SYS_exit, commands[i].fn(clean_argc, clean_argv));
            }
        }
        exec_binary(clean_argv);
    } else if (pid > 0) {
        int status = 0;
        while (syscall3(SYS_waitpid, pid, (int)&status, 0) != pid) {}
        if ((status & 0x7f) != 0) {
            last_status = 128 + (status & 0x7f);
        } else {
            last_status = (status >> 8) & 0xff;
        }
    } else {
        last_status = 1;
    }
}

static void dispatch(const char *line) {
    char *argv[MAX_ARGS];
    char was_quoted[MAX_ARGS];
    char arg_pool[ARG_POOL_MAX];

    int argc = parse_args(line, argv, was_quoted, arg_pool, sizeof(arg_pool));
    if (argc == 0) return;

    /* Check for pipe */
    int pipe_idx = -1;
    for (int i = 0; i < argc; i++) {
        if (!was_quoted[i] && str_eq(argv[i], "|")) { pipe_idx = i; break; }
    }

    if (pipe_idx > 0 && pipe_idx < argc - 1) {
        int pfd[2];
        if (syscall1(SYS_pipe, (int)pfd) < 0) { print("pipe failed\n"); return; }

        int pid1 = syscall0(SYS_fork);
        if (pid1 == 0) {
            syscall2(SYS_dup2, pfd[1], 1);
            syscall1(SYS_close, pfd[0]);
            syscall1(SYS_close, pfd[1]);
            argv[pipe_idx] = (char *)0;
            exec_single(pipe_idx, argv, was_quoted);
            syscall1(SYS_exit, last_status);
        }

        int pid2 = syscall0(SYS_fork);
        if (pid2 == 0) {
            syscall2(SYS_dup2, pfd[0], 0);
            syscall1(SYS_close, pfd[0]);
            syscall1(SYS_close, pfd[1]);
            exec_single(argc - pipe_idx - 1, &argv[pipe_idx + 1], &was_quoted[pipe_idx + 1]);
            syscall1(SYS_exit, last_status);
        }

        syscall1(SYS_close, pfd[0]);
        syscall1(SYS_close, pfd[1]);
        int st = 0;
        while (syscall3(SYS_waitpid, pid1, (int)&st, 0) != pid1) {}
        while (syscall3(SYS_waitpid, pid2, (int)&st, 0) != pid2) {}
        return;
    }

    exec_single(argc, argv, was_quoted);
}

static void mount_early_fs(void) {
    syscall2(SYS_mkdir, (int)"/proc", 0555);
    syscall2(SYS_mkdir, (int)"/dev",  0755);
    syscall2(SYS_mkdir, (int)"/tmp",  0777);
    syscall2(SYS_mkdir, (int)"/root", 0700);
    syscall5(SYS_mount, (int)"proc", (int)"/proc", (int)"proc", 0, 0);
}

static void mount_source_volume(void) {
    static const char *candidates[] = {
        "/dev/hda1", "/dev/sda1", "/dev/hda", "/dev/sda", 0
    };

    syscall2(SYS_mkdir, (int)"/mnt", 0755);
    syscall2(SYS_mkdir, (int)"/mnt/esp", 0755);

    for (int i = 0; candidates[i]; i++) {
        const char *fstype = probe_dev(candidates[i]);
        if (!fstype) {
            continue;
        }

        print("Found ");
        print(candidates[i]);
        print(" type=");
        print(fstype);
        print("\n");

        /* Only attempt mount on FAT volumes */
        if (!mem_eq((const unsigned char *)fstype, "vfat", 4)) {
            continue;
        }

        int ret = syscall5(SYS_mount, (int)candidates[i], (int)"/mnt/esp",
                           (int)"vfat", 0, (int)"codepage=437,iocharset=iso8859-1");
        if (ret == 0) {
            print("Mounted source volume at /mnt/esp\n");
            return;
        }

        print("  mount failed on ");
        print(candidates[i]);
        print(" errno=");
        print_int(-ret);
        print("\n");
    }
    print("Could not mount FAT32 source volume at /mnt/esp\n");
}

static void run_rc_script(void) {
    if (syscall2(SYS_access, (int)"/etc/rc", X_OK) == 0) {
        print("Running /etc/rc...\n");
        char *rc_argv[] = { "/etc/rc", (char *)0 };
        char q[1] = { 0 };
        exec_single(1, rc_argv, q);
    }
}

static void shell_loop(void) {
    char buf[LINE_MAX];
    for (;;) {
        char cwd[PATH_MAX];
        reap_zombies();

        print("init:");
        if (syscall2(SYS_getcwd, (int)cwd, sizeof(cwd)) > 0) {
            print(cwd);
        } else {
            print("?");
        }
        print("# ");

        int n = syscall3(SYS_read, 0, (int)buf, sizeof(buf) - 1);
        if (n <= 0) {
            if (syscall0(SYS_getpid) != 1) return;
            syscall0(SYS_pause);
            continue;
        }
        while (n > 0 && (buf[n - 1] == '\n' || buf[n - 1] == '\r')) n--;
        buf[n] = '\0';
        dispatch(buf);
    }
}

static void spawn_serial_shell(void) {
    int probe = syscall3(SYS_open, (int)"/dev/tty0", O_RDWR, 0);
    if (probe < 0) return;
    syscall1(SYS_close, probe);

    int pid = syscall0(SYS_fork);
    if (pid != 0) return;

    int fd = syscall3(SYS_open, (int)"/dev/ttyS0", O_RDWR, 0);
    if (fd < 0) syscall1(SYS_exit, 0);
    syscall2(SYS_dup2, fd, 0);
    syscall2(SYS_dup2, fd, 1);
    syscall2(SYS_dup2, fd, 2);
    if (fd > 2) syscall1(SYS_close, fd);

    print("\nBUDBOOT SERIAL SHELL\n");
    print("Type 'help' for available commands.\n\n");
    shell_loop();
    syscall1(SYS_exit, 0);
}

int c_main(int argc, char **argv, char **envp) {
    int my_pid = syscall0(SYS_getpid);
    script_argv[0] = (argc > 0 && argv[0]) ? argv[0] : "init";
    init_env(envp);

    /* Non-PID-1 invocation: script interpreter (#!/init) or subshell */
    if (my_pid != 1) {
        if (argc >= 3 && str_eq(argv[1], "-c")) {
            script_argv[0] = argv[0];
            script_argc = 0;
            dispatch(argv[2]);
            return last_status;
        }
        if (argc >= 2) {
            script_argv[0] = argv[1];
            script_argc = 0;
            for (int i = 2; i < argc && script_argc < MAX_ARGS - 1; i++) {
                script_argv[++script_argc] = argv[i];
            }
            return run_script_file(argv[1]);
        }
    } else {
        mount_early_fs();
        mount_source_volume();
        run_rc_script();

        spawn_serial_shell();

        print("\nBUDBOOT INIT SHELL (PID 1)\n");
        print("Type 'help' for available commands.\n\n");
    }

    shell_loop();
    return last_status;
}
