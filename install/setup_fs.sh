#!/bin/bash
set -E

rm -rf esp.img

truncate -s 4G esp.img
mkfs.vfat -F 32 -n ESP esp.img # Make FAT32 filesystem

bash pull_sources.sh

# pull_sources.sh skips directories that already exist, so refresh the local
# budboot copy every time.
rm -rf budboot
cp -r ../budboot/src budboot
rm -f budboot/nob.c budboot/nob.h

if [ -e /usr/share/edk2/OvmfX64/OVMF_CODE_4M.qcow2 ]; then
	cp /usr/share/edk2/OvmfX64/OVMF_CODE_4M.qcow2 firmware/
fi

if [ -e /usr/share/edk2/OvmfX64/OVMF_VARS_4M.qcow2 ]; then
	cp /usr/share/edk2/OvmfX64/OVMF_VARS_4M.qcow2 firmware/
fi

# -s for recursive, ::/ means root of the default image (gotta love backwards compatibility)
mcopy -i esp.img startup.nsh ::/
mcopy -i esp.img kaem/* ::/
mcopy -s -i esp.img tinycc ::/
mmd -i esp.img ::/pnut
mcopy -i esp.img pnut/pnut.c pnut/x86.c pnut/exe.c pnut/elf.c pnut/env.c pnut/debug.c ::/pnut/
mcopy -s -i esp.img pnut/portable_libc ::/pnut/
mcopy -s -i esp.img stage0-uefi/* ::/
mcopy -s -i esp.img linux-2.4.26 ::/
mcopy -s -i esp.img budboot ::/

bash setup_scripts.sh
