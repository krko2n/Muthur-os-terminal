# Opens the MUTHUR interface after a login on the first screen, which
# /usr/local/lib/muthur/console-login marks with MUTHUR_CONSOLE. However the
# interface ends, what is left is an ordinary shell. The name makes this run
# after the other profile scripts.
[ "${MUTHUR_CONSOLE:-}" = 1 ] || return 0
# The shells inside the interface must not start it again.
unset MUTHUR_CONSOLE
case $- in *i*) ;; *) return 0 ;; esac
[ -t 0 ] && [ -t 1 ] || return 0

muthur shell
muthur_status=$?
if [ "$muthur_status" -eq 0 ]; then
    printf '\n  MUTHUR is closed. "muthur shell" opens it again.\n\n'
else
    # Undo what a program that crashed could not undo itself.
    stty sane 2>/dev/null
    printf '\033[?1049l\033[?2004l\033[?25h\033[0m'
    printf '\n  The MUTHUR interface stopped with an error (status %s).\n' "$muthur_status"
    printf '  This is a plain shell. "muthur shell" tries again.\n\n'
fi
unset muthur_status
