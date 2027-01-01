#!/bin/sh
# Installs mando for your user on macOS or Linux: gets the program
# (the released one, checked; or built from this source), puts it in
# ~/.local/bin and makes the page start with your session
# (a LaunchAgent on macOS, a systemd unit of your user on Linux).
# No administrator is asked. uninstall.sh takes all of it away again.

set -eu

BIND=ask
HTTPS=no
HTTP_PORT=80
HTTPS_PORT=443
SOURCE=no
VERSION=latest
ATTESTATION=auto
# Where the releases are. Another value is for a copy of the project.
REPO=${MANDO_REPO:-manuel-alvarez-alvarez/mando}
case "$REPO" in
    */*/* | */ | /* | ../* | */.. | *[!0-9A-Za-z._/-]* | '')
        echo "MANDO_REPO must be owner/repo" >&2
        exit 2
        ;;
    */*) ;;
    *)
        echo "MANDO_REPO must be owner/repo" >&2
        exit 2
        ;;
esac

usage() {
    cat <<'USAGE'
usage: ./install.sh [--bind host|lan|all] [--https] [--http-port N] [--https-port N]
                    [--version V] [--from-source] [--attestation auto|require|skip]

  --bind host      the page for this computer alone
  --bind lan       also for the devices of your local network
  --bind all       for every network this computer is on, and any caller
                   The page has no password: lan and all let others change
                   the monitor. Without --bind the installer asks.
  --https          the page over HTTPS, with a certificate that this computer
                   makes; plain HTTP then leads to it
  --http-port N    in place of 80
  --https-port N   in place of 443; turns --https on

The program is the released one for this computer, downloaded from GitHub
and installed only if its SHA-256 is the one the release states. Where
there is none to download, it is built from this source.

  --version V      that release (0.2.0 or v0.2.0) in place of the latest
  --from-source    build from this source, download nothing
  --attestation    GitHub's signed statement that the program was built by
                   the project's release workflow:
                     auto     checked where GitHub's gh is here and logged in
                     require  no install without that check
                     skip     the SHA-256 alone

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
        --from-source) SOURCE=yes ;;
        --version)
            case "${2:-}" in
                '' | *[!0-9A-Za-z.-]*) echo "--version takes a version, like 0.2.0" >&2; exit 2 ;;
                v*) VERSION=$2 ;;
                *) VERSION="v$2" ;;
            esac
            shift
            ;;
        --attestation)
            case "${2:-}" in
                auto | require | skip) ATTESTATION=$2 ;;
                *) echo "--attestation takes auto, require or skip" >&2; exit 2 ;;
            esac
            shift
            ;;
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

# The folder of the source: the one this script is in. Piped into a shell
# (curl ... | sh) the script is in no folder, and the one it was started in
# is not its source: whatever lies there is neither built nor installed.
HERE=''
case "$0" in
    install.sh | */install.sh) [ -f "$0" ] && HERE=$(cd "$(dirname "$0")" && pwd) ;;
esac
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

systemd_escaped() {
    printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/%/%%/g'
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
            # Nothing here waits for the network: a service of the user cannot,
            # and the program follows the addresses by itself.
            printf '%s\n' 'Description=mando: the page that controls the monitor' ''
            printf '%s\n' '[Service]'
            printf 'ExecStart="%s" %s\n' "$(systemd_escaped "$PROGRAM")" "$(arguments | tr '\n' ' ' | sed 's/ $//')"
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

# ---- Where the program comes from: the release for this computer, or this
# source. Whatever the way, the step leaves the path of a program that runs
# in BUILT, or stops.
#
# A downloaded program is installed only if its SHA-256 is the one in the
# SHA256SUMS of its release. That catches a damaged or swapped file; it does
# not catch someone who can change the release itself, since the sums come
# from the same place. The attestation does: it is signed by GitHub for the
# release workflow of the project, on its main branch, and `gh` checks it
# against keys that the release does not hold.

# The name of the released program for this computer.
target() {
    case "$(uname -s) $(uname -m)" in
        'Darwin arm64') echo aarch64-apple-darwin ;;
        'Darwin x86_64') echo x86_64-apple-darwin ;;
        'Linux x86_64') echo x86_64-unknown-linux-gnu ;;
        'Linux aarch64' | 'Linux arm64') echo aarch64-unknown-linux-gnu ;;
        *) return 1 ;;
    esac
}

# Over HTTPS and nothing else, also where the address leads on.
fetch() {
    curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL --retry 2 -m 300 -o "$2" "$1"
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    else
        shasum -a 256 "$1" | cut -d ' ' -f 1
    fi
}

# The tag of the newest release: where the address of "latest" leads.
latest() {
    led=$(curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL -m 20 -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest" 2>/dev/null) || return 1
    led=${led##*/releases/tag/}
    # A version and nothing else: it goes into an address and onto the screen.
    case "$led" in
        *[!0-9A-Za-z.-]*) return 1 ;;
        v[0-9]*) printf '%s' "$led" ;;
        *) return 1 ;;
    esac
}

