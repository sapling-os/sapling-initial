#!/bin/bash

RM_STAGE0=rm_stage0.nsh

shopt -s nullglob

function recursive_execute() {
	local executable=$1
	local target=$2
	local out_file=$3

	if [ -d "${target}" ]; then
		# https://unix.stackexchange.com/questions/186214/how-to-match-with-hidden-files-inside-a-directory
		for file in ${target}/{*,.[^.],.??*}; do
			recursive_execute "$1" "$file" "$out_file"
		done
	fi
	echo "${executable} $(echo "${target}" | sed 's/stage0-uefi//')" >> ${out_file}
}

rm -f ${RM_STAGE0}

for file in stage0-uefi/*; do
	recursive_execute '\root\bin\rm' "${file}" "${RM_STAGE0}"

done
echo "\\root\\bin\\rm /${RM_STAGE0}" >> ${RM_STAGE0}

mcopy -i esp.img ${RM_STAGE0} ::/
