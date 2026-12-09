# One of the goals was to minimize the number of firmware commands used in favor of compiled binaries. Below is a list of all firmware commands used:
# comp
# if
# %lasterror%
# echo (only in the event of an error)
# exit
# cls (not planned in final build, only for testing)

FS0:

if not exists bootstrap-seeds then
	echo "Bootstrap-seeds not found. Please restart installation"
	exit /b 1
endif

# hex0 compilation and comparison to original hex0-seed.efi
bootstrap-seeds\UEFI\amd64\hex0-seed.efi bootstrap-seeds\UEFI\amd64\hex0.hex0 bootstrap-seeds\UEFI\amd64\hex0-rebuilt.efi

comp bootstrap-seeds\UEFI\amd64\hex0-seed.efi bootstrap-seeds\UEFI\amd64\hex0-rebuilt.efi

if %lasterror% == 0 then
else
	echo %lasterror%
	echo "hex0 build mismatch"
	exit /b 1
endif


# Create \EFI\BOOT and compile kaem-optional into it
if not exists \EFI then
	mkdir \EFI
endif

if not exists \EFI\BOOT then
	mkdir \EFI\BOOT
endif

bootstrap-seeds\UEFI\amd64\hex0-seed.efi bootstrap-seeds\UEFI\amd64\kaem-optional.hex0 \EFI\BOOT\BOOTX64.efi

\EFI\BOOT\BOOTX64.efi

# When kaem-optional finishes, it kicks you out to the last shell
# In this case, that is back to this script
# In the event of a fresh boot, \EFI\BOOT\BOOTX64.EFI would be detected and run, and then kick you back to the boot manager on finish
# It is therefore safer to remove it so a fresh boot instead puts you into the fallback shell
# Can use the newly compiled rm instead of relying on firmware
\amd64\bin\rm.efi \EFI\BOOT\BOOTX64.EFI

# Copy compiled binaries
\amd64\bin\mkdir.efi \root
\amd64\bin\mkdir.efi \root\bin
\amd64\bin\cp.efi /amd64/bin/cp.efi /root/bin/cp

\root\bin\cp /amd64/bin/blood-elf.efi /root/bin/blood-elf
\root\bin\cp /amd64/bin/catm.efi /root/bin/catm
\root\bin\cp /amd64/bin/chmod.efi /root/bin/chmod
\root\bin\cp /amd64/bin/get_machine.efi /root/bin/get_machine
\root\bin\cp /amd64/bin/hex2.efi /root/bin/hex2
\root\bin\cp /amd64/bin/kaem.efi /root/bin/kaem
\root\bin\cp /amd64/bin/M1.efi /root/bin/M1
\root\bin\cp /amd64/bin/M2-Mesoplanet.efi /root/bin/M2-Mesoplanet
\root\bin\cp /amd64/bin/M2-Planet.efi /root/bin/M2-Planet
\root\bin\cp /amd64/bin/match.efi /root/bin/match
\root\bin\cp /amd64/bin/mkdir.efi /root/bin/mkdir
\root\bin\cp /amd64/bin/replace.efi /root/bin/replace
\root\bin\cp /amd64/bin/rm.efi /root/bin/rm
\root\bin\cp /amd64/bin/sha256sum.efi /root/bin/sha256sum
\root\bin\cp /amd64/bin/unbz2.efi /root/bin/unbz2
\root\bin\cp /amd64/bin/ungz.efi /root/bin/ungz
\root\bin\cp /amd64/bin/untar.efi /root/bin/untar
\root\bin\cp /amd64/bin/unxz.efi /root/bin/unxz
\root\bin\cp /amd64/bin/wrap.efi /root/bin/wrap

# Build the POSIX runner from the included stage0 source; the seed image does
# not contain a prebuilt posix-runner.efi.
\root\bin\kaem --verbose --strict -f /build_posix_runner.kaem
if %lasterror% == 0 then
else
	echo "Failed to build POSIX runner"
	exit /b 1
endif

# rebuild blood-elf
\root\bin\kaem --verbose -f /build_tools.kaem

cp \budboot\*.h \pnut\portable_libc\include\
# use M2-Planet to build pnut, use pnut to build tcc
\root\bin\kaem --verbose -f /build_pnut.kaem

# Build the Linux init inside UEFI and update the reserved initrd inode.
\root\bin\posix-runner /tinycc/tcc-mes -nostdlib -nostdinc -static /budboot/init.c -o /root/bin/init
if %lasterror% == 0 then
else
	echo "Failed to build Linux init"
	exit /b 1
endif

\root\bin\posix-runner /root/bin/pnut -D target_x86_64_linux -D PNUT_CC=1 -D HAVE_LONG_LONG=1 -I /pnut/portable_libc/include/ /initrd_update.c /pnut/portable_libc/libc.c -o /root/bin/initrd-update
if %lasterror% == 0 then
else
	echo "Failed to build initrd updater"
	exit /b 1
endif