# Checks the attestation of a downloaded file, or stops. Leaves in ATTESTED
# what was done, for the line that tells it.
attest() {
    ATTESTED='its attestation was not asked for'
    [ "$ATTESTATION" = skip ] && return 0
    if ! command -v gh >/dev/null 2>&1 || ! gh auth status >/dev/null 2>&1; then
        if [ "$ATTESTATION" = require ]; then
            fail "The attestation cannot be checked: that takes GitHub's gh, logged in."
            then_ "Install it from https://cli.github.com and run \`gh auth login\`."
            stop
        fi
        ATTESTED="its attestation was not checked, which takes GitHub's gh, logged in"
        return 0
    fi
    if ! work "Checking its attestation" gh attestation verify "$1" --repo "$REPO" \
        --signer-workflow "$REPO/.github/workflows/release.yml" --source-ref refs/heads/main --deny-self-hosted-runners; then
        fail "GitHub does not attest that this program was built by the project. Nothing is installed."
        then_ "$(printf '%s\n' "$SAID" | tail -n 6)"
        then_ "A release of a private project may have no attestation: --attestation skip
installs on the SHA-256 alone, and --from-source builds it here."
        stop
    fi
    ATTESTED='GitHub attests that the release workflow of the project built it'
}

# NO_RELEASE says why, when there is nothing to download.
program_from_release() {
    if ! goal=$(target); then
        NO_RELEASE="no program is released for this kind of computer ($(uname -sm))"
        return 1
    fi
    if ! command -v sha256sum >/dev/null 2>&1 && ! command -v shasum >/dev/null 2>&1; then
        NO_RELEASE='neither sha256sum nor shasum is here to check a download'
        return 1
    fi
    tag=$VERSION
    if [ "$tag" = latest ] && ! tag=$(latest); then
        NO_RELEASE="GitHub shows no release of $REPO"
        return 1
    fi
    packed="mando-$goal.tar.gz"
    from="https://github.com/$REPO/releases/download/$tag"
    FETCHED=$(mktemp -d "${TMPDIR:-/tmp}/mando.XXXXXX")
    trap 'rm -rf "$FETCHED"' EXIT
    if ! work "Downloading mando $tag" fetch "$from/$packed" "$FETCHED/$packed"; then
        NO_RELEASE="the release $tag has no program for this computer ($packed)"
        return 1
    fi
    # From here on a download exists: whatever is wrong with it stops the
    # install. It is never a reason to go on another way without a word.
    if ! fetch "$from/SHA256SUMS" "$FETCHED/SHA256SUMS" 2>/dev/null; then
        fail "The release $tag does not state the SHA-256 of its files. Nothing is installed."
        then_ "A release that is being made has them a few minutes later: try again,
or build it here with --from-source."
        stop
    fi
    stated=$(awk -v name="$packed" '$2 == name || $2 == "*" name { print $1 }' "$FETCHED/SHA256SUMS")
    has=$(sha256 "$FETCHED/$packed")
    case "$stated" in
        *[!0-9a-f]* | '') stated='' ;;
    esac
    if [ ${#stated} -ne 64 ] || [ "$stated" != "$has" ]; then
        fail "The download is not the released program: its SHA-256 differs. Nothing is installed."
        then_ "the release states  ${stated:-nothing that is a SHA-256 for $packed}
the download has    $has"
        stop
    fi
    attest "$FETCHED/$packed"
    # Only the program is taken out, whatever else the file may hold.
    if ! tar -xzf "$FETCHED/$packed" -C "$FETCHED" mando 2>/dev/null || [ ! -f "$FETCHED/mando" ] || [ -L "$FETCHED/mando" ] || [ ! -x "$FETCHED/mando" ]; then
        fail "The download holds no program. Nothing is installed."
        stop
    fi
    BUILT="$FETCHED/mando"
    done_ "mando $tag is downloaded, and its SHA-256 is the released one"
    then_ "$has
$ATTESTED"
}

program_from_source() {
    if [ -z "$HERE" ]; then
        fail "The source of the program is not here to build."
        then_ "Get it and run the installer from its folder:
  git clone https://github.com/$REPO && cd mando && ./install.sh --from-source"
        stop
    fi
    CARGO=$(command -v cargo 2>/dev/null || true)
    [ -z "$CARGO" ] && [ -x "$HOME/.cargo/bin/cargo" ] && CARGO="$HOME/.cargo/bin/cargo"
    BUILT="$HERE/target/release/mando"
    # The source of this program and of no other: its Cargo.toml says so.
    if [ -n "$CARGO" ] && grep -q '^name = "mando"$' "$HERE/Cargo.toml" 2>/dev/null; then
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

if [ "$SOURCE" = yes ]; then
    program_from_source
elif ! program_from_release; then
    warn "No released program to download: $NO_RELEASE."
    then_ "It is built from this source instead."
    program_from_source
fi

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
