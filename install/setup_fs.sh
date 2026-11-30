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

	sed -i '/^void\* _saved_memory;$/a\
void* _fork_stack_pointer;\
void* _fork_frame_pointer;' stage0-uefi/posix-runner/posix-runner.c

	sed -i '/^    current_process->saved_brk = current_process->brk;$/i\
    asm("mov_rax,rsp"\
        "mov_[rip+DWORD],rax %GLOBAL__fork_stack_pointer"\
        "mov_[rip+DWORD],rbp %GLOBAL__fork_frame_pointer"\
    );\
' stage0-uefi/posix-runner/posix-runner.c

	sed -i 's/^    current_process->saved_stack_pointer = get_stack();$/    current_process->saved_stack_pointer = _fork_stack_pointer;/' stage0-uefi/posix-runner/posix-runner.c
	sed -i '/^    current_process->saved_stack_pointer;$/d' stage0-uefi/posix-runner/posix-runner.c
	sed -i 's|^    asm("mov_rsp,rax"$|    asm("mov_rbp,[rip+DWORD] %GLOBAL__fork_frame_pointer"\n        "mov_rax,[rip+DWORD] %GLOBAL__fork_stack_pointer"\n        "mov_rsp,rax"|' stage0-uefi/posix-runner/posix-runner.c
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


# attemped speedup by avoiding rebuilding the globals which is O(n^2), still super slow after, so this probably wasn't why it was taking so long but can't hurt now
if ! grep -q assoc-nonstatic mes/module/mescc/compile.scm; then
	patch -d mes -p1 < patches/mes-mescc-speedup.patch
fi
cp patches/mescc-many.scm mes/module/mescc-many.scm

if [ ! -d tinycc ]; then
	git clone --depth 1 -b mes-0.28 https://gitlab.com/janneke/tinycc.git tinycc
	cat > tinycc/config.h <<'EOF'
#define GCC_MAJOR 0
#define GCC_MINOR 0
#define TCC_VERSION "0.9.27"
EOF
	sed -i 's/void \*jmp_buf, void \*top_func/void *p_jmp_buf, void *top_func/' \
		tinycc/libtcc.h

	sed -i "s|set_idnum('\\$', IS_ID); // Activate dollars-in-identifiers always|set_idnum('\$', (parse_flags \& PARSE_FLAG_ASM_FILE) ? 0 : IS_ID);|" \
		tinycc/tccpp.c

	sed -i "s|set_idnum('\\$', s1->dollars_in_identifiers ? IS_ID : 0);|set_idnum('\$', (is_asm \|\| !s1->dollars_in_identifiers) ? 0 : IS_ID);|" \
		tinycc/tccpp.c
fi

if [ ! -d nyacc-1.00.2 ]; then
	curl -L -o nyacc.tar.gz https://download.savannah.nongnu.org/releases/nyacc/nyacc-1.00.2.tar.gz
	tar xf nyacc.tar.gz
	rm nyacc.tar.gz
	sed -i 's/(symbol->string (syntax->datum grammar-symbol))/(symbol->string grammar-symbol)/' \
		nyacc-1.00.2/module/nyacc/lalr.scm
	sed -i 's/(eval f (current-module))/(eval f)/' \
		nyacc-1.00.2/module/nyacc/parse.scm
fi

if [ ! -d linux-2.4.26 ]; then
	# apply bellards tccboot patches
	curl -L -o tccboot.tar.gz https://bellard.org/tcc/tccboot-0.1.tar.gz
	tar xf tccboot.tar.gz tccboot/linux-2.4.26-tcc.patch tccboot/linux-2.4.26-config
	curl -L -o linux-2.4.26.tar.bz2 https://cdn.kernel.org/pub/linux/kernel/v2.4/linux-2.4.26.tar.bz2
	tar xjf linux-2.4.26.tar.bz2
	rm linux-2.4.26.tar.bz2 tccboot.tar.gz
	cd linux-2.4.26
	patch -p1 < ../tccboot/linux-2.4.26-tcc.patch
	cp ../tccboot/linux-2.4.26-config .config
	cp -a include/asm-i386 include/asm
	mkdir -p tcc
	cp ../tcc/* tcc/
	sed -i 's|#include <sysexits.h>|#define EX_OK 0\n#define EX_USAGE 64\n#define EX_DATAERR 65\n#define EX_NOINPUT 66|' \
		drivers/char/conmakehash.c
	ARCH=i386 bash scripts/Configure -d arch/i386/config.in > /dev/null
	printf '#define UTS_RELEASE "2.4.26"\n#define LINUX_VERSION_CODE 132122\n#define KERNEL_VERSION(a,b,c) (((a) << 16) + ((b) << 8) + (c))\n' \
		> include/linux/version.h
	printf '#define UTS_VERSION "#1"\n#define LINUX_COMPILE_BY "tcc"\n#define LINUX_COMPILE_HOST "localhost"\n#define LINUX_COMPILER "tcc"\n' \
		> include/linux/compile.h
	cc -o /tmp/gen_crc32table lib/gen_crc32table.c
	/tmp/gen_crc32table > lib/crc32table.h
	cc -o /tmp/conmakehash drivers/char/conmakehash.c
	/tmp/conmakehash drivers/char/cp437.uni > drivers/char/consolemap_deftbl.c
	rm -f /tmp/gen_crc32table /tmp/conmakehash
	sed -i 's/0x0000000000000000ULL/0ULL/;
		s/0x00009a000000ffffULL/(((unsigned long long)0x9a00 << 32) | 0xffff)/;
		s/0x000092000100ffffULL/(((unsigned long long)0x9200 << 32) | 0x0100ffff)/' \
		arch/i386/kernel/process.c
	sed -i 's/0x100000000ULL/((unsigned long long)1 << 32)/' \
		arch/i386/kernel/setup.c
	find . -type f | awk '
		{ b=$0; sub(/.*\//,"",b); l=tolower(b); k=$0; sub(/[^\/]*$/,l,k)
		  if (k in keep) { if (b==l) { print keep[k]; keep[k]=$0 } else print $0 }
		  else keep[k]=$0 }' | xargs -r rm -f
	cd ..
fi

if [ -e /usr/share/edk2/OvmfX64/OVMF_CODE_4M.qcow2 ]; then
	cp /usr/share/edk2/OvmfX64/OVMF_CODE_4M.qcow2 firmware/
fi

if [ -e /usr/share/edk2/OvmfX64/OVMF_VARS_4M.qcow2 ]; then
	cp /usr/share/edk2/OvmfX64/OVMF_VARS_4M.qcow2 firmware/
fi

truncate -s 4G esp.img
mkfs.vfat -F 32 -n ESP esp.img # Make FAT32 filesystem

# -s for recursive, ::/ means root of the default image (gotta love backwards compatibility)
mcopy -i esp.img startup.nsh ::/
mcopy -i esp.img kaem/* ::/
mcopy -i esp.img *.scm ::/
mcopy -s -i esp.img mes ::/
mcopy -s -i esp.img tinycc ::/
mcopy -i esp.img tcc-test.c ::/tinycc/
mcopy -s -i esp.img nyacc-1.00.2/module ::/nyacc
mcopy -s -i esp.img stage0-uefi/* ::/
mcopy -s -i esp.img linux-2.4.26 ::/
