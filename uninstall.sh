#!/bin/sh
# Takes away what install.sh made on macOS or Linux: the page that starts
# with your session, and the program. Your list of computers and the
# certificate of --https are kept, unless --all is given.

set -eu

ALL=no

usage() {
    cat <<'USAGE'
usage: ./uninstall.sh [--all]

  --all   also your list of computers, the certificate of --https and the log
USAGE
}

while [ $# -gt 0 ]; do
    case "$1" in
        --all) ALL=yes ;;
        -h | --help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
    shift
done

SYSTEM=$(uname -s)
case "$SYSTEM" in
    Darwin) SYSTEM_NAME=macOS ;;
    Linux) SYSTEM_NAME=Linux ;;
    *) echo "uninstall.sh is for macOS and Linux; on Windows use uninstall.ps1" >&2; exit 1 ;;
esac
[ -n "${HOME:-}" ] || { echo "no HOME in the environment" >&2; exit 1; }

# ---- What it says: the same marks and colors as install.sh.

if [ -t 1 ] && [ "${TERM:-dumb}" != dumb ] && [ -z "${NO_COLOR:-}" ]; then
    ESC=$(printf '\033')
    PICTURE="${ESC}[38;2;53;189;180m" KEYS="${ESC}[38;2;233;178;58m"
    STRONG="${ESC}[1m" QUIET="${ESC}[2m" PLAIN="${ESC}[0m"
else
    PICTURE='' KEYS='' STRONG='' QUIET='' PLAIN=''
fi

banner() {
    printf '\n'
    printf '   %s╭──────────────────────┬───────────╮%s\n' "$PICTURE" "$PLAIN"
    printf '   %s│                      │           │%s   %smando%s\n' "$PICTURE" "$PLAIN" "$STRONG" "$PLAIN"
    printf '   %s│                      │           │%s   %s%s%s\n' "$PICTURE" "$PLAIN" "$QUIET" "$1" "$PLAIN"
    printf '   %s╰──────────────────────┴───────────╯%s\n' "$PICTURE" "$PLAIN"
    printf '   %s            ━━━━━━━━━━━━%s\n\n' "$KEYS" "$PLAIN"
}
done_() { printf '   %s✓%s  %s\n' "$PICTURE" "$PLAIN" "$1"; }
kept() { printf '   %s·%s  %s%s%s\n' "$KEYS" "$PLAIN" "$QUIET" "$1" "$PLAIN"; }
then_() { printf '      %s%s%s\n' "$QUIET" "$1" "$PLAIN"; }

# ---- Where things are.

PROGRAM="$HOME/.local/bin/mando"
if [ "$SYSTEM" = Darwin ]; then
    SERVICE="$HOME/Library/LaunchAgents/mando.plist"
    KEPT="$HOME/Library/Application Support/mando"
    LOG="$HOME/Library/Logs/mando.log"
else
    SERVICE="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/mando.service"
    KEPT="${XDG_CONFIG_HOME:-$HOME/.config}/mando"
    LOG=''
fi

banner "Uninstall from $SYSTEM_NAME"

was=no
[ -e "$SERVICE" ] && was=yes
if [ "$SYSTEM" = Darwin ]; then
    launchctl bootout "gui/$(id -u)/mando" 2>/dev/null || true
    rm -f "$SERVICE"
else
    systemctl --user disable --now mando.service 2>/dev/null || true
    rm -f "$SERVICE"
    systemctl --user daemon-reload 2>/dev/null || true
fi
if [ "$was" = yes ]; then
    done_ "The page is stopped, and no longer starts with your session"
else
    done_ "No page was set to start with your session"
fi

if [ -e "$PROGRAM" ]; then
    rm -f "$PROGRAM"
    done_ "Removed $PROGRAM"
else
    done_ "The program was not installed"
fi

if [ "$ALL" = yes ]; then
    if [ -d "$KEPT" ]; then
        rm -rf "$KEPT"
        done_ "Removed your list of computers and the certificate: $KEPT"
    fi
    if [ -n "$LOG" ] && [ -e "$LOG" ]; then
        rm -f "$LOG"
        done_ "Removed the log: $LOG"
    fi
    then_ "Nothing of mando is left but this source."
elif [ -d "$KEPT" ]; then
    kept "Kept: your list of computers and the certificate of --https"
    then_ "$KEPT"
    then_ "To remove them too: ./uninstall.sh --all"
fi
then_ "The monitor keeps the settings it has now."
printf '\n'
