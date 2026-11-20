#!/bin/bash
set -E

rm -rf esp.img

if [ ! -d stage0-uefi ]; then
	git clone --recursive https://codeberg.org/stikonas/stage0-uefi.git

	sed -i 's/int extract_field(char\* file_data, int position, int length)/long extract_field(char* file_data, long position, long length)/' stage0-uefi/posix-runner/posix-runner.c
	sed -i 's/    int entry_point = extract_field(raw_elf, 24, 8);/    long entry_point = extract_field(raw_elf, 24, 8);/' stage0-uefi/posix-runner/posix-runner.c
	sed -i 's/    int header_table = extract_field(raw_elf, 32, 8);/    long header_table = extract_field(raw_elf, 32, 8);/' stage0-uefi/posix-runner/posix-runner.c
	sed -i 's/    int base_address = extract_field(raw_elf, header_table + 0x10, 8);/    long base_address = extract_field(raw_elf, header_table + 0x10, 8);/' stage0-uefi/posix-runner/posix-runner.c
	sed -i 's/        int rval;/        long rval;/' stage0-uefi/posix-runner/posix-runner.c
	sed -i 's/^int sys_brk/long sys_brk/' stage0-uefi/posix-runner/posix-runner.c
	sed -i 's/for (; \*e != 0; e += sizeof(char \*))/for (; *e != 0; e += 1)/' stage0-uefi/posix-runner/posix-runner.c
	sed -i 's/    current->program.address = file_data;/    current->program.address = load_at_base(file_data, file_size);/' stage0-uefi/posix-runner/posix-runner.c
	sed -i '/^int load_elf(FILE\* file_in, struct process\* current)$/i\
void* load_at_base(char* file_data, int file_size)\
{\
    long header_table = extract_field(file_data, 32, 8);\
    long base_address = extract_field(file_data, header_table + 0x10, 8);\
    int pages = (file_size + 0xFFF) / 0x1000;\
    void* image = base_address;\
    __uefi_4(0, 2, pages, \&image, _system->boot_services->allocate_pages);\
    memset(base_address, 0, pages * 0x1000);\
    memcpy(base_address, file_data, file_size);\
    free(file_data);\
    return base_address;\
}' stage0-uefi/posix-runner/posix-runner.c
fi

if [ ! -d mes ]; then
	# fix to always pull latest version at some point?
	curl -L -o mes.tar.gz https://ftp.gnu.org/gnu/mes/mes-0.28.tar.gz
	tar xf mes.tar.gz
	mv mes-0.28 mes
	rm mes.tar.gz
	echo '#undef SYSTEM_LIBC' > mes/include/mes/config.h
	echo '#define MES_VERSION "0.28"' >> mes/include/mes/config.h
fi

if [ -e /usr/share/edk2/OvmfX64/OVMF_CODE_4M.qcow2 ]; then
	cp /usr/share/edk2/OvmfX64/OVMF_CODE_4M.qcow2 firmware/
fi

if [ -e /usr/share/edk2/OvmfX64/OVMF_VARS_4M.qcow2 ]; then
	cp /usr/share/edk2/OvmfX64/OVMF_VARS_4M.qcow2 firmware/
fi

truncate -s 4G esp.img # Skip on actual box - disk partition already has a size
mkfs.vfat -F 32 -n ESP esp.img # Make FAT32 filesystem

# -s for recursive, ::/ means root of the default image (gotta love backwards compatibility)
mcopy -i esp.img startup.nsh ::/
mcopy -i esp.img kaem/* ::/
mcopy -i esp.img *.scm ::/
mcopy -s -i esp.img mes ::/
mcopy -s -i esp.img stage0-uefi/* ::/
