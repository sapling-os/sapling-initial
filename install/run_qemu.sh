#!/bin/bash

set -E

cp firmware/OVMF_VARS_4M.qcow2 .
qemu-system-x86_64 -M q35 -accel kvm -cpu host -m 4G -net none -nographic -drive if=pflash,format=qcow2,readonly=on,file=firmware/OVMF_CODE_4M.qcow2 -drive if=pflash,format=qcow2,file=OVMF_VARS_4M.qcow2 -drive file=esp.img,format=raw,if=virtio
rm OVMF_VARS_4M.qcow2
