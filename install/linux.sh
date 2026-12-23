#!/bin/sh
# Installs TomasekLibreAIFrames on Linux for the current user, no root needed (x86-64, glibc 2.38 or newer):
#   curl -fsSL https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/linux.sh | sh
#   ... | sh -s -- --cuda | --rocm | --cpu    another build; the default (WebGPU through Vulkan) runs on any GPU
#   ... | sh -s -- --pre                      the newest pre-release instead of the newest stable release
# TLAF_VARIANT=cuda|rocm|cpu|webgpu and TLAF_PRERELEASE=1 do the same. The download is checked with SHA-256.
set -eu

REPO=TomasekValla/TomasekLibreAIFrames
APP=TomasekLibreAIFrames
variant=${TLAF_VARIANT:-webgpu}
pre=${TLAF_PRERELEASE:-0}
for a in "$@"; do
    case "$a" in
        --webgpu | --cuda | --rocm | --cpu) variant=${a#--} ;;
        --pre) pre=1 ;;
        *) printf '%s: unknown option %s (use --cuda, --rocm, --cpu or --pre)\n' "$APP" "$a" >&2; exit 1 ;;
    esac
done

say() { printf '%s\n' "$*"; }
die() { say "$APP: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "this needs $1"; }

# ── terminal look (the same block in linux.sh and macos.sh) ──
# In a terminal: the logo, a gradient progress bar with speed and time left, ticked steps.
# Anywhere else (pipes, logs, AI agents, NO_COLOR, TERM=dumb): plain lines without any control codes.
fancy=0
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-dumb}" != dumb ] && command -v awk >/dev/null 2>&1; then fancy=1; fi
cols=80; rows=24
esc=$(printf '\033')
if [ "$fancy" = 1 ]; then
    # stdin is the script itself (curl | sh), so the size comes from the terminal
    c=$( { stty size </dev/tty; } 2>/dev/null) || c=""
    [ -n "$c" ] || c="$(tput lines 2>/dev/null || echo 0) $(tput cols 2>/dev/null || echo 0)"
    case "${c#* }" in "" | 0 | *[!0-9]*) ;; *) cols=${c#* } ;; esac
    case "${c% *}" in "" | 0 | *[!0-9]*) ;; *) rows=${c% *} ;; esac
fi
true=0
case "${COLORTERM:-}:${TERM:-}:${TERM_PROGRAM:-}:${WT_SESSION:+wt}:${TERMUX_VERSION:+termux}" in
    *truecolor* | *24bit* | *direct* | *kitty* | *alacritty* | *vscode* | *iTerm* | *WezTerm* | *ghostty* | *:wt:* | *termux*) true=1 ;;
esac
paint() { # paint <r> <g> <b>: the colour code, 24-bit or the nearest of 256
    [ "$fancy" = 1 ] || return 0
    if [ "$true" = 1 ]; then printf '\033[38;2;%d;%d;%dm' "$1" "$2" "$3"; return 0; fi
    awk -v r="$1" -v g="$2" -v b="$3" 'function q(v) { return v < 48 ? 0 : v < 115 ? 1 : int((v - 35) / 40) }
        BEGIN { printf "\033[38;5;%dm", 16 + 36 * q(r) + 6 * q(g) + q(b) }'
}
c_ok=$(paint 125 240 180); c_dim=$(paint 176 165 194); c_text=$(paint 244 240 250); c_link=$(paint 180 108 255)
c_off=""; c_bold=""
[ "$fancy" = 1 ] && { c_off="${esc}[0m"; c_bold="${esc}[1m"; }

# shared awk: colours, the gradient and sizes
awk_ui='
function q(v) { return v < 48 ? 0 : v < 115 ? 1 : int((v - 35) / 40) }
function fg(r, g, b) { return tc ? sprintf("\033[38;2;%d;%d;%dm", r, g, b) : sprintf("\033[38;5;%dm", 16 + 36 * q(r) + 6 * q(g) + q(b)) }
# blue, purple, amber: the colours of the app
function grad(t,    u) {
    if (t < 0.5) { u = t * 2; return fg(56 + 124 * u + 0.5, 182 - 74 * u + 0.5, 245 + 10 * u + 0.5) }
    u = t * 2 - 1; return fg(180 + 75 * u + 0.5, 108 + 76 * u + 0.5, 255 - 178 * u + 0.5)
}
function size(b) { return b < 1024 ? sprintf("%d B", b) : b < 1048576 ? sprintf("%.2f KB", b / 1024) : sprintf("%.2f MB", b / 1048576) }
function secs(s) { return s < 59.5 ? sprintf("%.0fs", s) : sprintf("%dm %ds", int(s / 60), s % 60) }
'

