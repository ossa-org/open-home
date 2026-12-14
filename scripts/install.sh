#!/bin/sh
# Installs Open Home on Linux, and looks after it later: updates, a lost password, removal.
#
#   curl -fsSL https://github.com/ossa-org/open-home/releases/latest/download/install.sh | sudo sh
#
# Afterwards `sudo open-home` opens the same menu. Without a terminal it installs or updates and
# prints plain lines. `install`, `password <name>` and `remove` skip the menu.
set -eu

FROM=${OPEN_HOME_FROM:-https://github.com/ossa-org/open-home/releases/latest/download}
PROGRAM=/opt/open-home
DATA=/var/lib/open-home
COMMAND=/usr/local/bin/open-home
SERVICE=/etc/systemd/system/open-home.service
WIDTH=44

aside=$(mktemp -d)
log=$aside/log
is_shown=no
has_keys=no
[ -t 1 ] && [ "${TERM:-dumb}" != dumb ] && is_shown=yes
if [ "$is_shown" = yes ] && (: < /dev/tty) 2> /dev/null; then
    has_keys=yes
    keys_before=$(stty -g < /dev/tty)
fi

bold='' soft='' green='' red='' plain='' margin=''
if [ "$is_shown" = yes ]; then
    columns=$(stty size < /dev/tty 2> /dev/null | cut -d " " -f 2) || columns=80
    [ "${columns:-0}" -gt 0 ] || columns=80
    gap=$(((columns - WIDTH) / 2))
    [ "$gap" -gt 0 ] && margin=$(printf "%${gap}s" "")
    if [ -z "${NO_COLOR:-}" ]; then
        bold=$(printf '\033[1m') soft=$(printf '\033[2m') plain=$(printf '\033[0m')
        green=$(printf '\033[32m') red=$(printf '\033[31m')
    fi
fi

clean_up() {
    rm -rf "$aside"
    if [ "$has_keys" = yes ]; then
        stty "$keys_before" < /dev/tty
    fi
    if [ "$is_shown" = yes ]; then
        printf '\033[?25h'
    fi
}
trap clean_up EXIT
trap 'exit 130' INT TERM

say() {
    printf '%s%s\n' "$margin" "$1"
}

# Prints words in the middle: the words, the colour they have, and how wide they are when a shell
# that counts bytes would not know.
middle() {
    indent=$(((WIDTH - ${3:-${#1}}) / 2))
    [ "$indent" -ge 0 ] || indent=0
    printf "%s%${indent}s%s%s%s\n" "$margin" "" "${2:-}" "$1" "$plain"
}

fail() {
    if [ "$is_shown" = yes ]; then
        printf '\n'
        middle "$1" "$red" >&2
        printf '\n'
    else
        echo "$1" >&2
    fi
    exit 1
}

header() {
    [ "$is_shown" = yes ] || return 0
    printf '\033[2J\033[H\033[?25l\n'
    middle "▗▟▙▖" "$bold" 4
    middle "▟████▙" "$bold" 6
    middle "██▛▜██" "$bold" 6
    printf '\n'
    middle "Open Home" "$bold"
    middle "$1" "$soft"
    printf '\n'
}

# Runs a command while a mark turns beside its name.
step() {
    name=$1
    shift
    if [ "$is_shown" = no ]; then
        say "$name"
        "$@" > "$log" 2>&1
        return
    fi
    "$@" > "$log" 2>&1 &
    work=$!
    while kill -0 "$work" 2> /dev/null; do
        for mark in ⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏; do
            kill -0 "$work" 2> /dev/null || break
            printf '\r%s  %s  %s\033[K' "$margin" "$mark" "$name$(progress)"
            sleep 0.1
        done
    done
    if wait "$work"; then
        printf '\r%s  %s✓%s  %s\033[K\n' "$margin" "$green" "$plain" "$name"
    else
        printf '\r%s  %s✗%s  %s\033[K\n' "$margin" "$red" "$plain" "$name"
        return 1
    fi
}

progress() {
    [ -s "$aside/size" ] && [ -f "$aside/$file" ] || return 0
    size=$(cat "$aside/size")
    have=$(wc -c < "$aside/$file")
    [ "$size" -gt 0 ] && [ "$have" -lt "$size" ] && echo "  $((have * 100 / size))%" || true
}

processor() {
    bits=$(getconf LONG_BIT 2> /dev/null || echo 64)
    case "$(uname -m)-$bits" in
        x86_64-64) echo x86_64 ;;
        aarch64-64) echo aarch64 ;;
        aarch64-32 | armv7l-* | armv8l-*) echo arm ;;
        riscv64-*) echo riscv64 ;;
        *) return 1 ;;
    esac
}

version_here() {
    cat "$PROGRAM/VERSION" 2> /dev/null
}

version_there() {
    curl -fsSL --max-time 10 "$FROM/VERSION" 2> /dev/null
}

address() {
    first=$(hostname -I 2> /dev/null | cut -d " " -f 1)
    echo "https://${first:-$(hostname)}:8443"
}

write_command() {
    cat > "$COMMAND" << END
#!/bin/sh
export OPEN_HOME_ADDRESS="\${OPEN_HOME_ADDRESS:-0.0.0.0:8443}"
export OPEN_HOME_DATA="$DATA"
export OPEN_HOME_SOCKETS=/run/open-home
export OPEN_HOME_WEB="$PROGRAM/web"
export MALLOC_ARENA_MAX=2
export MALLOC_TRIM_THRESHOLD_=131072
case "\${1:-menu}" in
    serve) exec "$PROGRAM/bin/open-home" ;;
    recover) exec "$PROGRAM/bin/open-home" "\$@" ;;
    *) exec sh "$PROGRAM/install.sh" "\$@" ;;
