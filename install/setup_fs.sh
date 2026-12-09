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

# Seed an ext2 initrd template before the source and bootstrap files are
# loaded onto the USB. UEFI compiles /bin/init and fills its reserved inode
# during bootstrap; the host never updates the image after launching QEMU.
INITRD_WORK="$(mktemp -d "${TMPDIR:-/tmp}/sapling-initrd.XXXXXX")"
trap 'rm -rf "$INITRD_WORK"' EXIT
mkdir -p "$INITRD_WORK/root/bin" "$INITRD_WORK/root/dev"
dd if=/dev/urandom of="$INITRD_WORK/root/bin/init" bs=1024 count=256 status=none
dd if=/dev/zero of="$INITRD_WORK/initrd" bs=1M count=8 status=none
if ! mke2fs -q -t ext2 -b 1024 -I 128 -F -d "$INITRD_WORK/root" "$INITRD_WORK/initrd"; then
	echo "could not create the ext2 initrd template" >&2
	exit 1
fi
if ! debugfs -w "$INITRD_WORK/initrd" >/dev/null <<EOF
sif /bin/init mode 0100755
cd /dev
mknod console c 5 1
sif console mode 020666
mknod ttyS0 c 4 64
sif ttyS0 mode 020666
mknod hda b 3 0
sif hda mode 060600
quit
EOF
then
	echo "could not initialize the ext2 initrd template" >&2
	exit 1
fi
INITRD_INODE="$(debugfs -R 'stat /bin/init' "$INITRD_WORK/initrd" 2>/dev/null | sed -n 's/^Inode: \([0-9][0-9]*\).*/\1/p')"
if [[ -z "$INITRD_INODE" ]]; then
	echo "could not find the reserved initrd /bin/init inode" >&2
	exit 1
fi
printf '%s\n' "$INITRD_INODE" > "$INITRD_WORK/initrd.inode"
if ! mcopy -i esp.img "$INITRD_WORK/initrd" ::/initrd ||
	! mcopy -i esp.img "$INITRD_WORK/initrd.inode" ::/initrd.inode; then
	echo "could not add the initrd template to esp.img" >&2
	exit 1
fi
rm -rf "$INITRD_WORK"
trap - EXIT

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

# Keep each source tree listed in the manifest available independently of the
# paths used by the bootstrap scripts.
mmd -i esp.img ::/sources
SOURCE=""
while IFS= read -r line || [[ -n "$line" ]]; do
	if [[ -z "$line" ]]; then
		SOURCE=""
		continue
	fi

	if [[ -z "$SOURCE" ]]; then
		SOURCE="$line"
		if [[ ! "$SOURCE" =~ ^[[:alnum:]_.-]+$ || "$SOURCE" == "." || "$SOURCE" == ".." ]]; then
			echo "invalid source label in sources.txt: $SOURCE" >&2
			exit 1
		fi
		if [[ ! -d "$SOURCE" ]]; then
			echo "source directory for sources.txt entry not found: $SOURCE" >&2
			exit 1
		fi
		mcopy -s -i esp.img "$SOURCE" ::/sources/
	fi
done < sources.txt

bash setup_scripts.sh
