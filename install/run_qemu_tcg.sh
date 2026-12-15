#!/bin/bash

set -E

cp firmware/OVMF_VARS_4M.qcow2 .
qemu-system-x86_64 -M pc -accel tcg -cpu max -m 4G -net none -serial stdio -drive if=pflash,format=qcow2,readonly=on,file=firmware/OVMF_CODE_4M.qcow2 -drive if=pflash,format=qcow2,file=OVMF_VARS_4M.qcow2 -drive file=esp.img,format=raw,if=ide
rm OVMF_VARS_4M.qcow2
