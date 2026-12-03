#!/bin/bash

WORKING=""
SKIP=0

while IFS= read -r line; do 
    if [ -z "$WORKING" ] && [ ! -z "$line" ]; then
        WORKING="$line"
        SKIP=0
        if [ -d "$WORKING" ]; then
            SKIP=1
        fi
        continue
    fi

    if [ -z "$line" ]; then
        WORKING=""
    fi

    if [ "$SKIP" -eq 0 ]; then
        bash -c "$line"
    fi
done < sources.txt