# header <what is installed>: the name as big as the window allows (in two or three lines, in one small line, or as
# plain text), then what is going on
header() {
    [ "$fancy" = 1 ] || return 0
    awk -v tc="$true" -v cols="$cols" -v rows="$rows" "$awk_ui"'
    function draw(a, n, w,    i, x, ch, line) { # the gradient runs over w columns
        for (i = 1; i <= n; i++) {
            line = "  "
            for (x = 1; x <= length(a[i]); x++) { ch = substr(a[i], x, 1); line = line (ch == " " ? "" : grad((x - 1) / (w - 1))) g[ch] }
            print line "\033[0m"
        }
    }
    BEGIN {
        # drawn from plain ASCII, so any awk and any locale can cut the rows into columns
        tl[1] = "########b                                           ##b     ##b     ##b##b                     "
        tl[2] = "c==##a==d #####b #########b ######b  ######b #####b ##|  ##b##|     c=d##|     ######b  #####b "
        tl[3] = "   ##|   ##a==##b##a=##a=##bc====##b##a====d##a==##b##| ##ad##|     ##b######b ##a==##b##a==##b"
        tl[4] = "   ##|   ##|  ##|##| ##| ##| ######|c#####b #######|#####ad ##|     ##|##a==##b##|  c=d#######|"
        tl[5] = "   ##|   ##|  ##|##| ##| ##|##a==##| c===##b##a====d##a=##b ##|     ##|##|  ##|##|     ##a====d"
        tl[6] = "   ##|   c#####ad##| ##| ##|c######|######adc######b##| c##b#######b##|######ad##|     c######b"
        tl[7] = "   c=d    c====d c=d c=d c=d c=====dc=====d  c=====dc=d  c=dc======dc=dc=====d c=d      c=====d"
        af[1] = " #####b ##b#######b                                           "
        af[2] = "##a==##b##|##a====d######b ######b #########b  #####b  ######b"
        af[3] = "##|  ##|##|#####b  ##a==##bc====##b##a=##a=##b##a==##b##a====d"
        af[4] = "#######|##|##a==d  ##|  c=d ######|##| ##| ##|#######|c#####b "
        af[5] = "##a==##|##|##|     ##|     ##a==##|##| ##| ##|##a====d c===##b"
        af[6] = "##|  ##|##|##|     ##|     c######|##| ##| ##|c######b######ad"
        af[7] = "c=d  c=dc=dc=d     c=d      c=====dc=d c=d c=d c=====dc=====d "
        t[1] = "########b                                           ##b     "
        t[2] = "c==##a==d #####b #########b ######b  ######b #####b ##|  ##b"
        t[3] = "   ##|   ##a==##b##a=##a=##bc====##b##a====d##a==##b##| ##ad"
        t[4] = "   ##|   ##|  ##|##| ##| ##| ######|c#####b #######|#####ad "
        t[5] = "   ##|   ##|  ##|##| ##| ##|##a==##| c===##b##a====d##a=##b "
        t[6] = "   ##|   c#####ad##| ##| ##|c######|######adc######b##| c##b"
        t[7] = "   c=d    c====d c=d c=d c=d c=====dc=====d  c=====dc=d  c=d"
        la[1] = "##b     ##b##b                      #####b ##b"
        la[2] = "##|     c=d##|     ######b  #####b ##a==##b##|"
        la[3] = "##|     ##b######b ##a==##b##a==##b##|  ##|##|"
        la[4] = "##|     ##|##a==##b##|  c=d#######|#######|##|"
        la[5] = "##|     ##|##|  ##|##|     ##a====d##a==##|##|"
        la[6] = "#######b##|######ad##|     c######b##|  ##|##|"
        la[7] = "c======dc=dc=====d c=d      c=====dc=d  c=dc=d"
        f[1] = "#######b                                           "
        f[2] = "##a====d######b ######b #########b  #####b  ######b"
        f[3] = "#####b  ##a==##bc====##b##a=##a=##b##a==##b##a====d"
        f[4] = "##a==d  ##|  c=d ######|##| ##| ##|#######|c#####b "
        f[5] = "##|     ##|     ##a==##|##| ##| ##|##a====d c===##b"
        f[6] = "##|     ##|     c######|##| ##| ##|c######b######ad"
        f[7] = "c=d     c=d      c=====dc=d c=d c=d c=====dc=====d "
        s[1] = "aeb imj iqj imj imj imj qim e   q ij  qmj imj a=b e a=b qmj imj iqj imj imj"
        s[2] = " |  n n nnn omp kmj op  orj |   n orj oql op  g=h | gh  oql omp nnn op  kmj"
        s[3] = " f  kml r r r r kml kml r r f=d r kml rkm kml f f f c   rkm r r r r kml kml"
        g["#"] = "█"; g["a"] = "╔"; g["b"] = "╗"; g["c"] = "╚"; g["d"] = "╝"; g["="] = "═"; g["|"] = "║";
        g["e"] = "╦"; g["f"] = "╩"; g["g"] = "╠"; g["h"] = "╣";
        g["i"] = "┌"; g["j"] = "┐"; g["k"] = "└"; g["l"] = "┘"; g["m"] = "─"; g["n"] = "│"; g["o"] = "├"; g["p"] = "┤"; g["q"] = "┬"; g["r"] = "┴"; g[" "] = " "
        print ""
        if (cols >= 99) { draw(tl, 7, 95); draw(af, 7, 95); print "" }
        else if (cols >= 64 && rows >= 34) { draw(t, 7, 60); draw(la, 7, 60); draw(f, 7, 60); print "" }
        else if (cols >= 79) { draw(s, 3, 75); print "" }
        else {
            name = "TomasekLibreAIFrames"; n = length(name); line = "  \033[1m"
            for (x = 1; x <= n; x++) line = line grad((x - 1) / (n - 1)) substr(name, x, 1)
            print line "\033[0m"
        }
    }'
    what=$1
    [ "$cols" -ge 56 ] || what=${1#Installing }
    printf '  %s%s%s\n\n' "$c_dim" "$what" "$c_off"
}

# step <fancy label> <fancy detail> <plain line>: one finished step
step() {
    if [ "$fancy" = 1 ]; then printf '  %s✓%s %s%s%s  %s%s%s\n' "$c_ok" "$c_off" "$c_bold$c_text" "$1" "$c_off" "$c_dim" "$2" "$c_off"
    elif [ -n "$3" ]; then printf '%s\n' "$3"; fi
}
note() { if [ "$fancy" = 1 ]; then printf '  %s·%s %s\n' "$c_link" "$c_off" "$*"; else printf '%s\n' "$*"; fi; }

now_ms() { # milliseconds where date knows them (not on every Mac), else whole seconds
    n=$(date +%s%N 2>/dev/null) || n=""
    case "$n" in "" | *[!0-9]*) n=$(date +%s)000 ;; *) if [ ${#n} -gt 15 ]; then n=${n%??????}; else n=$(date +%s)000; fi ;; esac
    printf '%s' "$n"
}

# frame <bytes> <total, 0 = unknown> <elapsed ms> <first 0|1> <finished 0|1>: draws the two progress lines
frame() {
    awk -v tc="$true" -v cols="$cols" -v b="$1" -v total="$2" -v ms="$3" -v first="$4" -v fin="$5" -v st="$tmp/ui" "$awk_ui"'
    BEGIN {
        lms = 0; lb = 0; sp = 0
        if (!first && (getline line < st) > 0) { split(line, p, " "); lms = p[1]; lb = p[2]; sp = p[3] }
        close(st)
        if (ms - lms >= 80) { now = (b - lb) * 1000 / (ms - lms); sp = sp > 0 ? sp * 0.7 + now * 0.3 : now; lms = ms; lb = b }
        printf "%d %d %.0f\n", lms, lb, sp > st; close(st)
        dim = fg(176, 165, 194); track = fg(46, 36, 64); off = "\033[0m"
        w = (cols > 100 ? 100 : cols) - 2; cells = w - 30; if (cells < 4) cells = 4
        frac = fin ? 1 : total > 0 ? b / total : 0; if (!fin && frac > 0.999) frac = 0.999
        split("▏ ▎ ▍ ▌ ▋ ▊ ▉", part, " ")
        edge = tc ? "\033[48;2;46;36;64m" : "\033[48;5;236m" # the cut cell keeps the track behind it
        full = int(frac * cells); rest = int((frac * cells - full) * 8); bar = ""
        for (i = 0; i < cells; i++) {
            if (i < full) bar = bar grad(i / (cells - 1)) "█"
            else if (i == full && rest > 0) bar = bar edge grad(i / (cells - 1)) part[rest] off
            else bar = bar track "█"
        }
        if (!first) printf "\033[2A\r"
        printf "  %s%s \033[1m%s%3d%%%s  %s%s%s%s\033[K\n", bar, off, fg(244, 240, 250), frac * 100, off, dim, size(b), (total > 0 ? " / " size(total) : ""), off
        avg = ms > 0 ? b * 1000 / ms : 0
        speed = fin || sp <= 0 ? "–" : (cols < 72 ? sprintf("%.1f MB/s", sp / 1048576) : sprintf("%.1f MB/s · %.0f Mbps", sp / 1048576, sp * 8 / 1000000))
        left = fin ? "done" : (total > 0 && sp > 0) ? "ETA: " secs((total - b) / sp + 0.3) : "–"
        printf "  %sspeed%s %s%s%s", dim, off, fg(180, 108, 255), speed, off
        if (cols >= 60) printf "   %savg%s %s", dim, off, (avg > 0 ? sprintf("%.1f MB/s", avg / 1048576) : "–")
        printf "   %sTE%s %s   %s%s%s\033[K\n", dim, off, secs(ms / 1000), fg(125, 240, 180), left, off
    }'
}

# fetch <url> <file>: downloads with the live progress in a terminal, quietly elsewhere. Fails like curl does.
fetch() {
    if [ "$fancy" = 0 ]; then curl -fsSL -o "$2" "$1"; return; fi
    total=$(curl -fsSIL "$1" 2>/dev/null | tr -d '\r' | awk 'tolower($1) == "content-length:" { n = $2 } END { print n + 0 }') || total=0
    : > "$2"
    rm -f "$tmp/rc"
    # in the background: the exit code arrives in a file, the process id is for stopping it on Ctrl+C
    ( curl -fsSL -o "$2" "$1" 2>"$tmp/err" & echo $! > "$tmp/pid"; rc=0; wait $! || rc=$?; echo "$rc" > "$tmp/rc.new"; mv "$tmp/rc.new" "$tmp/rc" ) &
    printf '\033[?25l'
    t0=$(now_ms); first=1
    while [ ! -f "$tmp/rc" ]; do
        frame "$(($(wc -c < "$2")))" "$total" "$(($(now_ms) - t0))" "$first" 0
        first=0
        sleep 0.1 2>/dev/null || sleep 1
    done
    wait
    rc=$(cat "$tmp/rc"); rm -f "$tmp/pid"
    [ "$rc" != 0 ] || frame "$(($(wc -c < "$2")))" "$total" "$(($(now_ms) - t0))" "$first" 1
    printf '\033[?25h\n'
    [ "$rc" = 0 ] || cat "$tmp/err" >&2
    return "$rc"
}
# leaving in the middle: stop the download, show the cursor again, remove the temporary files
leave() {
    [ "$fancy" = 1 ] && printf '\033[?25h\033[0m'
    if [ -f "${tmp:-/nonexistent}/pid" ]; then kill "$(cat "$tmp/pid")" 2>/dev/null || :; wait || :; fi
    rm -rf "${tmp:-/nonexistent}"
}
# the closing lines: what to do in the window
next_steps() {
    [ "$fancy" = 1 ] || return 0
    printf '\n  %sWhat next%s\n' "$c_bold$c_text" "$c_off"
    for l in "1  Get everything ready|downloads the AI models, once" "2  Drop a video in     |then play 2 seconds before and after" "3  Press Start         |"; do
        printf '  %s%s%s  %s%s%s\n' "$c_ok" "${l%|*}" "$c_off" "$c_dim" "${l#*|}" "$c_off"
    done
    echo
}
# ── end of the terminal look ──

need curl
need tar
need awk
need sha256sum
[ "$(uname -m)" = x86_64 ] || die "there is no build for $(uname -m), only for x86-64"
case "$variant" in
    webgpu) what="WebGPU, any graphics card" ;;
    cuda) what="NVIDIA CUDA" ;;
    rocm) what="AMD ROCm" ;;
    cpu) what="processor only" ;;
    *) die "unknown build $variant (webgpu, cuda, rocm or cpu)" ;;