\root\bin\posix-runner /root/bin/initrd-update /initrd /root/bin/init /initrd.inode
if %lasterror% == 0 then
else
	echo "Failed to update initrd"
	exit /b 1
endif

# compile the linux kernel with the new tcc
\root\bin\kaem --verbose -f /kernel_build.kaem

\root\bin\cp /linux /root/

\root\bin\cp /tinycc/tcc-mes /root/bin/
\root\bin\rm /tinycc/tcc-mes

\root\bin\kaem --verbose -f /build_budboot.kaem
\root\bin\cp /budboot/BOOTX64.EFI /EFI/BOOT/BOOTX64.EFI

# cleanup
# Currently takes longer than compiling all of the code so should be removed after binutils is compiled on linux 2.4 and there exists rm -r
#\root\bin\rm /bootstrap-seeds/UEFI/amd64/hex0-rebuilt.efi
#\root\bin\rm /amd64/bin/blood-elf.efi
#\root\bin\rm /amd64/bin/catm.efi
#\root\bin\rm /amd64/bin/chmod.efi
#\root\bin\rm /amd64/bin/cp.efi
#\root\bin\rm /amd64/bin/get_machine.efi
#\root\bin\rm /amd64/bin/hex2.efi
#\root\bin\rm /amd64/bin/kaem.efi
#\root\bin\rm /amd64/bin/M1.efi
#\root\bin\rm /amd64/bin/M2-Mesoplanet.efi
#\root\bin\rm /amd64/bin/M2-Planet.efi
#\root\bin\rm /amd64/bin/match.efi
#\root\bin\rm /amd64/bin/mkdir.efi
#\root\bin\rm /amd64/bin/posix-runner.efi
#\root\bin\rm /amd64/bin/replace.efi
#\root\bin\rm /amd64/bin/rm.efi
#\root\bin\rm /amd64/bin/sha256sum.efi
#\root\bin\rm /amd64/bin/unbz2.efi
#\root\bin\rm /amd64/bin/ungz.efi
#\root\bin\rm /amd64/bin/untar.efi
#\root\bin\rm /amd64/bin/unxz.efi
#\root\bin\rm /amd64/bin/wrap.efi
#\root\bin\rm /amd64/artifact/blood-elf.hex2
#\root\bin\rm /amd64/artifact/blood-elf.M1
#\root\bin\rm /amd64/artifact/catm.efi
#\root\bin\rm /amd64/artifact/cc_amd64-0.hex2
#\root\bin\rm /amd64/artifact/cc_amd64.efi
#\root\bin\rm /amd64/artifact/cc_amd64.hex2
#\root\bin\rm /amd64/artifact/get_machine.hex2
#\root\bin\rm /amd64/artifact/get_machine.M1
#\root\bin\rm /amd64/artifact/hex0.efi
#\root\bin\rm /amd64/artifact/hex1.efi
#\root\bin\rm /amd64/artifact/hex2-0.efi
#\root\bin\rm /amd64/artifact/hex2-1.efi
#\root\bin\rm /amd64/artifact/hex2_linker-1-0.hex2
#\root\bin\rm /amd64/artifact/hex2_linker-1.hex2
#\root\bin\rm /amd64/artifact/hex2_linker-1.M1
#\root\bin\rm /amd64/artifact/hex2_linker-2.hex2
#\root\bin\rm /amd64/artifact/hex2_linker-2.M1
#\root\bin\rm /amd64/artifact/kaem-0.efi
#\root\bin\rm /amd64/artifact/kaem.hex2
#\root\bin\rm /amd64/artifact/kaem.M1
#\root\bin\rm /amd64/artifact/M0.efi
#\root\bin\rm /amd64/artifact/M0.hex2
#\root\bin\rm /amd64/artifact/M1-0.efi
#\root\bin\rm /amd64/artifact/M1-macro-0-0.hex2
#\root\bin\rm /amd64/artifact/M1-macro-0-0.M1
#\root\bin\rm /amd64/artifact/M1-macro-0.hex2
#\root\bin\rm /amd64/artifact/M1-macro-0.M1
#\root\bin\rm /amd64/artifact/M1-macro-1.hex2
#\root\bin\rm /amd64/artifact/M1-macro-1.M1
#\root\bin\rm /amd64/artifact/M2-0-0.hex2
#\root\bin\rm /amd64/artifact/M2-0-0.M1
#\root\bin\rm /amd64/artifact/M2-0.c
#\root\bin\rm /amd64/artifact/M2-0.hex2
#\root\bin\rm /amd64/artifact/M2-0.M1
#\root\bin\rm /amd64/artifact/M2-1.hex2
#\root\bin\rm /amd64/artifact/M2-1.M1
#\root\bin\rm /amd64/artifact/M2-Mesoplanet-1.hex2
#\root\bin\rm /amd64/artifact/M2-Mesoplanet-1.M1
#\root\bin\rm /amd64/artifact/M2.efi
#cleanup.nsh

\root\bin\rm startup.nsh
reset -c
