#!/bin/bash

set -E

qemu-system-x86_64 -M q35 -accel tcg -cpu max -m 4G -net none -nographic -drive if=pflash,format=qcow2,readonly=on,file=firmware/OVMF_CODE_4M.qcow2 -drive if=pflash,format=qcow2,file=firmware/OVMF_VARS_4M.qcow2 -drive file=esp.img,format=raw,if=virtio
