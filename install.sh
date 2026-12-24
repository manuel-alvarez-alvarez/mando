#!/bin/sh
# Installs mando for your user on macOS or Linux: gets the program,
# puts it in ~/.local/bin and makes the page start with your session
# (a LaunchAgent on macOS, a systemd unit of your user on Linux).
# No administrator is asked. uninstall.sh takes all of it away again.

set -eu

BIND=ask
HTTPS=no
HTTP_PORT=80
HTTPS_PORT=443

usage() {
    cat <<'USAGE'
usage: ./install.sh [--bind host|lan|all] [--https] [--http-port N] [--https-port N]

  --bind host      the page for this computer alone
  --bind lan       also for the devices of your local network
  --bind all       for every network this computer is on, and any caller
                   The page has no password: lan and all let others change
                   the monitor. Without --bind the installer asks.
  --https          the page over HTTPS, with a certificate that this computer
                   makes; plain HTTP then leads to it
  --http-port N    in place of 80
  --https-port N   in place of 443; turns --https on

To take it away: ./uninstall.sh
USAGE
}

# A port given on the command line, or the end of the script.
port() {
    case "$1" in
        '' | *[!0-9]*) echo "'$1' is not a port" >&2; exit 2 ;;
    esac
    if [ "$1" -lt 1 ] || [ "$1" -gt 65535 ]; then
        echo "'$1' is not a port" >&2
        exit 2
    fi
}

while [ $# -gt 0 ]; do
    case "$1" in
        --bind)
            case "${2:-}" in
                host | lan | all) BIND=$2 ;;
                *) echo "--bind takes host, lan or all" >&2; exit 2 ;;
            esac
            shift
            ;;
        --http-port)
            port "${2:-}"
            HTTP_PORT=$2
            shift
            ;;
        --https-port)
            port "${2:-}"
            HTTPS_PORT=$2
            HTTPS=yes
            shift
            ;;
        --https) HTTPS=yes ;;
        -h | --help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
    shift
done

if [ "$HTTPS" = yes ] && [ "$HTTP_PORT" = "$HTTPS_PORT" ]; then
    echo "HTTP and HTTPS need a port each" >&2
    exit 2
fi
# The port and the scheme of the page; the port that the scheme implies is not written.
if [ "$HTTPS" = yes ]; then
    SCHEME=https PORT=$HTTPS_PORT AT=":$HTTPS_PORT"
    [ "$PORT" = 443 ] && AT=''
else
    SCHEME=http PORT=$HTTP_PORT AT=":$HTTP_PORT"
    [ "$PORT" = 80 ] && AT=''
fi

SYSTEM=$(uname -s)
case "$SYSTEM" in
    Darwin) SYSTEM_NAME=macOS ;;
    Linux) SYSTEM_NAME=Linux ;;
    *) echo "install.sh is for macOS and Linux; on Windows use install.ps1" >&2; exit 1 ;;
esac

# ---- What the installer says. The two colors are the page's: the picture
# and the keyboard. No color, and nothing that moves, where the output is
# not a terminal that shows it.

if [ -t 1 ] && [ "${TERM:-dumb}" != dumb ] && [ -z "${NO_COLOR:-}" ]; then
    ESC=$(printf '\033')
    PICTURE="${ESC}[38;2;53;189;180m" KEYS="${ESC}[38;2;233;178;58m" BAD="${ESC}[38;2;255;148;121m"
    STRONG="${ESC}[1m" QUIET="${ESC}[2m" PLAIN="${ESC}[0m"
    LIVE=yes
else
    PICTURE='' KEYS='' BAD='' STRONG='' QUIET='' PLAIN=''
    LIVE=no
fi

# The screen of the page, split in two, and its keyboard under it.
banner() {
    printf '\n'
    printf '   %s╭──────────────────────┬───────────╮%s\n' "$PICTURE" "$PLAIN"
    printf '   %s│                      │           │%s   %smando%s\n' "$PICTURE" "$PLAIN" "$STRONG" "$PLAIN"
    printf '   %s│                      │           │%s   %s%s%s\n' "$PICTURE" "$PLAIN" "$QUIET" "$1" "$PLAIN"
    printf '   %s╰──────────────────────┴───────────╯%s\n' "$PICTURE" "$PLAIN"
    printf '   %s            ━━━━━━━━━━━━%s\n\n' "$KEYS" "$PLAIN"
}
done_() { printf '   %s✓%s  %s\n' "$PICTURE" "$PLAIN" "$1"; }
warn() { printf '   %s!%s  %s\n' "$KEYS" "$PLAIN" "$1"; }
fail() { printf '   %s✗%s  %s\n' "$BAD" "$PLAIN" "$1"; }
# The lines under a mark: what to do about it.
then_() {
    printf '%s\n' "$1" | while IFS= read -r line; do
        printf '      %s%s%s\n' "$QUIET" "$line" "$PLAIN"
    done
}
stop() {
    printf '\n'
    exit 1
}