esac
END
    chmod 755 "$COMMAND"
}

write_service() {
    cat > "$SERVICE" << END
[Unit]
Description=Open Home
Documentation=https://github.com/ossa-org/open-home
Wants=network-online.target
After=network-online.target

[Service]
ExecStart=$COMMAND serve
Restart=always
RestartSec=3
TimeoutStopSec=30
StateDirectory=open-home
StateDirectoryMode=0711
RuntimeDirectory=open-home
CapabilityBoundingSet=CAP_CHOWN CAP_DAC_OVERRIDE CAP_FOWNER CAP_KILL CAP_SETGID CAP_SETUID
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
ProtectControlGroups=yes
ProtectKernelModules=yes
ProtectKernelTunables=yes

[Install]
WantedBy=multi-user.target
END
}

download() {
    curl -fsSLI "$FROM/$file" | tr -d '\r' | awk 'tolower($1) == "content-length:" { size = $2 } END { print size + 0 }' > "$aside/size" || true
    curl -fsSL "$FROM/$file" -o "$aside/$file" &&
        curl -fsSL "$FROM/SHA256SUMS" -o "$aside/SHA256SUMS"
}

unpack() {
    (cd "$aside" && grep " $file\$" SHA256SUMS > wanted && sha256sum -c wanted) &&
        mkdir "$aside/new" &&
        tar -xzf "$aside/$file" -C "$aside/new" --no-same-owner &&
        chmod 755 "$aside/new"
}

put_in_place() {
    systemctl stop open-home 2> /dev/null || true
    rm -rf "$PROGRAM.old"
    if [ -d "$PROGRAM" ]; then
        mv "$PROGRAM" "$PROGRAM.old" || return 1
    fi
    mkdir -p "$(dirname "$PROGRAM")" &&
        cp -R "$aside/new" "$PROGRAM" &&
        write_command &&
        write_service &&
        systemctl daemon-reload &&
        systemctl enable --quiet open-home
}

start() {
    systemctl restart open-home || return 1
    tries=90
    while [ "$tries" -gt 0 ]; do
        curl -fsk -o /dev/null "https://127.0.0.1:8443/health" && return 0
        tries=$((tries - 1))
        sleep 1
    done
    journalctl -u open-home -n 8 --no-pager -o cat
    return 1
}

go_back() {
    rm -rf "$PROGRAM" && mv "$PROGRAM.old" "$PROGRAM" && start
}

install() {
    arch=$(processor) || fail "There is no build for this processor ($(uname -m))"
    file="open-home-linux-$arch.tar.gz"
    before=$(version_here) || before=''
    if [ -n "$before" ]; then header "Updating $before"; else header "Installing"; fi

    step "Download" download || fail "The download failed. Check the connection"
    rm -f "$aside/size"
    step "Check" unpack || fail "The download is damaged. Try again"
    step "Install" put_in_place || fail "$(tail -n 1 "$log")"
    if ! step "Start" start; then
        cat "$log" >&2
        [ -d "$PROGRAM.old" ] || fail "Open Home did not start"
        step "Bring back the version before" go_back || true
        fail "The new version did not start"
    fi
    rm -rf "$PROGRAM.old"

    if [ "$is_shown" = no ]; then
        say "Open Home $(version_here) is ready: $(address)"
        return
    fi
    printf '\n'
    middle "Ready. Open this in a browser:"
    middle "$(address)" "$bold"
    printf '\n'
    middle "sudo open-home  opens the menu again" "$soft"
    printf '\n'
}

