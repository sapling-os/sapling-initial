#!/bin/bash
set -Eeuo pipefail

SCRIPT_PATH="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
SCRIPT_DIR="$(dirname "$SCRIPT_PATH")"
cd "$SCRIPT_DIR"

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
	if [[ -n "$SHELL_TMP" ]]; then
		rm -f "$SHELL_TMP"
	fi
	if [[ -n "$SHELL_RAW" ]]; then
		rm -f "$SHELL_RAW"
	fi
	return 0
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
		if [[ $# -lt 2 ]]; then
			echo "missing argument for $1" >&2
			exit 1
		fi
		TARGET="$2"
		shift 2
		;;
	--uefi-shell)
		if [[ $# -lt 2 ]]; then
			echo "missing argument for $1" >&2
			exit 1
		fi
		if [[ "$2" != /* ]]; then
			echo "--uefi-shell requires an absolute path" >&2
			exit 1
		fi
		if [[ ! -f "$2" ]]; then
			echo "UEFI shell not found: $2" >&2
			exit 1
		fi
		UEFI_SHELL="$2"
		NO_UEFI_SHELL=0
		shift 2
		;;
	--no-uefi-shell)
		NO_UEFI_SHELL=1
		UEFI_SHELL=""
		shift
		;;
	--elevated) ELEVATED=1; shift ;;
	-h|--help) usage; exit 0 ;;
	*) echo "unknown option: $1" >&2; usage >&2; exit 1 ;;
	esac
done

if [[ $ELEVATED -eq 0 ]]; then
	if [[ $EUID -ne 0 && $DRY_RUN -eq 0 ]]; then
		if ! command -v sudo >/dev/null 2>&1; then
			echo "This script must run as root to write to a disk." >&2
			exit 1
		fi
		echo "Administrator privileges are required; re-running with sudo..."
		exec sudo bash "$SCRIPT_PATH" --elevated "${ORIGINAL_ARGS[@]}"
	fi
	ELEVATED=1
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

if [[ ! -f "$IMAGE" ]]; then
	echo "$IMAGE not found; run with --build" >&2
	exit 1
fi
if ! command -v lsblk >/dev/null 2>&1; then
	echo "lsblk is required (install util-linux)" >&2
	exit 1
fi

IMG_BYTES=$(stat -c %s "$IMAGE")

ROOT_SRC="$(findmnt -n -o SOURCE / 2>/dev/null || true)"
ROOT_SRC="${ROOT_SRC%%\[*}" # strip btrfs subvolume suffix
if [[ -n "$ROOT_SRC" ]]; then
	ROOT_SRC="$(readlink -f "$ROOT_SRC" 2>/dev/null || printf '%s' "$ROOT_SRC")"
fi
ROOT_DISK=""
if [[ -n "$ROOT_SRC" && -b "$ROOT_SRC" ]]; then
	ROOT_DISK="$(lsblk -dn -o PKNAME "$ROOT_SRC" 2>/dev/null | head -n1 || true)"
	if [[ -z "$ROOT_DISK" && "$(lsblk -dn -o TYPE "$ROOT_SRC" 2>/dev/null)" == "disk" ]]; then
		ROOT_DISK="$(basename "$ROOT_SRC")"
	fi
fi

# Refuse to overwrite the disk that holds this checkout.
SCRIPT_SRC="$(findmnt -n -o SOURCE --target "$SCRIPT_DIR" 2>/dev/null || true)"
SCRIPT_SRC="${SCRIPT_SRC%%\[*}"
SCRIPT_DISK=""
if [[ -n "$SCRIPT_SRC" && -b "$SCRIPT_SRC" ]]; then
	SCRIPT_DISK="$(lsblk -dn -o PKNAME "$SCRIPT_SRC" 2>/dev/null | head -n1 || true)"
	if [[ -z "$SCRIPT_DISK" && "$(lsblk -dn -o TYPE "$SCRIPT_SRC" 2>/dev/null)" == "disk" ]]; then
		SCRIPT_DISK="$(basename "$SCRIPT_SRC")"
	fi
fi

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
	local candidates=()
	local candidate

	if [[ $NO_UEFI_SHELL -eq 1 ]]; then
		return 0
	fi

	if [[ -n "$UEFI_SHELL" ]]; then
		if ! is_efi_application "$UEFI_SHELL"; then
			echo "Not a valid UEFI EFI application: $UEFI_SHELL" >&2
			exit 1
		fi
		SHELL_FILE="$UEFI_SHELL"
		SHELL_SOURCE="$UEFI_SHELL"
		return 0
	fi

	if [[ -f "$packaged_shell" ]] && is_efi_application "$packaged_shell"; then
		SHELL_FILE="$packaged_shell"
		SHELL_SOURCE="$packaged_shell"
		return 0
	fi

	SEVENZ="$(command -v 7z 2>/dev/null || command -v 7za 2>/dev/null || true)"

	for candidate in \
		/usr/share/edk2/x64/OVMF.4m.fd \
		/usr/share/edk2/x64/OVMF_CODE.4m.fd \
		/usr/share/edk2-ovmf/x64/OVMF.4m.fd \
		/usr/share/edk2-ovmf/x64/OVMF_CODE.4m.fd \
		/usr/share/ovmf/x64/OVMF.4m.fd \
		/usr/share/ovmf/x64/OVMF_CODE.4m.fd \
		/usr/share/OVMF/OVMF.4m.fd \
		/usr/share/OVMF/OVMF_CODE.4m.fd \
		/usr/share/OVMF/OVMF_CODE_4M.fd \
		/usr/share/ovmf/OVMF_CODE_4M.fd \
		"$SCRIPT_DIR/firmware/OVMF_CODE_4M.qcow2"; do
		[[ -f "$candidate" ]] && candidates+=("$candidate")
	done

	if command -v pacman >/dev/null 2>&1; then
		while IFS= read -r candidate; do
			[[ -f "$candidate" ]] && candidates+=("$candidate")
		done < <(pacman -Ql edk2-ovmf 2>/dev/null | awk '{print $2}' | grep -E '/OVMF.*\.(fd|qcow2)$' || true)
	fi

	if [[ ${#candidates[@]} -gt 0 && -n "$SEVENZ" ]]; then
		SHELL_TMP="$(mktemp "${TMPDIR:-/tmp}/sapling-shell.XXXXXX")"
		for candidate in "${candidates[@]}"; do
			if [[ "$candidate" == *.qcow2 ]]; then
				command -v qemu-img >/dev/null 2>&1 || continue
				SHELL_RAW="$(mktemp "${TMPDIR:-/tmp}/sapling-ovmf.XXXXXX")"
				if qemu-img convert -O raw "$candidate" "$SHELL_RAW" 2>/dev/null &&
					extract_shell_from_firmware "$SHELL_RAW" "$SHELL_TMP"; then
					SHELL_FILE="$SHELL_TMP"
					SHELL_SOURCE="$candidate"
					rm -f "$SHELL_RAW"
					SHELL_RAW=""
					return 0
				fi
				rm -f "$SHELL_RAW"
				SHELL_RAW=""
			elif extract_shell_from_firmware "$candidate" "$SHELL_TMP"; then
				SHELL_FILE="$SHELL_TMP"
				SHELL_SOURCE="$candidate"
				return 0
			fi
		done
		rm -f "$SHELL_TMP"
		SHELL_TMP=""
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
	echo "mcopy is required to add the UEFI Shell (install mtools)." >&2
	exit 1
fi

if [[ -z "$TARGET" ]]; then
	DEV_PATHS=()
	DEV_LABELS=()

	while read -r name type; do
		[[ "$type" == "disk" ]] || continue
		[[ -n "$name" ]] || continue
		path="/dev/$name"
		if [[ -n "$ROOT_DISK" && "$name" == "$ROOT_DISK" ]]; then
			continue
		fi
		if [[ -n "$SCRIPT_DISK" && "$name" == "$SCRIPT_DISK" ]]; then
			continue
		fi
		usb=0
		if device_is_usb "$path"; then
			usb=1
		fi
		if [[ $SHOW_ALL -eq 0 && $usb -eq 0 ]]; then
			continue
		fi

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
else
	if [[ ! -b "$TARGET" ]]; then
		echo "$TARGET is not a block device." >&2
		exit 1
	fi
	TYPE="$(lsblk -dn -o TYPE "$TARGET" 2>/dev/null || true)"
	if [[ "$TYPE" != "disk" && "$TYPE" != "loop" ]]; then
		echo "$TARGET is not a whole disk (type: ${TYPE:-unknown})." >&2
		exit 1
	fi
	if [[ -n "$ROOT_DISK" && "$(basename "$TARGET")" == "$ROOT_DISK" ]]; then
		echo "Refusing to overwrite $TARGET because it contains /." >&2
		exit 1
	fi
	if [[ -n "$SCRIPT_DISK" && "$(basename "$TARGET")" == "$SCRIPT_DISK" ]]; then
		echo "Refusing to overwrite $TARGET because this checkout is on it." >&2
		exit 1
	fi
fi

TARGET_BYTES="$(device_bytes "$TARGET")"
if [[ "$TARGET_BYTES" != "0" && $TARGET_BYTES -lt $IMG_BYTES ]]; then
	echo "$TARGET is smaller than $IMAGE ($TARGET_BYTES < $IMG_BYTES bytes)." >&2
	exit 1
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
	if [[ "$answer" != "$TARGET" ]]; then
		echo "Aborted." >&2
		exit 1
	fi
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
		echo "Could not unmount $mountpoint; close anything using it and try again." >&2
		exit 1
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
		echo "Failed to add the UEFI Shell to the USB." >&2
		exit 1
	fi
	sync
	blockdev --flushbufs "$TARGET" 2>/dev/null || true
fi

echo "Verifying..."
if ! cmp -n 1048576 "$IMAGE" "$TARGET"; then
	echo "Verification failed: the boot area does not match $IMAGE." >&2
	exit 1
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