# Runs a command that takes time, with a sign that it still works. What the
# command says is kept in $SAID, for the case that it fails.
SAID=''
work() {
    label=$1
    shift
    said=$(mktemp "${TMPDIR:-/tmp}/mando.XXXXXX")
    if [ "$LIVE" = no ]; then
        printf '   …  %s\n' "$label"
        status=0
        "$@" >"$said" 2>&1 || status=$?
    else
        "$@" >"$said" 2>&1 &
        child=$!
        trap 'kill "$child" 2>/dev/null; printf "\r\033[K\n"; rm -f "$said"; exit 130' INT TERM
        began=$(date +%s)
        turn=0
        while kill -0 "$child" 2>/dev/null; do
            case $((turn % 10)) in
                0) mark='⠋' ;; 1) mark='⠙' ;; 2) mark='⠹' ;; 3) mark='⠸' ;; 4) mark='⠼' ;;
                5) mark='⠴' ;; 6) mark='⠦' ;; 7) mark='⠧' ;; 8) mark='⠇' ;; *) mark='⠏' ;;
            esac
            printf '\r   %s%s%s  %s  %s%ss%s\033[K' "$KEYS" "$mark" "$PLAIN" "$label" "$QUIET" "$(($(date +%s) - began))" "$PLAIN"
            turn=$((turn + 1))
            sleep 0.1
        done
        status=0
        wait "$child" || status=$?
        trap - INT TERM
        printf '\r\033[K'
    fi
    SAID=$(cat "$said")
    rm -f "$said"
    return "$status"
}