esac
libc=$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{ print $2 }') || libc=""
if [ -n "$libc" ] && ! printf '%s\n' "$libc" | awk -F. '{ exit !($1 > 2 || ($1 == 2 && $2 >= 38)) }'; then
    die "this system has glibc $libc, the app needs 2.38 or newer (Ubuntu 24.04, Fedora 39, Debian 13)"
fi
file="$APP-linux-x64-$variant.tar.gz"

# The release feed, not the GitHub API: the API allows only 60 anonymous requests an hour. Newest first; a tag with "-"
# (v1.2.0-pre.3) is a pre-release. Stable releases go first unless pre-releases were asked for. A tag whose release is
# still being built has no files yet, so the first one whose checksum file is really there wins.
tags=$(curl -fsSL "https://github.com/$REPO/releases.atom" | grep -o 'releases/tag/[^"<]*' | sed 's|releases/tag/||' | awk '!seen[$0]++') || tags=""
[ "$pre" = 1 ] || tags=$( (printf '%s\n' "$tags" | grep -v -- '-'; printf '%s\n' "$tags" | grep -- '-') || true)
tag=""
for t in $tags; do
    if curl -fsL -r 0-0 -o /dev/null "https://github.com/$REPO/releases/download/$t/$file.sha256"; then tag=$t; break; fi
