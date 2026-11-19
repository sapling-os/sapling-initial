#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
GRAFT_DIR="$ROOT_DIR/graft"
VM_DIR="${VM_DIR:-$ROOT_DIR/.vm}"

DISK_IMG="$VM_DIR/lfs-target.qcow2"
DISK_SIZE="${DISK_SIZE:-40G}"
RAM="${RAM:-4G}"
CPUS="${CPUS:-4}"
SSH_PORT="${SSH_PORT:-2222}"

GENTOO_BASE_URL="https://distfiles.gentoo.org/releases/amd64/autobuilds/current-install-amd64-minimal"

for cmd in qemu-system-x86_64 qemu-img curl sha256sum make; do
    command -v "$cmd" >/dev/null 2>&1 || { echo "Missing required tool: $cmd" >&2; exit 1; }
done

mkdir -p "$VM_DIR"

make -C "$GRAFT_DIR" package

if [[ -d "$GRAFT_DIR/dist" ]]; then
    SHARE_DIR="$GRAFT_DIR/dist"
else
    SHARE_DIR="$GRAFT_DIR"
fi

LATEST_TXT="$(curl -fsSL "$GENTOO_BASE_URL/latest-install-amd64-minimal.txt")"
ISO_NAME="$(awk '/\.iso/ {sub(".*/", "", $1); print $1; exit}' <<< "$LATEST_TXT")"
ISO_PATH="$VM_DIR/$ISO_NAME"

if [[ ! -f "$ISO_PATH" ]]; then
    echo "Downloading $ISO_NAME..."
    curl -fL "$GENTOO_BASE_URL/$ISO_NAME" -o "$ISO_PATH"
    curl -fsSL "$GENTOO_BASE_URL/$ISO_NAME.sha256" -o "$ISO_PATH.sha256"
    (cd "$VM_DIR" && grep "$ISO_NAME" "$ISO_NAME.sha256" | sha256sum -c -)
fi

if [[ ! -f "$DISK_IMG" ]]; then
    echo "Creating $DISK_SIZE target disk at $DISK_IMG..."
    qemu-img create -f qcow2 "$DISK_IMG" "$DISK_SIZE"
fi

KVM_ARGS=()
if [[ -w /dev/kvm ]]; then
    KVM_ARGS=(-enable-kvm -cpu host)
fi

exec qemu-system-x86_64 \
    "${KVM_ARGS[@]}" \
    -m "$RAM" \
    -smp "$CPUS" \
    -cdrom "$ISO_PATH" \
    -boot d \
    -drive "file=$DISK_IMG,format=qcow2,if=virtio" \
    -virtfs "local,path=$SHARE_DIR,mount_tag=graft,security_model=none,readonly=on" \
    -nic "user,model=virtio-net-pci,hostfwd=tcp::${SSH_PORT}-:22" \
    -display gtk,zoom-to-fit=on
