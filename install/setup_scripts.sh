#!/bin/bash

CLEANUP_SCRIPT=cleanup.nsh

ESP_MT="${ESP_MT:-esp.img}"

ON_IMAGE="on_image.txt"
rm -f "${ON_IMAGE}"
mdir -i "$ESP_MT" -b -/ ::/ | tac > "${ON_IMAGE}"

rm -f "${CLEANUP_SCRIPT}"

function rm_file() {
    printf '\\root\\bin\\rm %s\n' "${1}" >> "${CLEANUP_SCRIPT}"
}

while IFS= read -r line; do
    PARSED_LINE=${line:2}
    SPLIT="${PARSED_LINE:1}"
    SPLIT="${SPLIT//\// }"
    TOP="${SPLIT%% *}"

    if [[ "$TOP" == *.kaem ]]; then
        rm_file "$PARSED_LINE"
    fi

    if [[ -e "stage0-uefi/${TOP}" ]]; then
        rm_file "$PARSED_LINE"
    fi

    if [ "$TOP" = "tinycc" ]; then
        rm_file "$PARSED_LINE"
    fi

    if [ "$TOP" = "linux-2.4.26" ]; then
        rm_file "$PARSED_LINE"
    fi

    if [ "$TOP" = "pnut" ]; then
        rm_file "$PARSED_LINE"
    fi

done < "${ON_IMAGE}"

rm_file "/${CLEANUP_SCRIPT}"

mcopy -o -i "$ESP_MT" "${CLEANUP_SCRIPT}" ::/
rm -f "${CLEANUP_SCRIPT}"
rm -f "${ON_IMAGE}"
