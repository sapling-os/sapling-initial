#!/bin/bash

set -E

cp firmware/OVMF_VARS_4M.qcow2 .
qemu-system-x86_64 -M q35 -accel kvm -cpu host -m 8G -net none -nographic -drive if=pflash,format=qcow2,readonly=on,file=firmware/OVMF_CODE_4M.qcow2 -drive if=pflash,format=qcow2,file=OVMF_VARS_4M.qcow2 -drive file=esp.img,format=raw,if=virtio -s -debugcon file:ovmf.log -global isa-debugcon.iobase=0x402
rm OVMF_VARS_4M.qcow2
