#compdef graft
_graft() {
    local cur="${words[$CURRENT]}"
    local -a matches
    local out
    out=$(graft --complete "${(@)words[2,$CURRENT]}" 2>/dev/null)

    if [[ "$out" == "__FILE__" ]]; then
        _files
    elif [[ "$out" == "__DIR__" ]]; then
        _directories
    else
        matches=(${(f)out})
        compadd -a matches
        [[ "$cur" == */* || "$cur" == .* ]] && _files -g '*.graft'
    fi
}
compdef _graft graft
