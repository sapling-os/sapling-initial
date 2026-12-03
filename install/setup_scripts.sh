#!/bin/bash

CLEANUP_SCRIPT=cleanup.nsh

ON_IMAGE="on_image.txt"
mdir -i esp.img -b -/ ::/ | tac > "${ON_IMAGE}"

rm -f ${CLEANUP_SCRIPT}

function rm_file() {
    echo "\\root\\bin\\rm ${1}" >> ${CLEANUP_SCRIPT}
}

while IFS= read -r line; do
    PARSED_LINE=${line:2}
    SPLIT=$(echo "${PARSED_LINE:1}" | tr "/" " ")
    TOP="${SPLIT%% *}"

    if [[ "$TOP" == *.kaem ]]; then
        rm_file $PARSED_LINE
    fi

    if [[ -e "stage0-uefi/${TOP}" ]]; then
        rm_file $PARSED_LINE
    fi

    if [ "$TOP" = "tinycc" ]; then
        rm_file $PARSED_LINE
    fi

    if [ "$TOP" = "linux-2.4.26" ]; then
        rm_file $PARSED_LINE
    fi

    if [ "$TOP" = "pnut" ]; then
        rm_file $PARSED_LINE
    fi

done < ${ON_IMAGE}

rm_file "/${CLEANUP_SCRIPT}"

mcopy -i esp.img ${CLEANUP_SCRIPT} ::/
rm ${CLEANUP_SCRIPT}
rm ${ON_IMAGE}