# A frame around the addresses of the page. Each line: a label and an address.
card() {
    title=$1
    lines=$2
    wide=0
    while IFS='|' read -r label address; do
        [ ${#address} -gt "$wide" ] && wide=${#address}
    done <<LINES
$lines
LINES
    rule=$(printf '%*s' $((wide + 19 - ${#title})) '' | sed 's/ /─/g')
    printf '   %s╭─ %s%s%s%s %s╮%s\n' "$QUIET" "$PLAIN$STRONG" "$title" "$PLAIN" "$QUIET" "$rule" "$PLAIN"
    while IFS='|' read -r label address; do
        printf '   %s│%s  %-16s  %s%s%s%*s  %s│%s\n' "$QUIET" "$PLAIN" "$label" "$PICTURE" "$address" "$PLAIN" $((wide - ${#address})) '' "$QUIET" "$PLAIN"
    done <<LINES
$lines
LINES
    rule=$(printf '%*s' $((wide + 22)) '' | sed 's/ /─/g')
    printf '   %s╰%s╯%s\n' "$QUIET" "$rule" "$PLAIN"
}

# ---- Where things go.

HERE=$(cd "$(dirname "$0")" && pwd)
PROGRAM="$HOME/.local/bin/mando"
AGENT="$HOME/Library/LaunchAgents/mando.plist"
UNIT="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/mando.service"

# ---- The service of each system.

service_stop() {
    if [ "$SYSTEM" = Darwin ]; then
        launchctl bootout "gui/$(id -u)/mando" 2>/dev/null || true
        rm -f "$AGENT"
    else
        systemctl --user disable --now mando.service 2>/dev/null || true
        rm -f "$UNIT"
        systemctl --user daemon-reload 2>/dev/null || true
    fi
}

escaped() {
    printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'
}

# The arguments of the service, one a line.
arguments() {
    printf '%s\n' serve --bind "$BIND" --http-port "$HTTP_PORT"
    [ "$HTTPS" = yes ] && printf '%s\n' --https --https-port "$HTTPS_PORT"
    return 0
}

service_start() {
    if [ "$SYSTEM" = Darwin ]; then
        log=$(escaped "$HOME/Library/Logs/mando.log")
        mkdir -p "$(dirname "$AGENT")"
        # The session of the user, not the system: the picture link belongs to it.
        {
            printf '%s\n' '<?xml version="1.0" encoding="UTF-8"?>'
            printf '%s\n' '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">'
            printf '%s\n' '<plist version="1.0">' '<dict>'
            printf '%s\n' '  <key>Label</key><string>mando</string>'
            printf '%s\n' '  <key>ProgramArguments</key>' '  <array>'
            printf '    <string>%s</string>\n' "$(escaped "$PROGRAM")"
            arguments | while IFS= read -r one; do
                printf '    <string>%s</string>\n' "$one"
            done
            printf '%s\n' '  </array>'
            printf '%s\n' '  <key>RunAtLoad</key><true/>' '  <key>KeepAlive</key><true/>'
            printf '%s\n' '  <key>ThrottleInterval</key><integer>5</integer>'
            printf '  <key>StandardOutPath</key><string>%s</string>\n' "$log"
            printf '  <key>StandardErrorPath</key><string>%s</string>\n' "$log"
            printf '%s\n' '</dict>' '</plist>'
        } >"$AGENT"
        launchctl bootstrap "gui/$(id -u)" "$AGENT"
    else
        mkdir -p "$(dirname "$UNIT")"
        {
            printf '%s\n' '[Unit]'
            printf '%s\n' 'Description=mando: the page that controls the monitor'
            printf '%s\n' 'After=network-online.target' ''
            printf '%s\n' '[Service]'
            printf 'ExecStart="%s" %s\n' "$PROGRAM" "$(arguments | tr '\n' ' ' | sed 's/ $//')"
            printf '%s\n' 'Restart=on-failure' 'RestartSec=5' ''
            printf '%s\n' '[Install]' 'WantedBy=default.target'
        } >"$UNIT"
        systemctl --user daemon-reload
        systemctl --user enable mando.service >/dev/null 2>&1
        systemctl --user restart mando.service
    fi
}

# ---- Small questions to the system.

# Whether something listens on a port of this computer.
listens() {
    if command -v nc >/dev/null 2>&1; then
        nc -z 127.0.0.1 "$1" >/dev/null 2>&1
    else
        curl -sk -m 1 -o /dev/null "http://127.0.0.1:$1/" 2>/dev/null || curl -sk -m 1 -o /dev/null "https://127.0.0.1:$1/" 2>/dev/null
    fi
}

# Whether the page answers on this computer, and as this program. Over HTTPS
# the certificate is not checked here: this computer made it a moment ago.
answers() {
    curl -sk -m 2 "$SCHEME://127.0.0.1:$PORT/api/computers" 2>/dev/null | grep -q '"computers"'
}

# The service needs a moment to open its port.
comes_up() {
    tries=0
    while [ "$tries" -lt 20 ]; do
        sleep 0.3
        answers && return 0
        tries=$((tries + 1))
    done
    return 1
}

# The address of this computer on its network.
address() {
    if [ "$SYSTEM" = Darwin ]; then
        card=$(route -n get default 2>/dev/null | sed -n 's/.*interface: //p')
        # The way out can be a tunnel, which has no address of the network.
        for one in $card en0 en1; do
            ipconfig getifaddr "$one" 2>/dev/null && return 0
        done
        return 1
    else
        ip -4 route get 192.0.2.1 2>/dev/null | sed -n 's/.* src \([0-9.]*\).*/\1/p'
    fi
}

# ---- Where the program comes from. Today: built from this source. Later: a
# release downloaded from GitHub, with its attestation checked before
# anything is installed (`gh attestation verify`). Whatever the way, this
# step leaves the path of a program that runs in BUILT, or stops.

program_from_source() {
    CARGO=$(command -v cargo 2>/dev/null || true)
    [ -z "$CARGO" ] && [ -x "$HOME/.cargo/bin/cargo" ] && CARGO="$HOME/.cargo/bin/cargo"
    BUILT="$HERE/target/release/mando"
    if [ -n "$CARGO" ] && [ -f "$HERE/Cargo.toml" ]; then
        if ! work "Building the program from its source" "$CARGO" build --release --manifest-path "$HERE/Cargo.toml"; then
            fail "The program did not build."
            then_ "$SAID"
            stop
        fi
        done_ "The program is built from its source"
    elif [ -x "$BUILT" ]; then
        warn "Rust is not here: the program built before is installed as it is."
    elif [ -x "$HERE/mando" ]; then
        BUILT="$HERE/mando"
    else
        fail "There is no program to install, and no Rust to build it."
        then_ "Install Rust from https://rustup.rs and run this again."
        stop
    fi
}

# ---- Install.

banner "Install on $SYSTEM_NAME"

command -v curl >/dev/null 2>&1 || {
    fail "curl is missing: the installer asks the page with it."
    stop
}

program_from_source

if shown=$("$BUILT" status 2>&1); then
    input=$(printf '%s' "$shown" | sed -n 's/.*"main":"\([^"]*\)".*/\1/p')
    done_ "The monitor answers: it shows ${input:-something that could not be read}"
else
    warn "The monitor does not answer yet. The page is installed all the same."
    then_ "$shown"
    then_ "Check the cable to the monitor; \`mando status\` tries again."
fi

if [ "$BIND" = ask ]; then
    BIND=host
    if [ -t 0 ]; then
        printf '   %s?%s  Who may use the page? It has no password.\n' "$KEYS" "$PLAIN"
        printf '        %s1%s  this computer alone\n' "$STRONG" "$PLAIN"
        printf '        %s2%s  the devices of your local network\n' "$STRONG" "$PLAIN"
        printf '        %s3%s  anyone who reaches this computer, on any network\n' "$STRONG" "$PLAIN"
        printf '      %s[1]%s ' "$QUIET" "$PLAIN"
        read -r answer || answer=''
        case "$answer" in
            2 | lan) BIND=lan ;;
            3 | all) BIND=all ;;
        esac
    fi
fi

service_stop
PORTS=$HTTP_PORT
[ "$HTTPS" = yes ] && PORTS="$HTTPS_PORT $HTTP_PORT"
for one in $PORTS; do
    if listens "$one"; then
        fail "Something else listens on port $one already."
        if [ "$one" = "$HTTP_PORT" ]; then
            then_ "Stop it, or choose another: ./install.sh --http-port 8080"
        else
            then_ "Stop it, or choose another: ./install.sh --https-port 8443"
        fi
        stop
    fi
done

# A running program cannot be written over, but its name can be given to a new file.
mkdir -p "$(dirname "$PROGRAM")"
cp "$BUILT" "$PROGRAM.new"
mv -f "$PROGRAM.new" "$PROGRAM"
done_ "The program is at $PROGRAM"

if [ "$SYSTEM" = Linux ]; then
    # From which port on a program of a user may listen.
    open_from=$(cat /proc/sys/net/ipv4/ip_unprivileged_port_start 2>/dev/null || echo 1024)
    lowest=$HTTP_PORT
    [ "$HTTPS" = yes ] && [ "$HTTPS_PORT" -lt "$lowest" ] && lowest=$HTTPS_PORT
    if [ "$open_from" -gt "$lowest" ]; then
        warn "Linux keeps the ports under $open_from for the administrator."
        then_ "The page will not start until you open them, once:"
        then_ "  echo net.ipv4.ip_unprivileged_port_start=80 | sudo tee /etc/sysctl.d/50-low-ports.conf"
        then_ "  sudo sysctl --system && systemctl --user restart mando"
        then_ "Or run this again with other ports: --http-port 8080 --https-port 8443"
    fi
fi

if out=$(service_start 2>&1); then
    if [ "$SYSTEM" = Darwin ]; then
        done_ "It starts with your session: a LaunchAgent of your user"
    else
        done_ "It starts with your session: a systemd unit of your user"
    fi
else
    fail "The service could not be made."
    then_ "$out"
    stop
fi

if [ "$SYSTEM" = Linux ]; then
    # Without it the units of a user stop when the user's last session ends,
    # and do not start at boot before a login.
    me=$(id -un)
    lingers() { loginctl show-user "$me" -p Linger 2>/dev/null | grep -q 'yes$'; }
    # Without a question for a password: where it needs one, the owner is told the command.
    lingers || loginctl --no-ask-password enable-linger "$me" >/dev/null 2>&1 || true
    if ! lingers; then
        warn "One step is left to you."
        then_ "It runs now, but stops when you log out, and does not start at boot."
        then_ "For that, once:  sudo loginctl enable-linger $me"
    fi
fi

if ! work "Waiting for the page" comes_up; then
    fail "The page does not answer."
    if [ "$SYSTEM" = Darwin ]; then
        then_ "See $HOME/Library/Logs/mando.log"
    else
        then_ "See: journalctl --user -u mando -n 20"
    fi
    stop
fi
done_ "The page answers"

printf '\n'
lines="This computer|$SCHEME://127.0.0.1$AT/"
if [ "$BIND" != host ]; then
    # The program answers for the name mando.local itself.
    here=$(address || true)
    lines="$lines
Your network|$SCHEME://mando.local$AT/
|$SCHEME://${here:-<the address of this computer>}$AT/"
fi
card "Open it" "$lines"
printf '\n'
case "$BIND" in
    host) then_ "Only this computer. For your network: ./install.sh --bind lan" ;;
    lan) then_ "No password: anyone on your network can change the monitor." ;;
    all)
        then_ "No password: anyone who reaches this computer can change the monitor,"
        then_ "from the internet too if your router lets them in."
        ;;
esac
if [ "$HTTPS" = yes ]; then
    then_ "An address typed with http:// leads to https://."
    then_ "A browser warns until its device trusts this computer's certificate:"
    then_ "pass the warning once, then Settings, Install as an app, in the page."
fi
then_ "To take it away: ./uninstall.sh"
printf '\n'
