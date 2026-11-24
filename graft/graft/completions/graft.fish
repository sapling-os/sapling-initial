function __graft_complete
    set -l tokens (commandline -opc)
    set -l cur (commandline -ct)
    set -l out (graft --complete $tokens[2..-1] "$cur" 2>/dev/null)

    if contains -- "__FILE__" $out
        __fish_complete_path "$cur"
    else if contains -- "__DIR__" $out
        __fish_complete_directories "$cur"
    else
        printf '%s\n' $out
    end
end
complete -c graft -f -a "(__graft_complete)"
