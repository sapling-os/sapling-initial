#!/bin/bash

set -E

cp install/firmware/OVMF_VARS_4M.qcow2 /tmp/OVMF_VARS_4M.qcow2
qemu-system-x86_64 -M q35 -accel tcg -cpu max -m 4G -net none -nographic -drive if=pflash,format=qcow2,readonly=on,file=firmware/OVMF_CODE_4M.qcow2 -drive if=pflash,format=qcow2,file=/tmp/OVMF_VARS_4M.qcow2 -drive file=esp.img,format=raw,if=virtio
rm /tmp/OVMF_VARS_4M.qcow2