# Runs the newest installer, because it knows best how the newest version is installed.
update() {
    if curl -fsSL "$FROM/install.sh" -o "$PROGRAM/install.new" 2> /dev/null; then
        mv "$PROGRAM/install.new" "$PROGRAM/install.sh"
    fi
    rm -rf "$aside"
    exec sh "$PROGRAM/install.sh" install
}

# Lets a person pick a line with the arrows. The answer is in `picked`.
pick() {
    count=$#
    at=1
    stty -icanon -echo min 1 time 0 < /dev/tty
    while :; do
        line=1
        for choice in "$@"; do
            colour=''
            [ "$choice" = Remove ] && colour=$red
            if [ "$line" = "$at" ]; then
                indent=$(((WIDTH - ${#choice} - 4) / 2))
                printf "%s%${indent}s%s› %s ‹%s\033[K\n" "$margin" "" "$bold$colour" "$choice" "$plain"
            else
                printf '\033[K'
                middle "$choice" "$soft$colour"
            fi
            line=$((line + 1))
        done
        key=$(dd bs=3 count=1 < /dev/tty 2> /dev/null | od -An -tx1 | tr -d ' \n')
        case "$key" in
            1b5b41 | 1b4f41 | 6b) at=$(((at + count - 2) % count + 1)) ;;
            1b5b42 | 1b4f42 | 6a | 09) at=$((at % count + 1)) ;;
            0a | 0d | 20) break ;;
            1b | 71 | '') at=$count && break ;;
        esac
        printf '\033[%sA' "$count"
    done
    stty "$keys_before" < /dev/tty
    picked=$at
}

password() {
    person=${1:-}
    if [ -z "$person" ]; then
        [ "$has_keys" = yes ] || fail "Say whose: open-home password <name>"
        header "New password"
        printf '\033[?25h%s  Name: ' "$margin"
        IFS= read -r person < /dev/tty
        printf '\033[?25l'
        [ -n "$person" ] || return 0
    fi
    systemctl stop open-home
    if "$COMMAND" recover "$person" > "$aside/password" 2> "$log"; then
        is_found=yes
    else
        is_found=no
    fi
    step "Start" start || fail "Open Home did not start"
    [ "$is_found" = yes ] || fail "Nobody here is called $person"
    if [ "$is_shown" = no ]; then
        cat "$aside/password"
        return
    fi
    printf '\n'
    middle "The new password of $person:"
    middle "$(tail -n 1 "$aside/password")" "$bold"
    printf '\n'
    middle "Two-step sign-in and passkeys are off" "$soft"
    printf '\n'
}

remove() {
    if [ "$has_keys" = yes ]; then
        header "Remove Open Home?"
        middle "The data stays in $DATA" "$soft"
        printf '\n'
        pick Cancel Remove
        [ "$picked" = 2 ] || return 0
        printf '\n'
    fi
    step "Remove" take_away || fail "$(tail -n 1 "$log")"
    say ""
}

take_away() {
    systemctl disable --now open-home || true
    rm -rf "$SERVICE" "$COMMAND" "$PROGRAM" && systemctl daemon-reload
}

menu() {
    here=$(version_here) || here=''
    if [ -z "$here" ] || [ "$has_keys" = no ]; then
        install
        return
    fi
    header "$here"
    there=$(version_there) || there=''
    state=stopped
    systemctl is-active --quiet open-home && state=running
    middle "$state at $(address)"
    case "$there" in
        "") middle "Cannot look for a newer version" "$soft" && first="Update" ;;
        "$here") middle "This is the newest version" "$soft" && first="Install again" ;;
        *) middle "Version $there is available" "$green" && first="Update to $there" ;;
    esac
    printf '\n'
    pick "$first" "New password" "Log" "Remove" "Close"
    case "$picked" in
        1) update ;;
        2) password ;;
        3) printf '\033[?25h\n' && journalctl -u open-home -n 40 --no-pager -o cat ;;
        4) remove ;;
        *) printf '\n' ;;
    esac
}

[ "$(uname -s)" = Linux ] || fail "This is for Linux. On macOS and Windows use Docker"
[ "$(id -u)" = 0 ] || fail "Run this with sudo"
[ -d /run/systemd/system ] || fail "This needs systemd. Use Docker on this system"
command -v curl > /dev/null || fail "This needs curl"

case "${1:-menu}" in
    menu) menu ;;
    install | update) install ;;
    password) password "${2:-}" ;;
    remove) remove ;;
    *) fail "Use: open-home [install | password <name> | remove]" ;;
esac
