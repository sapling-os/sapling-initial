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
#define SYS_mount       21
#define SYS_pause       29
#define SYS_access      33
#define SYS_sync        36
#define SYS_mkdir       39
#define SYS_reboot      88
#define SYS_syslog      103
#define SYS_uname       122
#define SYS_getcwd      183
#define SYS_getdents64  220

#define O_RDONLY        0
#define O_DIRECTORY     0200000
#define WNOHANG         1
#define X_OK            1

#define LINUX_REBOOT_MAGIC1         0xfee1dead
#define LINUX_REBOOT_MAGIC2         0x28121969
#define LINUX_REBOOT_CMD_RESTART    0x01234567
#define LINUX_REBOOT_CMD_HALT       0xcdef0123
#define LINUX_REBOOT_CMD_POWER_OFF  0x4321fedc

#define SYSLOG_ACTION_READ_ALL      3
void *memset(void *dst, int c, unsigned int n) {
    unsigned char *p = (unsigned char *)dst;
    while (n--) {
        *p++ = (unsigned char)c;
    }
    return dst;
}
void *memcpy(void *dst, const void *src, unsigned int n) {
    unsigned char *d = (unsigned char *)dst;
    const unsigned char *s = (const unsigned char *)src;
    while (n--) {
        *d++ = *s++;
    }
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
    __asm__ volatile ("int $0x80"
        : "=a"(ret)
        : "a"(num), "b"(a1), "c"(a2)
        : "memory");
    return ret;
}

