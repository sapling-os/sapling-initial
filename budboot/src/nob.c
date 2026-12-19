#define NOB_IMPLEMENTATION
#define NOB_REBUILD_URSELF(binary_path, source_path) "tcc", "-o", binary_path, source_path
#include "nob.h"

#include <stdio.h>
#include <string.h>

static bool build_all(Nob_Cmd *cmd) {
    if (!nob_mkdir_if_not_exists("build")) return false;
    if (!nob_mkdir_if_not_exists("build/initrd_root")) return false;
    if (!nob_mkdir_if_not_exists("build/initrd_root/bin")) return false;
    if (!nob_mkdir_if_not_exists("build/initrd_root/dev")) return false;
    if (!nob_mkdir_if_not_exists("esp")) return false;
    if (!nob_mkdir_if_not_exists("esp/EFI")) return false;
    if (!nob_mkdir_if_not_exists("esp/EFI/BOOT")) return false;
    if (!nob_mkdir_if_not_exists("boot_starting_point")) return false;

    if (nob_file_exists("boot_starting_point/end_state") <= 0) {
        nob_cmd_append(cmd, "unzip", "-o",
                       "boot_starting_point.zip",
                       "-d", "boot_starting_point");
        if (!nob_cmd_run_sync_and_reset(cmd)) return false;
    }

    nob_cmd_append(cmd, "tcc", "-Wall",
                   "-o", "build/patch_subsystem", "src/patch_subsystem.c");
    if (!nob_cmd_run_sync_and_reset(cmd)) return false;

    nob_cmd_append(cmd, "x86_64-win32-tcc", "-nostdlib", "-Isrc/",
                   "-o", "build/BOOTX64.EFI", "src/boot.c");
    if (!nob_cmd_run_sync_and_reset(cmd)) return false;

    nob_cmd_append(cmd, "./build/patch_subsystem", "build/BOOTX64.EFI");
    if (!nob_cmd_run_sync_and_reset(cmd)) return false;

    if (!nob_copy_file("build/BOOTX64.EFI", "esp/EFI/BOOT/BOOTX64.EFI")) return false;

    if (!nob_copy_file("boot_starting_point/end_state/root/linux", "esp/linux")) return false;

    nob_cmd_append(cmd, "i386-tcc", "-Wall", "-nostdlib", "-static",
                   "src/init.c", "-o", "build/init");
    if (!nob_cmd_run_sync_and_reset(cmd)) return false;

    nob_cmd_append(cmd, "cp", "-a",
                   "boot_starting_point/end_state/root/bin/.",
                   "build/initrd_root/bin/");
    if (!nob_cmd_run_sync_and_reset(cmd)) return false;

    if (!nob_copy_file("build/init", "build/initrd_root/bin/init")) return false;

    nob_cmd_append(cmd, "chmod", "0755", "build/initrd_root/bin/init");
    if (!nob_cmd_run_sync_and_reset(cmd)) return false;

    nob_cmd_append(cmd, "dd", "if=/dev/zero", "of=esp/initrd",
                   "bs=1M", "count=8", "status=none");
    if (!nob_cmd_run_sync_and_reset(cmd)) return false;

    nob_cmd_append(cmd, "mke2fs", "-q", "-t", "ext2", "-F",
                   "-d", "build/initrd_root", "esp/initrd");
    if (!nob_cmd_run_sync_and_reset(cmd)) return false;

    nob_cmd_append(cmd, "sh", "-c",
        "debugfs -w esp/initrd << 'EOF'\n"
        "cd /dev\n"
        "mknod console c 5 1\n"
        "sif console mode 020666\n"
        "mknod ttyS0 c 4 64\n"
        "sif ttyS0 mode 020666\n"
        "mknod tty0 c 4 0\n"
        "sif tty0 mode 020666\n"
        "mknod hda b 3 0\n"
        "sif hda mode 060600\n"
        "mknod hda1 b 3 1\n"
        "sif hda1 mode 060600\n"
        "mknod sda b 8 0\n"
        "sif sda mode 060600\n"
        "mknod sda1 b 8 1\n"
        "sif sda1 mode 060600\n"
        "quit\n"
        "EOF"
    );
    if (!nob_cmd_run_sync_and_reset(cmd)) return false;

    if (nob_file_exists("build/OVMF_VARS_4M.qcow2") <= 0) {
        if (!nob_copy_file("../install/firmware/OVMF_VARS_4M.qcow2",
                           "build/OVMF_VARS_4M.qcow2")) {
            return false;
        }
    }

    return true;
}

int main(int argc, char **argv) {
    NOB_GO_REBUILD_URSELF(argc, argv);
    remove("nob.old");

    Nob_Cmd cmd = {0};
    const char *subcmd = (argc > 1) ? argv[1] : NULL;

    if (subcmd && strcmp(subcmd, "clean") == 0) {
        nob_cmd_append(&cmd, "rm", "-rf", "build", "esp", "nob", "nob.old", "boot_starting_point");
        return nob_cmd_run_sync_and_reset(&cmd) ? 0 : 1;
    }

    if (!build_all(&cmd)) return 1;

    if (subcmd && strcmp(subcmd, "run") == 0) {
        nob_cmd_append(&cmd, "qemu-system-x86_64",
            "-machine", "pc",
            "-m", "4G",
            "-enable-kvm",
            "-cpu", "host",
            "-no-reboot",
            "-drive", "if=pflash,format=qcow2,readonly=on,file=../install/firmware/OVMF_CODE_4M.qcow2",
            "-drive", "if=pflash,format=qcow2,file=build/OVMF_VARS_4M.qcow2",
            "-drive", "format=raw,file=fat:rw:esp/",
            "-serial", "stdio",
        );
        if (!nob_cmd_run_sync_and_reset(&cmd)) return 1;
    }

    return 0;
}
