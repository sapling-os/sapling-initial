#!/bin/bash
set -Eeuo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

fail() {
	printf "%s\n" "$*" >&2
	exit 1
}

IMAGE=esp.img
BUILD=0
SHOW_ALL=0
ASSUME_YES=0
DRY_RUN=0
ELEVATED=0
TARGET=""
UEFI_SHELL=""
NO_UEFI_SHELL=0
SHELL_FILE=""
SHELL_SOURCE=""
SHELL_TMP=""
SHELL_RAW=""
SEVENZ=""

ORIGINAL_ARGS=("$@")

cleanup() {
	[[ -z "$SHELL_TMP" ]] || rm -f "$SHELL_TMP"
	[[ -z "$SHELL_RAW" ]] || rm -f "$SHELL_RAW"
}
trap cleanup EXIT

usage() {
	cat <<EOF
Usage: $(basename "$0") [options]

Prepare esp.img and write it to a USB disk. All data on the target disk is
destroyed.

Options:
  -b, --build        rebuild esp.img with setup_fs.sh before writing
  -a, --all          list all disks, not just USB/removable ones
  -y, --yes          do not ask for the confirmation phrase
  -n, --dry-run      show what would be written without changing anything
  -d, --device DEV   write to DEV instead of showing the selection menu
  --uefi-shell PATH  use absolute PATH as the UEFI Shell instead of extracting it
  --no-uefi-shell    do not add a UEFI Shell to the USB
  -h, --help         show this help

When esp.img does not exist it is built automatically. The target disk must
be at least as large as esp.img (4 GiB); space beyond the image is left
unallocated. The script asks for sudo if it is not already running as root.

By default a UEFI Shell is extracted from the locally installed OVMF firmware
and copied to /shellx64.efi; no network access is used. Use --uefi-shell to
provide a signed or custom shell, or --no-uefi-shell to skip it.
EOF
}

