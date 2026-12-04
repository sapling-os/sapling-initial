#define SYS_read    3
#define SYS_write   4
#define SYS_pause   29
#define SYS_sync    36
#define SYS_reboot  88
#define SYS_uname   122

#define LINUX_REBOOT_MAGIC1     0xfee1dead
#define LINUX_REBOOT_MAGIC2     0x28121969
#define LINUX_REBOOT_CMD_RESTART 0x01234567
#define LINUX_REBOOT_CMD_HALT    0xcdef0123

struct new_utsname {
    char sysname[65];
    char nodename[65];
    char release[65];
    char version[65];
    char machine[65];
    char domainname[65];
};

/* --- Raw i386 Linux 2.4 syscall wrappers --- */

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

static inline int syscall3(int num, int a1, int a2, int a3) {
    int ret;
    __asm__ volatile ("int $0x80"
        : "=a"(ret)
        : "a"(num), "b"(a1), "c"(a2), "d"(a3)
        : "memory");
    return ret;
}

static int sys_read(int fd, char *buf, int len) {
    return syscall3(SYS_read, fd, (int)buf, len);
}

static int sys_write(int fd, const char *buf, int len) {
    return syscall3(SYS_write, fd, (int)buf, len);
}

static int str_len(const char *s) {
    int n = 0;
    while (s[n]) n++;
    return n;
}

static void print(const char *s) {
    sys_write(1, s, str_len(s));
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

/* --- Command handlers --- */

static void cmd_uname(void) {
    struct new_utsname u;
    if (syscall1(SYS_uname, (int)&u) == 0) {
        print(u.sysname);  print(" ");
        print(u.release);  print(" ");
        print(u.machine);  print("\n");
    } else {
        print("uname failed\n");
    }
}

static void cmd_reboot(int cmd) {
    print("Syncing filesystems...\n");
    syscall0(SYS_sync);
    syscall3(SYS_reboot, LINUX_REBOOT_MAGIC1, LINUX_REBOOT_MAGIC2, cmd);
}

static void handle_command(char *line) {
    if (line[0] == '\0') {
        return;
    } else if (str_eq(line, "help")) {
        print("Commands:\n");
        print("  help       - show this message\n");
        print("  uname      - print kernel version\n");
        print("  echo <msg> - print text\n");
        print("  clear      - clear screen (ANSI)\n");
        print("  reboot     - restart system\n");
        print("  halt       - halt system\n");
    } else if (str_eq(line, "uname")) {
        cmd_uname();
    } else if (str_starts_with(line, "echo ")) {
        print(line + 5);
        print("\n");
    } else if (str_eq(line, "clear")) {
        print("\033[2J\033[H");
    } else if (str_eq(line, "reboot")) {
        cmd_reboot(LINUX_REBOOT_CMD_RESTART);
    } else if (str_eq(line, "halt")) {
        cmd_reboot(LINUX_REBOOT_CMD_HALT);
    } else {
        print("Unknown command: ");
        print(line);
        print("\n");
    }
}

void _start(void) {
    char buf[128];

    print("\nBOGOS BINTED INIT SHELL\n");
    print("Type 'help' for available commands.\n\n");

    for (;;) {
        print("init# ");
        int n = sys_read(0, buf, sizeof(buf) - 1);
        if (n <= 0) {
            syscall0(SYS_pause);
            continue;
        }

        while (n > 0 && (buf[n - 1] == '\n' || buf[n - 1] == '\r')) {
            n--;
        }
        buf[n] = '\0';

        handle_command(buf);
    }
}
