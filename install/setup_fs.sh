#!/bin/bash
set -E

rm -rf esp.img

if [ ! -d stage0-uefi ]; then
	git clone --recursive https://codeberg.org/stikonas/stage0-uefi.git
fi

if [ -e /usr/share/edk2/OvmfX64/OVMF_CODE_4M.qcow2 ]; then
	cp /usr/share/edk2/OvmfX64/OVMF_CODE_4M.qcow2 firmware/
fi

if [ -e /usr/share/edk2/OvmfX64/OVMF_VARS_4M.qcow2 ]; then
	cp /usr/share/edk2/OvmfX64/OVMF_VARS_4M.qcow2 firmware/
fi

cp startup.nsh stage0-uefi/

truncate -s 4G esp.img # Skip on actual box - disk partition already has a size
mkfs.vfat -F 32 -n ESP esp.img # Make FAT32 filesystem

# -s for recursive, ::/ means root of the default image (gotta love backwards compatibility)
mcopy -s -i esp.img stage0-uefi/* ::/