static inline int syscall3(int num, int a1, int a2, int a3) {
    int ret;
    __asm__ volatile ("int $0x80"
        : "=a"(ret)
        : "a"(num), "b"(a1), "c"(a2), "d"(a3)
        : "memory");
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

/* --- String & I/O Helpers --- */
static int str_len(const char *s) {
    int n = 0;
    while (s[n]) n++;
    return n;
}

static int str_eq(const char *a, const char *b) {
    while (*a && *b && *a == *b) { a++; b++; }
    return *a == *b;
}

static int is_numeric(const char *s) {
    if (!*s) return 0;
    while (*s) {
        if (*s < '0' || *s > '9') return 0;
        s++;
    }
    return 1;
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

static void print(const char *s) {
    syscall3(SYS_write, 1, (int)s, str_len(s));
}

static void print_pad(const char *s, int width) {
    int len = str_len(s);
    print(s);
    while (len++ < width) print(" ");
}

#define MAX_ARGS 64

static int parse_args(char *line, char **argv) {
    int argc = 0;
    while (*line && argc < MAX_ARGS - 1) {
        while (*line == ' ' || *line == '\t') line++;
        if (!*line) break;
        argv[argc++] = line;
        while (*line && *line != ' ' && *line != '\t') line++;
        if (*line) *line++ = '\0';
    }
    argv[argc] = (char *)0;
    return argc;
}

static void reap_zombies(void) {
    while (syscall3(SYS_waitpid, -1, 0, WNOHANG) > 0) {
    }
}

static void run_external(char **argv) {
    char *envp[] = {
        "PATH=/root/bin:/mnt/esp/root/bin:/bin:/sbin:/usr/bin:/usr/sbin",
        "HOME=/root",
        "TERM=linux",
        (char *)0
    };

    int pid = syscall0(SYS_fork);
    if (pid < 0) {
        print("fork failed\n");
        return;
    }

    if (pid == 0) {
        if (argv[0][0] == '/' || argv[0][0] == '.') {
            syscall3(SYS_execve, (int)argv[0], (int)argv, (int)envp);
        } else {
            const char *path = "/root/bin:/mnt/esp/root/bin:/bin:/sbin:/usr/bin:/usr/sbin";
            while (*path) {
                char candidate[256];
                int component_len = 0;
                while (path[component_len] && path[component_len] != ':') {
                    component_len++;
                }
                if (component_len > 0 && component_len < (int)sizeof(candidate) - 2) {
                    int i;
                    for (i = 0; i < component_len; i++) {
                        candidate[i] = path[i];
                    }
                    candidate[i++] = '/';
                    str_copy(candidate + i, argv[0], sizeof(candidate) - i);
                    if (syscall2(SYS_access, (int)candidate, X_OK) == 0) {
                        syscall3(SYS_execve, (int)candidate, (int)argv, (int)envp);
                    }
                }
                path += component_len;
                if (*path == ':') path++;
            }
        }
        print("exec failed: ");
        print(argv[0]);
        print("\n");
        syscall1(SYS_exit, 127);
    } else {
        int status = 0;
        while (syscall3(SYS_waitpid, pid, (int)&status, 0) != pid) {}
    }
}

static void cmd_help(int argc, char **argv);

static void cmd_uname(int argc, char **argv) {
    (void)argc; (void)argv;
    struct new_utsname u;
    if (syscall1(SYS_uname, (int)&u) == 0) {
        print(u.sysname);  print(" ");
        print(u.nodename); print(" ");
        print(u.release);  print(" ");
        print(u.machine);  print("\n");
    } else {
        print("uname failed\n");
    }
}

static void cmd_echo(int argc, char **argv) {
    for (int i = 1; i < argc; i++) {
        print(argv[i]);
        if (i + 1 < argc) print(" ");
    }
    print("\n");
}

static void cmd_clear(int argc, char **argv) {
    (void)argc; (void)argv;
    print("\033[2J\033[H");
}

static void cmd_pwd(int argc, char **argv) {
    (void)argc; (void)argv;
    char cwd[256];
    if (syscall2(SYS_getcwd, (int)cwd, sizeof(cwd)) > 0) {
        print(cwd);
        print("\n");
    } else {
        print("pwd failed\n");
    }
}

static void cmd_cd(int argc, char **argv) {
    const char *target = (argc > 1) ? argv[1] : "/";
    if (syscall1(SYS_chdir, (int)target) < 0) {
        print("cd: failed to change directory\n");
    }
}

static void cmd_mkdir(int argc, char **argv) {
    if (argc < 2) {
        print("usage: mkdir <dir>\n");
        return;
    }
    if (syscall2(SYS_mkdir, (int)argv[1], 0755) < 0) {
        print("mkdir: failed\n");
    }
}

static void cmd_rm(int argc, char **argv) {
    if (argc < 2) {
        print("usage: rm <file>\n");
        return;
    }
    if (syscall1(SYS_unlink, (int)argv[1]) < 0) {
        print("rm: failed\n");
    }
}

static void cmd_cat(int argc, char **argv) {
    if (argc < 2) {
        print("usage: cat <file>\n");
        return;
    }
    int fd = syscall3(SYS_open, (int)argv[1], O_RDONLY, 0);
    if (fd < 0) {
        print("cat: cannot open file\n");
        return;
    }
    char buf[512];
    int n;
    while ((n = syscall3(SYS_read, fd, (int)buf, sizeof(buf))) > 0) {
        syscall3(SYS_write, 1, (int)buf, n);
    }
    syscall1(SYS_close, fd);
}

static void cmd_ls(int argc, char **argv) {
    const char *path = (argc > 1) ? argv[1] : ".";
    int fd = syscall3(SYS_open, (int)path, O_RDONLY | O_DIRECTORY, 0);
    if (fd < 0) {
        print("ls: cannot open directory\n");
        return;
    }

    char buf[1024];
    int nread;
    while ((nread = syscall3(SYS_getdents64, fd, (int)buf, sizeof(buf))) > 0) {
        int bpos = 0;
        while (bpos < nread) {
            struct linux_dirent64 *d = (struct linux_dirent64 *)(buf + bpos);
            if (!str_eq(d->d_name, ".") && !str_eq(d->d_name, "..")) {
                print(d->d_name);
                if (d->d_type == 4) print("/");
                print("  ");
            }
            bpos += d->d_reclen;
        }
    }
    print("\n");
    syscall1(SYS_close, fd);
}

static void cmd_ps(int argc, char **argv) {
    (void)argc; (void)argv;
    int fd = syscall3(SYS_open, (int)"/proc", O_RDONLY | O_DIRECTORY, 0);
    if (fd < 0) {
        print("ps: /proc not mounted\n");
        return;
    }

    print_pad("PID", 8);
    print("COMMAND\n");

    char buf[1024];
    int nread;
    while ((nread = syscall3(SYS_getdents64, fd, (int)buf, sizeof(buf))) > 0) {
        int bpos = 0;
        while (bpos < nread) {
            struct linux_dirent64 *d = (struct linux_dirent64 *)(buf + bpos);
            if (d->d_type == 4 && is_numeric(d->d_name)) {
                char comm_path[64];
                char comm[64];
                str_copy(comm_path, "/proc/", sizeof(comm_path));
                str_cat(comm_path, d->d_name, sizeof(comm_path));
                str_cat(comm_path, "/comm", sizeof(comm_path));

                int cfd = syscall3(SYS_open, (int)comm_path, O_RDONLY, 0);
                if (cfd >= 0) {
                    int cn = syscall3(SYS_read, cfd, (int)comm, sizeof(comm) - 1);
                    syscall1(SYS_close, cfd);
                    if (cn > 0) {
                        comm[cn] = '\0';
                        print_pad(d->d_name, 8);
                        print(comm);
                    }
                }
            }
            bpos += d->d_reclen;
        }
    }
    syscall1(SYS_close, fd);
}

static void cmd_dmesg(int argc, char **argv) {
    (void)argc; (void)argv;
    static char klog[8192];
    int n = syscall3(SYS_syslog, SYSLOG_ACTION_READ_ALL, (int)klog, sizeof(klog) - 1);
    if (n > 0) {
        syscall3(SYS_write, 1, (int)klog, n);
        if (klog[n - 1] != '\n') print("\n");
    } else {
        print("dmesg: failed to read kernel ring buffer\n");
    }
}

static void do_power(int cmd, const char *msg) {
    print("Syncing filesystems...\n");
    syscall0(SYS_sync);
    print(msg);
    syscall3(SYS_reboot, LINUX_REBOOT_MAGIC1, LINUX_REBOOT_MAGIC2, cmd);
}

static void cmd_reboot(int argc, char **argv) {
    (void)argc; (void)argv;
    do_power(LINUX_REBOOT_CMD_RESTART, "Rebooting system...\n");
}

static void cmd_halt(int argc, char **argv) {
    (void)argc; (void)argv;
    do_power(LINUX_REBOOT_CMD_HALT, "Halting system...\n");
}

static void cmd_poweroff(int argc, char **argv) {
    (void)argc; (void)argv;
    do_power(LINUX_REBOOT_CMD_POWER_OFF, "Powering off...\n");
}

struct command {
    const char *name;
    const char *desc;
    void (*fn)(int argc, char **argv);
};

static const struct command commands[] = {
    { "help",     "Show available built-in commands", cmd_help     },
    { "uname",    "Print system and kernel info",     cmd_uname    },
    { "echo",     "Print arguments to stdout",        cmd_echo     },
    { "clear",    "Clear terminal screen",            cmd_clear    },
    { "pwd",      "Print current working directory",  cmd_pwd      },
    { "cd",       "Change directory [dir]",           cmd_cd       },
    { "ls",       "List directory contents [dir]",    cmd_ls       },
    { "cat",      "Print file contents <file>",       cmd_cat      },
    { "mkdir",    "Create directory <dir>",           cmd_mkdir    },
    { "rm",       "Remove file <file>",               cmd_rm       },
    { "ps",       "List running processes via /proc", cmd_ps       },
    { "dmesg",    "Print kernel ring buffer",         cmd_dmesg    },
    { "reboot",   "Sync and restart system",          cmd_reboot   },
    { "halt",     "Sync and halt CPU",                cmd_halt     },
    { "poweroff", "Sync and power off machine",       cmd_poweroff },
    { (char *)0,  (char *)0,                          0            }
};

static void cmd_help(int argc, char **argv) {
    (void)argc; (void)argv;
    print("Built-in commands:\n");
    for (int i = 0; commands[i].name; i++) {
        print("  ");
        print_pad(commands[i].name, 10);
        print("- ");
        print(commands[i].desc);
        print("\n");
    }
    print("\nExternal binaries can be invoked by name or full path.\n");
}

static void dispatch(char *line) {
    char *argv[MAX_ARGS];
    int argc = parse_args(line, argv);
    if (argc == 0) return;

    for (int i = 0; commands[i].name; i++) {
        if (str_eq(argv[0], commands[i].name)) {
            commands[i].fn(argc, argv);
            return;
        }
    }

    if (argv[0][0] == '/' || argv[0][0] == '.') {
        run_external(argv);
    } else {
        print("Unknown command (use full path for binaries): ");
        print(argv[0]);
        print("\n");
    }
}

static void mount_early_fs(void) {
    syscall2(SYS_mkdir, (int)"/proc", 0555);
    syscall2(SYS_mkdir, (int)"/sys",  0555);
    syscall2(SYS_mkdir, (int)"/dev",  0755);

    syscall5(SYS_mount, (int)"proc",     (int)"/proc", (int)"proc",     0, 0);
    syscall5(SYS_mount, (int)"sysfs",    (int)"/sys",  (int)"sysfs",    0, 0);
    syscall5(SYS_mount, (int)"devtmpfs", (int)"/dev",  (int)"devtmpfs", 0, 0);
}

static void mount_source_volume(void) {
    syscall2(SYS_mkdir, (int)"/mnt", 0755);
    syscall2(SYS_mkdir, (int)"/mnt/esp", 0755);
    if (syscall5(SYS_mount, (int)"/dev/hda", (int)"/mnt/esp", (int)"vfat", 0,
                 (int)"codepage=437,iocharset=iso8859-1") < 0) {
        print("Could not mount FAT32 source volume at /mnt/esp\n");
    } else {
        print("Mounted source volume at /mnt/esp\n");
    }
}

static void run_rc_script(void) {
    if (syscall2(SYS_access, (int)"/etc/rc", X_OK) == 0) {
        print("Running /etc/rc...\n");
        char *rc_argv[] = { "/etc/rc", (char *)0 };
        run_external(rc_argv);
    }
}

void _start(void) {
    char buf[256];

    mount_early_fs();
    mount_source_volume();
    run_rc_script();

    print("\nBOGOS BINTED INIT SHELL (PID 1)\n");
    print("Type 'help' for available commands.\n\n");

    for (;;) {
        reap_zombies();

        print("init# ");
        int n = syscall3(SYS_read, 0, (int)buf, sizeof(buf) - 1);
        if (n <= 0) {
            syscall0(SYS_pause);
            continue;
        }

        while (n > 0 && (buf[n - 1] == '\n' || buf[n - 1] == '\r')) {
            n--;
        }
        buf[n] = '\0';

        dispatch(buf);
    }
}
