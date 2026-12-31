# MUTHUR login banner: interactive login shells only, once per session.
case $- in *i*) ;; *) return 0 2>/dev/null || exit 0 ;; esac
[ -n "${MUTHUR_WELCOMED:-}" ] && return 0 2>/dev/null
export MUTHUR_WELCOMED=1

printf '\n'
printf '  M U T H U R   O S\n'
printf '  terminal-only core. no GUI required.\n\n'
if command -v muthur >/dev/null 2>&1; then
  muthur status | sed -n '3,4p;7,8p' | sed 's/^/  /'
  printf '\n  muthur shell      tabs, panes and system panels\n'
  printf '  muthur --help     all commands\n'
  printf '  muthur doctor     check this machine\n'
  printf '  muthur wiki <w>   offline manual\n'
  if [ -e /run/archiso ]; then
    printf '  muthur-install    put MUTHUR OS on a disk\n'
  else
    printf '  muthur-update     update, or take an update back (--undo)\n'
  fi
  printf '  Wi-Fi: iwctl station wlan0 connect "<network name>"\n'
  printf '  Ctrl+Alt+F2: a second, plain login\n\n'
fi