while [[ $# -gt 0 ]]; do
	case "$1" in
	-b|--build) BUILD=1; shift ;;
	-a|--all) SHOW_ALL=1; shift ;;
	-y|--yes) ASSUME_YES=1; shift ;;
	-n|--dry-run) DRY_RUN=1; shift ;;
	-d|--device)
		[[ $# -ge 2 ]] || fail "missing argument for $1"
		TARGET="$2"
		shift 2
		;;
	--uefi-shell)
		[[ $# -ge 2 ]] || fail "missing argument for $1"
		[[ "$2" == /* ]] || fail "--uefi-shell requires an absolute path"
		[[ -f "$2" ]] || fail "UEFI shell not found: $2"
		UEFI_SHELL="$2"
		NO_UEFI_SHELL=0
		shift 2
		;;
	--no-uefi-shell) NO_UEFI_SHELL=1; UEFI_SHELL=""; shift ;;
	--elevated) ELEVATED=1; shift ;;
	-h|--help) usage; exit 0 ;;
	*) echo "unknown option: $1" >&2; usage >&2; exit 1 ;;
	esac
done

if [[ $ELEVATED -eq 0 && $EUID -ne 0 && $DRY_RUN -eq 0 ]]; then
	command -v sudo >/dev/null || fail "This script must run as root to write to a disk."
	echo "Administrator privileges are required; re-running with sudo..."
	exec sudo bash "$SCRIPT_DIR/${BASH_SOURCE[0]##*/}" --elevated "${ORIGINAL_ARGS[@]}"
fi

if [[ $BUILD -eq 1 || ! -f "$IMAGE" ]]; then
	echo "Preparing $IMAGE..."
	if [[ $EUID -eq 0 && -n "${SUDO_USER:-}" && "$SUDO_USER" != "root" ]]; then
		# Keep the image and mount artifacts owned by the invoking user.
		sudo -u "$SUDO_USER" -- bash setup_fs.sh
	else
		bash setup_fs.sh
	fi
fi

[[ -f "$IMAGE" ]] || fail "$IMAGE not found; run with --build"
command -v lsblk >/dev/null || fail "lsblk is required (install util-linux)"
IMG_BYTES=$(stat -c %s "$IMAGE")

# Protect both the running system and the disk containing this checkout.
backing_disk() {
	local src parent
	src="$(findmnt -n -o SOURCE --target "$1" 2>/dev/null || true)"
	src="${src%%\[*}" # btrfs subvolume suffix
	[[ -b "$src" ]] || return 0
	src="$(readlink -f "$src")"
	parent="$(lsblk -dn -o PKNAME "$src" | head -n1)"
	if [[ -n "$parent" ]]; then
		echo "$parent"
	elif [[ "$(lsblk -dn -o TYPE "$src")" == disk ]]; then
		basename "$src"
	fi
}
ROOT_DISK="$(backing_disk /)"
SCRIPT_DISK="$(backing_disk "$SCRIPT_DIR")"

device_is_usb() {
	local path="$1"
	local tran rm
	tran="$(lsblk -dn -o TRAN "$path" 2>/dev/null | tr -d '[:space:]')"
	rm="$(lsblk -dn -o RM "$path" 2>/dev/null | tr -d '[:space:]')"
	[[ "$tran" == "usb" || "$rm" == "1" ]]
}

device_bytes() {
	blockdev --getsize64 "$1" 2>/dev/null || printf '0'
}

describe_device() {
	local path="$1"
	local size model mount_state
	size="$(lsblk -dn -o SIZE "$path" 2>/dev/null | tr -d '[:space:]')"
	model="$(lsblk -dn -o MODEL "$path" 2>/dev/null | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')"
	[[ -n "$model" ]] || model="unknown model"
	mount_state=""
	if [[ -n "$(lsblk -ln -o MOUNTPOINT "$path" 2>/dev/null | sed '/^$/d')" ]]; then
		mount_state=", mounted"
	fi
	printf '%s  %s  %s%s' "$path" "${size:-?}" "$model" "$mount_state"
}

is_efi_application() {
	local file="$1"
	local description

	[[ -s "$file" ]] || return 1
	[[ "$(head -c 2 "$file" 2>/dev/null)" == "MZ" ]] || return 1
	if command -v file >/dev/null 2>&1; then
		description="$(file -b "$file" 2>/dev/null || true)"
		[[ "$description" == *"EFI"* && "$description" == *"application"* ]] || return 1
	fi
	return 0
}

extract_shell_from_firmware() {
	local firmware="$1"
	local output="$2"
	local entry

	[[ -n "$SEVENZ" ]] || return 1
	if ! entry="$("$SEVENZ" l "$firmware" 2>/dev/null | awk '/VOLUME\/Shell\/.*\.efi$/ { if (entry == "") entry = $NF } END { print entry }')"; then
		return 1
	fi
	[[ -n "$entry" ]] || return 1
	if ! "$SEVENZ" x -so "$firmware" "$entry" > "$output" 2>/dev/null; then
		return 1
	fi
	is_efi_application "$output"
}

resolve_uefi_shell() {
	local packaged_shell="/usr/share/edk2-shell/x64/Shell.efi"
	local candidate firmware
	local candidates=(
		/usr/share/{edk2/x64,edk2-ovmf/x64,ovmf/x64,OVMF}/OVMF{,_CODE}.4m.fd
		/usr/share/{OVMF,ovmf}/OVMF_CODE_4M.fd
		"$SCRIPT_DIR/firmware/OVMF_CODE_4M.qcow2"
	)
	[[ $NO_UEFI_SHELL -eq 0 ]] || return 0
	if [[ -n "$UEFI_SHELL" ]]; then
		is_efi_application "$UEFI_SHELL" || fail "Not a valid EFI application: $UEFI_SHELL"
		SHELL_FILE="$UEFI_SHELL"
	elif is_efi_application "$packaged_shell"; then
		SHELL_FILE="$packaged_shell"
	fi
	if [[ -n "$SHELL_FILE" ]]; then
		SHELL_SOURCE="$SHELL_FILE"
		return 0
	fi

	SEVENZ="$(command -v 7z || command -v 7za || true)"
	if command -v pacman >/dev/null 2>&1; then
		while IFS= read -r candidate; do
			[[ -f "$candidate" ]] && candidates+=("$candidate")
		done < <(pacman -Ql edk2-ovmf 2>/dev/null | awk '{print $2}' | grep -E '/OVMF.*\.(fd|qcow2)$' || true)
	fi

	if [[ -n "$SEVENZ" ]]; then
		SHELL_TMP="$(mktemp "${TMPDIR:-/tmp}/sapling-shell.XXXXXX")"
		for candidate in "${candidates[@]}"; do
			[[ -f "$candidate" ]] || continue
			firmware="$candidate"
			if [[ "$candidate" == *.qcow2 ]]; then
				command -v qemu-img >/dev/null || continue
				[[ -n "$SHELL_RAW" ]] || SHELL_RAW="$(mktemp "${TMPDIR:-/tmp}/sapling-ovmf.XXXXXX")"
				qemu-img convert -O raw "$candidate" "$SHELL_RAW" 2>/dev/null || continue
				firmware="$SHELL_RAW"
			fi
			if extract_shell_from_firmware "$firmware" "$SHELL_TMP"; then
				SHELL_FILE="$SHELL_TMP"
				SHELL_SOURCE="$candidate"
				return 0
			fi
		done
	fi

	echo "Could not find a UEFI Shell to install on the USB." >&2
	echo "Provide one with --uefi-shell PATH, or use --no-uefi-shell." >&2
	if [[ -z "$SEVENZ" ]]; then
		echo "7z is required to extract the shell from OVMF (install p7zip)." >&2
	fi
	exit 1
}

resolve_uefi_shell
if [[ -n "$SHELL_FILE" ]] && ! command -v mcopy >/dev/null 2>&1; then
	fail "mcopy is required to add the UEFI Shell (install mtools)."
fi

if [[ -z "$TARGET" ]]; then
	DEV_PATHS=()
	DEV_LABELS=()

	while read -r name type; do
		[[ "$type" == "disk" ]] || continue
		[[ -n "$name" ]] || continue
		path="/dev/$name"
		[[ "$name" != "$ROOT_DISK" && "$name" != "$SCRIPT_DISK" ]] || continue
		usb=0
		device_is_usb "$path" && usb=1
		[[ $SHOW_ALL -eq 1 || $usb -eq 1 ]] || continue

		label="$(describe_device "$path")"
		[[ $usb -eq 1 ]] && label="$label  [USB]"
		bytes="$(device_bytes "$path")"
		if [[ "$bytes" != "0" && $bytes -lt $IMG_BYTES ]]; then
			label="$label  [too small for $IMAGE]"
		fi

		DEV_PATHS+=("$path")
		DEV_LABELS+=("$label")
	done < <(lsblk -dn -o NAME,TYPE)

	if [[ ${#DEV_PATHS[@]} -eq 0 ]]; then
		echo "No usable disks found." >&2
		[[ $SHOW_ALL -eq 0 ]] && echo "Try --all to list all disks." >&2
		exit 1
	fi

	echo "Select the disk to overwrite:"
	PS3="Device number: "
	select choice in "${DEV_LABELS[@]}"; do
		if [[ -n "${choice:-}" ]]; then
			TARGET="${DEV_PATHS[$((REPLY - 1))]}"
			break
		fi
		echo "Invalid selection." >&2
	done
fi

[[ -b "$TARGET" ]] || fail "$TARGET is not a block device."
TYPE="$(lsblk -dn -o TYPE "$TARGET" 2>/dev/null || true)"
[[ "$TYPE" == disk || "$TYPE" == loop ]] || fail "$TARGET is not a whole disk (type: ${TYPE:-unknown})."
name="$(basename "$(readlink -f "$TARGET")")"
[[ "$name" != "$ROOT_DISK" ]] || fail "Refusing to overwrite $TARGET because it contains /."
[[ "$name" != "$SCRIPT_DISK" ]] || fail "Refusing to overwrite $TARGET because this checkout is on it."

TARGET_BYTES="$(device_bytes "$TARGET")"
if [[ "$TARGET_BYTES" != "0" && $TARGET_BYTES -lt $IMG_BYTES ]]; then
	fail "$TARGET is smaller than $IMAGE ($TARGET_BYTES < $IMG_BYTES bytes)."
fi

echo
echo "Target: $(describe_device "$TARGET")"
echo "Image:  $IMAGE ($IMG_BYTES bytes)"
if [[ -n "$SHELL_FILE" ]]; then
	echo "Shell:  $SHELL_SOURCE -> /shellx64.efi"
else
	echo "Shell:  disabled"
fi
echo "This will permanently erase all data on $TARGET."
if [[ $ASSUME_YES -ne 1 ]]; then
	read -r -p "Type $TARGET to confirm: " answer
	[[ "$answer" == "$TARGET" ]] || fail "Aborted."
fi

if [[ $DRY_RUN -eq 1 ]]; then
	echo "Dry run: would wipe and write $IMAGE to $TARGET."
	if [[ -n "$SHELL_FILE" ]]; then
		echo "Dry run: would add the UEFI Shell as /shellx64.efi."
	else
		echo "Dry run: no UEFI Shell would be added."
	fi
	exit 0
fi

while read -r node fstype; do
	[[ "$fstype" == "swap" ]] || continue
	echo "Disabling swap on /dev/$node"
	swapoff "/dev/$node"
done < <(lsblk -ln -o NAME,FSTYPE "$TARGET")

while read -r mountpoint; do
	[[ -n "$mountpoint" ]] || continue
	echo "Unmounting $mountpoint"
	if ! umount "$mountpoint"; then
		fail "Could not unmount $mountpoint; close anything using it and try again."
	fi
done < <(lsblk -ln -o MOUNTPOINT "$TARGET")

echo "Clearing old partition and filesystem signatures..."
if command -v wipefs >/dev/null 2>&1; then
	wipefs -a "$TARGET"
else
	dd if=/dev/zero of="$TARGET" bs=1M count=10 status=none
fi
if command -v partprobe >/dev/null 2>&1; then
	partprobe "$TARGET" >/dev/null 2>&1 || true
fi

echo "Writing $IMAGE to $TARGET..."
dd if="$IMAGE" of="$TARGET" bs=4M status=progress conv=fsync
sync
blockdev --flushbufs "$TARGET" 2>/dev/null || true
if command -v partprobe >/dev/null 2>&1; then
	partprobe "$TARGET" >/dev/null 2>&1 || true
fi

if [[ -n "$SHELL_FILE" ]]; then
	echo "Adding UEFI Shell as /shellx64.efi..."
	if ! mcopy -o -i "${TARGET}@@1048576" "$SHELL_FILE" ::/shellx64.efi; then
		fail "Failed to add the UEFI Shell to the USB."
	fi
	sync
	blockdev --flushbufs "$TARGET" 2>/dev/null || true
fi

echo "Verifying..."
if ! cmp -n 1048576 "$IMAGE" "$TARGET"; then
	fail "Verification failed: the boot area does not match $IMAGE."
fi
if command -v mtype >/dev/null 2>&1; then
	if ! mtype -i "${TARGET}@@1048576" ::/startup.nsh >/dev/null 2>&1; then
		echo "Warning: could not read /startup.nsh back from the FAT partition." >&2
	fi
	if [[ -n "$SHELL_FILE" ]] &&
		! mtype -i "${TARGET}@@1048576" ::/shellx64.efi | cmp -s - "$SHELL_FILE"; then
		echo "Warning: could not verify /shellx64.efi on the FAT partition." >&2
	fi
fi

echo "Done. Boot from $TARGET in UEFI mode to run the bootstrap."
if [[ -n "$SHELL_FILE" ]]; then
	cat <<'EOF'

First boot from GRUB:
  grub> search --file --set=root /shellx64.efi
  grub> chainloader /shellx64.efi
  grub> boot

Then in the UEFI Shell (if startup.nsh doesn't run):
  Shell> map -r
  Shell> FSx:
  Shell> startup.nsh

After bootstrap, boot \EFI\BOOT\BOOTX64.EFI normally.
EOF
else
	echo "No UEFI Shell was added; run /startup.nsh with your own shell."
fi