done
[ -n "$tag" ] || die "could not find a release. Nothing was installed."

tmp=$(mktemp -d)
trap leave EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
header "Installing $tag · $what · Linux x64"
[ "$fancy" = 1 ] || say "Downloading $APP $tag ($file)"
url="https://github.com/$REPO/releases/download/$tag/$file"
fetch "$url" "$tmp/$file" || die "$file could not be downloaded. Nothing was installed."
curl -fsSL -o "$tmp/$file.sha256" "$url.sha256" || die "the checksum could not be downloaded. Nothing was installed."
(cd "$tmp" && sha256sum -c "$file.sha256" >/dev/null 2>&1) || die "the checksum does NOT match, the download is damaged. Nothing was installed."
step "Checksum verified" "SHA-256 matches the release" "Checksum verified."

dest="${XDG_DATA_HOME:-$HOME/.local/share}/$APP/app"
bin="$HOME/.local/bin"
mkdir -p "$tmp/x"
tar -xzf "$tmp/$file" -C "$tmp/x"
[ -f "$tmp/x/$APP-linux-x64-$variant/$APP" ] || die "$file holds no $APP. Nothing was installed."
# A running copy keeps the old version alive, so close it first. Process names are cut to 15
# characters, so match a command line that starts with a path ending in the program name.
pat="^[^ ]*/$APP( |$)"
if pgrep -f "$pat" >/dev/null 2>&1; then
    note "Closing the running copy..."
    pkill -TERM -f "$pat" 2>/dev/null || true
    for i in 1 2 3 4 5 6 7 8 9 10; do pgrep -f "$pat" >/dev/null 2>&1 || break; sleep 1; done
    pkill -KILL -f "$pat" 2>/dev/null || true
fi
mkdir -p "$dest" "$bin"
cp -rf "$tmp/x/$APP-linux-x64-$variant/." "$dest/"
chmod +x "$dest/$APP"
ln -sf "$dest/$APP" "$bin/$APP"

apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
mkdir -p "$apps"
cat > "$apps/$APP.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=$APP
Comment=AI frame interpolation and upscaling
Exec="$dest/$APP" %F
Terminal=false
Categories=AudioVideo;Video;
MimeType=video/mp4;video/x-matroska;video/quicktime;video/webm;video/x-msvideo;
EOF

step "$APP $tag is installed" "start it from your app menu or with: $APP" "$APP $tag is installed in $dest. Start it from your app menu or with: $APP"
case ":$PATH:" in *":$bin:"*) ;; *) note "$bin is not on your PATH: start it from the app menu, or as $bin/$APP" ;; esac
next_steps
