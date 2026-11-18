FS0:

# hex0 compilation and comparison to original hex0-seed.efi
bootstrap-seeds\UEFI\amd64\hex0-seed.efi bootstrap-seeds\UEFI\amd64\hex0.hex0 bootstrap-seeds\UEFI\amd64\hex0-rebuilt.efi

comp bootstrap-seeds\UEFI\amd64\hex0-seed.efi bootstrap-seeds\UEFI\amd64\hex0-rebuilt.efi

if %lasterror% == 0 then
	rm bootstrap-seeds\UEFI\amd64\hex0-rebuilt.efi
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
# In the event of a fresh boot, this file would be detected, it would run, and then kick you back to the boot manager on finish
# It is therefore safer to remove it so a fresh boot instead puts you into the fallback shell
# Can use the newly compiled rm instead of relying on firmware
\amd64\bin\rm.efi \EFI\BOOT\BOOTX64.EFI

cls
echo "DONE!!! May getting to tcc be swift and painless"
