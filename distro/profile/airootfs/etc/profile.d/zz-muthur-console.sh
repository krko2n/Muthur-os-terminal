# Opens the MUTHUR interface after a login on the first screen, which
# /usr/local/lib/muthur/console-login marks with MUTHUR_CONSOLE. However the
# interface ends, what is left is an ordinary shell. The name makes this run
# after the other profile scripts.
[ "${MUTHUR_CONSOLE:-}" = 1 ] || return 0
# The shells inside the interface must not start it again.
unset MUTHUR_CONSOLE
case $- in *i*) ;; *) return 0 ;; esac
[ -t 0 ] && [ -t 1 ] || return 0

# /usr/local/lib/muthur/console leaves this file where MUTHUR's own renderer
# can draw on the screen. The renderer opens the text interface itself where
# it finds that it cannot; when it stops with an error, the text interface is
# opened here.
muthur_gui=""
if [ -e /run/muthur-gui ] && command -v muthur-kms >/dev/null 2>&1; then
    muthur_gui=1
    muthur-kms
    muthur_status=$?
    if [ "$muthur_status" -ne 0 ]; then
        # A GUI that was killed outright leaves a console that shows nothing
        # and takes no keys.
        muthur-kms --reset-console 2>/dev/null
        stty sane 2>/dev/null
        printf '\033[?1049l\033[?2004l\033[?25h\033[0m'
        printf '\n  The MUTHUR GUI stopped with an error (status %s).\n' "$muthur_status"
        printf '  Opening the text interface instead.\n\n'
        muthur shell
        muthur_status=$?
    fi
else
    muthur shell
    muthur_status=$?
fi
if [ "$muthur_status" -eq 0 ] && [ -n "$muthur_gui" ]; then
    printf '\n  MUTHUR is closed. "muthur-kms" opens it again, "muthur shell" its text interface.\n\n'
elif [ "$muthur_status" -eq 0 ]; then
    printf '\n  MUTHUR is closed. "muthur shell" opens it again.\n\n'
else
    # Undo what a program that crashed could not undo itself.
    stty sane 2>/dev/null
    printf '\033[?1049l\033[?2004l\033[?25h\033[0m'
    printf '\n  The MUTHUR interface stopped with an error (status %s).\n' "$muthur_status"
    printf '  This is a plain shell. "muthur shell" tries again.\n\n'
fi
unset muthur_status muthur_gui
