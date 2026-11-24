_graft_complete() {
    local cur="${COMP_WORDS[COMP_CWORD]}"
    local out
    out=$(graft --complete "${COMP_WORDS[@]:1:COMP_CWORD}" 2>/dev/null)

    if [[ "$out" == "__FILE__" ]]; then
        COMPREPLY=($(compgen -f -- "$cur"))
    elif [[ "$out" == "__DIR__" ]]; then
        COMPREPLY=($(compgen -d -- "$cur"))
    else
        COMPREPLY=($(compgen -W "$out" -- "$cur"))
        if [[ "$cur" == */* || "$cur" == .* ]]; then
            COMPREPLY+=($(compgen -f -X '!*.graft' -- "$cur"))
        fi
    fi
}
complete -o filenames -F _graft_complete graft
