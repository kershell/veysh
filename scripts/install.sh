#!/bin/sh
# POSIX & native Termux installer for Veysh.
# - Detects OS and architecture (Linux, macOS, and native Termux/Android).
# - Installs into a user-level executable directory with zero sudo/elevation:
#     * Termux:       $PREFIX/bin (default /data/data/com.termux/files/usr/bin)
#     * Linux/macOS:  $HOME/.local/bin
# - Enforces mandatory SHA-256 verification for archives and URLs.
# - Verifies the staged binary executes (`--version`) before swapping it in,
#   making updates atomic and preventing wrong-arch/wrong-libc breakage.
# - Configures PATH safely and idempotently using marked blocks without
#   overwriting existing shell settings, and removes only its own block on
#   --uninstall.
#
# Usage:
#   sh scripts/install.sh --print-target
#   sh scripts/install.sh --archive FILE.tar.gz --sha256 HASH_OR_FILE [--prefix DIR]
#   sh scripts/install.sh --url URL --sha256 HASH_OR_FILE [--prefix DIR]
#   sh scripts/install.sh --url URL --sha256-url SUMS_URL [--prefix DIR]
#   sh scripts/install.sh --release-dir DIR [--prefix DIR]
#   sh scripts/install.sh --binary FILE [--sha256 HASH_OR_FILE] [--prefix DIR]
#   sh scripts/install.sh --from-source [REPO_DIR] [--prefix DIR]
#   sh scripts/install.sh --uninstall [--prefix DIR]

set -eu

PATH_MARK_BEGIN="# >>> veysh path >>>"
PATH_MARK_END="# <<< veysh path <<<"

IS_TERMUX=0
OS_NAME=""
ARCH_NAME=""
TARGET_TRIPLE=""
DEFAULT_PREFIX=""

detect_platform() {
    raw_os="$(uname -s)"
    raw_arch="$(uname -m)"

    if [ -n "${TERMUX_VERSION:-}" ] || [ -d "/data/data/com.termux/files/usr/bin" ]; then
        IS_TERMUX=1
        OS_NAME="termux"
        if [ -n "${PREFIX:-}" ] && [ -d "$PREFIX" ] && [ -w "$PREFIX" ]; then
            DEFAULT_PREFIX="$PREFIX"
        else
            DEFAULT_PREFIX="/data/data/com.termux/files/usr"
        fi
        case "$raw_arch" in
            aarch64|arm64) ARCH_NAME="aarch64"; TARGET_TRIPLE="aarch64-linux-android" ;;
            armv7*|armv8l) ARCH_NAME="armv7"; TARGET_TRIPLE="armv7-linux-androideabi" ;;
            x86_64|amd64) ARCH_NAME="x86_64"; TARGET_TRIPLE="x86_64-linux-android" ;;
            i686|i386) ARCH_NAME="i686"; TARGET_TRIPLE="i686-linux-android" ;;
            *) die "unsupported Termux architecture: $raw_arch" ;;
        esac
        return
    fi

    DEFAULT_PREFIX="${HOME}/.local"
    case "$raw_os" in
        Linux)
            OS_NAME="linux"
            case "$raw_arch" in
                x86_64|amd64) ARCH_NAME="x86_64"; TARGET_TRIPLE="x86_64-unknown-linux-gnu" ;;
                aarch64|arm64) ARCH_NAME="aarch64"; TARGET_TRIPLE="aarch64-unknown-linux-gnu" ;;
                *) die "unsupported Linux architecture: $raw_arch" ;;
            esac
            ;;
        Darwin)
            OS_NAME="macos"
            case "$raw_arch" in
                arm64|aarch64) ARCH_NAME="aarch64"; TARGET_TRIPLE="aarch64-apple-darwin" ;;
                x86_64|amd64) ARCH_NAME="x86_64"; TARGET_TRIPLE="x86_64-apple-darwin" ;;
                *) die "unsupported macOS architecture: $raw_arch" ;;
            esac
            ;;
        *)
            die "unsupported operating system: $raw_os (use scripts/install.ps1 on Windows)"
            ;;
    esac
}

die() {
    printf 'veysh-install: error: %s\n' "$1" >&2
    exit 1
}

usage() {
    cat <<'EOF'
Usage:
  install.sh --print-target
  install.sh --archive FILE.tar.gz --sha256 HASH_OR_FILE [--prefix DIR] [--no-modify-path]
  install.sh --url URL --sha256 HASH_OR_FILE [--prefix DIR] [--no-modify-path]
  install.sh --url URL --sha256-url URL [--prefix DIR] [--no-modify-path]
  install.sh --release-dir DIR [--prefix DIR] [--no-modify-path]
  install.sh --binary FILE [--sha256 HASH_OR_FILE] [--prefix DIR] [--no-modify-path]
  install.sh --from-source [DIR] [--prefix DIR] [--no-modify-path]
  install.sh --uninstall [--prefix DIR] [--no-modify-path]

Options:
  --print-target     Print detected OS, arch, target triple, and install directory
  --prefix DIR       Install directory prefix (default: $PREFIX on Termux, $HOME/.local on Linux/macOS)
  --archive FILE     Local release .tar.gz archive (requires --sha256)
  --url URL          HTTPS URL of release .tar.gz archive (requires curl and checksum)
  --sha256 VALUE     Expected 64-char SHA-256 hex digest or path to .sha256 file
  --sha256-url URL   HTTPS URL of matching .sha256 file
  --release-dir DIR  Auto-select matching release archive + checksum in DIR
  --binary FILE      Install a precompiled local veysh binary directly
  --from-source DIR  Build with cargo --release --locked in DIR and install (default: .)
  --no-modify-path   Do not edit shell startup files to configure PATH
  --uninstall        Remove installed veysh binary and managed PATH block
  -h, --help         Show this help
EOF
}

compute_sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        die "neither sha256sum nor shasum found; cannot verify integrity"
    fi
}

extract_expected_hash() {
    raw="$1"
    if [ -f "$raw" ]; then
        awk 'NR==1 {print $1}' "$raw" | tr '[:upper:]' '[:lower:]'
    else
        printf '%s' "$raw" | tr '[:upper:]' '[:lower:]'
    fi
}

verify_sha256_file() {
    file_path="$1"
    expected="$2"
    case "$expected" in
        *[!0-9a-f]*|"") die "invalid expected SHA-256 hex digest" ;;
    esac
    [ "${#expected}" -eq 64 ] || die "expected SHA-256 digest must be 64 hex characters"
    actual="$(compute_sha256 "$file_path" | tr '[:upper:]' '[:lower:]')"
    if [ "$actual" != "$expected" ]; then
        die "SHA-256 mismatch (expected ${expected}, got ${actual}); aborting install"
    fi
}

is_safe_path_entry() {
    case "$1" in
        *'"'*|*'`'*|*'$'*|*\\*|*';'*) return 1 ;;
    esac
    # Reject embedded newlines safely in POSIX sh.
    line_count="$(printf '%s\n' "$1" | wc -l | tr -d '[:space:]')"
    [ "$line_count" -eq 1 ]
}

detect_shell_rc() {
    shell_base=""
    if [ -n "${SHELL:-}" ]; then
        shell_base="$(basename "$SHELL")"
    fi
    case "$shell_base" in
        zsh)
            printf '%s\n' "${ZDOTDIR:-$HOME}/.zshrc"
            ;;
        bash)
            if [ "$OS_NAME" = "macos" ]; then
                printf '%s\n' "${HOME}/.bash_profile"
            else
                printf '%s\n' "${HOME}/.bashrc"
            fi
            ;;
        fish)
            printf '%s\n' "${XDG_CONFIG_HOME:-$HOME/.config}/fish/config.fish"
            ;;
        *)
            printf '%s\n' "${HOME}/.profile"
            ;;
    esac
}

append_path_block() {
    bin_dir="$1"
    if [ "$MODIFY_PATH" -eq 0 ]; then
        return 0
    fi
    case ":${PATH}:" in
        *":${bin_dir}:"*) return 0 ;;
    esac
    if [ "$IS_TERMUX" -eq 1 ] && [ "$bin_dir" = "/data/data/com.termux/files/usr/bin" ]; then
        return 0
    fi
    if ! is_safe_path_entry "$bin_dir"; then
        printf 'veysh-install: warning: install path contains special characters; add %s to PATH manually\n' "$bin_dir" >&2
        return 0
    fi

    rc_file="$(detect_shell_rc)"
    rc_dir="$(dirname "$rc_file")"
    if [ ! -d "$rc_dir" ]; then
        mkdir -p "$rc_dir"
    fi

    shell_base=""
    if [ -n "${SHELL:-}" ]; then
        shell_base="$(basename "$SHELL")"
    fi

    if [ "$shell_base" = "fish" ]; then
        path_line="fish_add_path --global \"${bin_dir}\""
    else
        path_line="export PATH=\"${bin_dir}:\$PATH\""
    fi

    if [ -f "$rc_file" ]; then
        if grep -Fq "$PATH_MARK_BEGIN" "$rc_file" || grep -Fq "$path_line" "$rc_file"; then
            printf 'PATH already configured in %s\n' "$rc_file"
            return 0
        fi
        # Ensure existing file ends with a newline before appending.
        last_byte="$(tail -c 1 "$rc_file" 2>/dev/null | od -An -tx1 | tr -d '[:space:]' || true)"
        if [ -n "$last_byte" ] && [ "$last_byte" != "0a" ]; then
            printf '\n' >> "$rc_file"
        fi
    else
        : > "$rc_file"
    fi

    {
        printf '\n%s\n' "$PATH_MARK_BEGIN"
        printf '%s\n' "$path_line"
        printf '%s\n' "$PATH_MARK_END"
    } >> "$rc_file"

    printf 'Added %s to PATH in %s (restart your terminal or source it to apply)\n' "$bin_dir" "$rc_file"
}

remove_path_block_from_file() {
    rc_file="$1"
    [ -f "$rc_file" ] || return 0
    grep -Fq "$PATH_MARK_BEGIN" "$rc_file" || return 0
    tmp_rc="${rc_file}.veysh-tmp.$$"
    cp "$rc_file" "$tmp_rc"
    awk -v begin="$PATH_MARK_BEGIN" -v end="$PATH_MARK_END" '
        $0 == begin { skip = 1; next }
        skip && $0 == end { skip = 0; next }
        !skip { print }
    ' "$rc_file" > "$tmp_rc"
    mv -f "$tmp_rc" "$rc_file"
    printf 'Removed managed Veysh PATH entry from %s\n' "$rc_file"
}

remove_all_path_blocks() {
    [ "$MODIFY_PATH" -eq 1 ] || return 0
    detected_rc="$(detect_shell_rc)"
    for cand in \
        "$detected_rc" \
        "${ZDOTDIR:-$HOME}/.zshrc" \
        "${HOME}/.bashrc" \
        "${HOME}/.bash_profile" \
        "${HOME}/.profile" \
        "${XDG_CONFIG_HOME:-$HOME/.config}/fish/config.fish"
    do
        remove_path_block_from_file "$cand"
    done
}

detect_platform

PREFIX="$DEFAULT_PREFIX"
PREFIX_EXPLICIT=0
ARCHIVE=""
URL=""
SHA256_ARG=""
SHA256_URL=""
RELEASE_DIR=""
BINARY_PATH=""
SOURCE_DIR=""
FROM_SOURCE=0
MODIFY_PATH=1
PRINT_TARGET=0
UNINSTALL=0

while [ $# -gt 0 ]; do
    case "$1" in
        --print-target)
            PRINT_TARGET=1
            shift
            ;;
        --prefix)
            [ $# -ge 2 ] || die "missing value for --prefix"
            PREFIX="$2"
            PREFIX_EXPLICIT=1
            shift 2
            ;;
        --archive)
            [ $# -ge 2 ] || die "missing value for --archive"
            ARCHIVE="$2"
            shift 2
            ;;
        --url)
            [ $# -ge 2 ] || die "missing value for --url"
            URL="$2"
            shift 2
            ;;
        --sha256)
            [ $# -ge 2 ] || die "missing value for --sha256"
            SHA256_ARG="$2"
            shift 2
            ;;
        --sha256-url)
            [ $# -ge 2 ] || die "missing value for --sha256-url"
            SHA256_URL="$2"
            shift 2
            ;;
        --release-dir)
            [ $# -ge 2 ] || die "missing value for --release-dir"
            RELEASE_DIR="$2"
            shift 2
            ;;
        --binary)
            [ $# -ge 2 ] || die "missing value for --binary"
            BINARY_PATH="$2"
            shift 2
            ;;
        --from-source)
            FROM_SOURCE=1
            if [ $# -ge 2 ]; then
                case "$2" in
                    --*) SOURCE_DIR="." ;;
                    *) SOURCE_DIR="$2"; shift ;;
                esac
            else
                SOURCE_DIR="."
            fi
            shift
            ;;
        --no-modify-path)
            MODIFY_PATH=0
            shift
            ;;
        --uninstall)
            UNINSTALL=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "unknown argument: $1"
            ;;
    esac
done

BIN_DIR="${PREFIX}/bin"
TARGET="${BIN_DIR}/veysh"

if [ "$PRINT_TARGET" -eq 1 ]; then
    printf 'os=%s arch=%s target=%s prefix=%s bin_dir=%s\n' \
        "$OS_NAME" "$ARCH_NAME" "$TARGET_TRIPLE" "$PREFIX" "$BIN_DIR"
    exit 0
fi

if [ "$UNINSTALL" -eq 1 ]; then
    if [ -e "$TARGET" ] || [ -L "$TARGET" ]; then
        rm -f "$TARGET"
        printf 'Removed %s\n' "$TARGET"
    else
        printf 'Veysh is not installed at %s\n' "$TARGET"
    fi
    remove_all_path_blocks
    exit 0
fi

MODES=0
[ -n "$ARCHIVE" ] && MODES=$((MODES + 1))
[ -n "$URL" ] && MODES=$((MODES + 1))
[ -n "$RELEASE_DIR" ] && MODES=$((MODES + 1))
[ -n "$BINARY_PATH" ] && MODES=$((MODES + 1))
[ "$FROM_SOURCE" -eq 1 ] && MODES=$((MODES + 1))

[ "$MODES" -eq 1 ] || die "specify exactly one of --archive, --url, --release-dir, --binary, or --from-source"

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/veysh-install.XXXXXX")"
STAGED=""
cleanup() {
    if [ -n "$STAGED" ] && [ -e "$STAGED" ]; then
        rm -f "$STAGED"
    fi
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM HUP

BIN_SRC=""

if [ -n "$RELEASE_DIR" ]; then
    [ -d "$RELEASE_DIR" ] || die "release directory not found: $RELEASE_DIR"
    MATCH=""
    for cand in "$RELEASE_DIR"/veysh-*-"${TARGET_TRIPLE}".tar.gz; do
        if [ -f "$cand" ]; then
            MATCH="$cand"
        fi
    done
    if [ -z "$MATCH" ]; then
        if [ "$IS_TERMUX" -eq 1 ]; then
            die "no native Termux archive found for ${TARGET_TRIPLE} in ${RELEASE_DIR}; Linux glibc binaries cannot run on Android/Termux. Use --from-source or --binary with a Termux build"
        fi
        die "no release archive matching *-${TARGET_TRIPLE}.tar.gz found in ${RELEASE_DIR}"
    fi
    ARCHIVE="$MATCH"
    if [ -z "$SHA256_ARG" ] && [ -z "$SHA256_URL" ]; then
        if [ -f "${ARCHIVE}.sha256" ]; then
            SHA256_ARG="${ARCHIVE}.sha256"
        elif [ -f "${RELEASE_DIR}/SHA256SUMS.txt" ]; then
            archive_base="$(basename "$ARCHIVE")"
            found_hash="$(awk -v f="$archive_base" '$2 == f || $2 == "*"f { print $1; exit }' "${RELEASE_DIR}/SHA256SUMS.txt")"
            [ -n "$found_hash" ] || die "no checksum entry for ${archive_base} in ${RELEASE_DIR}/SHA256SUMS.txt"
            SHA256_ARG="$found_hash"
        else
            die "no checksum file (${ARCHIVE}.sha256 or SHA256SUMS.txt) found in ${RELEASE_DIR}"
        fi
    fi
fi

if [ -n "$BINARY_PATH" ]; then
    [ -f "$BINARY_PATH" ] || die "binary not found: $BINARY_PATH"
    if [ -n "$SHA256_ARG" ]; then
        EXPECTED="$(extract_expected_hash "$SHA256_ARG")"
        verify_sha256_file "$BINARY_PATH" "$EXPECTED"
    fi
    BIN_SRC="$BINARY_PATH"
elif [ "$FROM_SOURCE" -eq 1 ]; then
    [ -f "${SOURCE_DIR}/Cargo.toml" ] || die "Cargo.toml not found in ${SOURCE_DIR}"
    command -v cargo >/dev/null 2>&1 || die "cargo is required for --from-source"
    printf 'Building Veysh release binary from %s (%s/%s)...\n' "$SOURCE_DIR" "$OS_NAME" "$ARCH_NAME"
    (cd "$SOURCE_DIR" && cargo build --release --locked)
    BIN_SRC="${SOURCE_DIR}/target/release/veysh"
    [ -f "$BIN_SRC" ] || die "expected built binary at ${BIN_SRC}"
else
    [ -n "$SHA256_ARG" ] || [ -n "$SHA256_URL" ] || die "checksum verification is mandatory (--sha256 or --sha256-url)"

    if [ -n "$URL" ]; then
        command -v curl >/dev/null 2>&1 || die "curl is required for --url downloads"
        case "$URL" in
            https://*) ;;
            *) die "only https:// URLs are permitted for downloads" ;;
        esac
        ARCHIVE="${TMP_DIR}/veysh.tar.gz"
        curl --fail --location --max-redirs 5 --silent --show-error \
            --proto '=https' --tlsv1.2 --output "$ARCHIVE" -- "$URL"
    fi

    [ -f "$ARCHIVE" ] || die "archive not found: $ARCHIVE"

    if [ -n "$SHA256_URL" ]; then
        command -v curl >/dev/null 2>&1 || die "curl is required for --sha256-url downloads"
        case "$SHA256_URL" in
            https://*) ;;
            *) die "only https:// URLs are permitted for checksum downloads" ;;
        esac
        SUM_FILE="${TMP_DIR}/veysh.sha256"
        curl --fail --location --max-redirs 5 --silent --show-error \
            --proto '=https' --tlsv1.2 --output "$SUM_FILE" -- "$SHA256_URL"
        EXPECTED="$(extract_expected_hash "$SUM_FILE")"
    else
        EXPECTED="$(extract_expected_hash "$SHA256_ARG")"
    fi

    verify_sha256_file "$ARCHIVE" "$EXPECTED"

    # Reject path traversal, absolute paths, backslashes, symlinks, hardlinks, and device nodes.
    if ! ENTRIES="$(tar -tzf "$ARCHIVE")"; then
        die "failed to list archive entries"
    fi
    printf '%s\n' "$ENTRIES" | while IFS= read -r entry; do
        case "$entry" in
            /*|..|../*|*/..|*/../*|*\\*) die "unsafe path in archive: $entry" ;;
        esac
    done
    if ! DETAILS="$(tar -tvzf "$ARCHIVE")"; then
        die "failed to inspect archive entry types"
    fi
    printf '%s\n' "$DETAILS" | while IFS= read -r line; do
        case "$line" in
            l*|h*|b*|c*) die "unsafe link or device entry in archive: $line" ;;
        esac
    done

    mkdir -p "${TMP_DIR}/extract"
    tar -xzf "$ARCHIVE" -C "${TMP_DIR}/extract"

    BIN_SRC="$(find "${TMP_DIR}/extract" -type f -name veysh | head -n 1)"
    [ -n "$BIN_SRC" ] || die "veysh binary not found inside archive"
fi

# Create target directory without privilege elevation.
mkdir -p "$BIN_DIR" || die "cannot create ${BIN_DIR} (choose a writable --prefix; do not run as root)"
[ -w "$BIN_DIR" ] || die "${BIN_DIR} is not writable (choose a writable --prefix; do not run as root)"

OLD_VER=""
if [ -x "$TARGET" ]; then
    OLD_VER="$("$TARGET" --version 2>/dev/null | awk '{print $2}' || true)"
fi

STAGED="${TARGET}.tmp.$$"
cp "$BIN_SRC" "$STAGED"
chmod 755 "$STAGED"

# Smoke-test staged binary before replacing any existing installation.
if ! NEW_VER="$("$STAGED" --version 2>/dev/null)"; then
    if [ "$IS_TERMUX" -eq 1 ]; then
        die "staged binary failed to execute on Termux (${TARGET_TRIPLE}); ensure you are installing a native Android/Termux build, not a Linux glibc binary"
    fi
    die "staged binary failed to execute on ${OS_NAME}/${ARCH_NAME} (${TARGET_TRIPLE})"
fi

mv -f "$STAGED" "$TARGET"
STAGED=""

if [ -n "$OLD_VER" ]; then
    printf 'Updated Veysh from %s to %s at %s\n' "$OLD_VER" "$NEW_VER" "$TARGET"
else
    printf 'Installed %s to %s (%s/%s)\n' "$NEW_VER" "$TARGET" "$OS_NAME" "$ARCH_NAME"
fi

append_path_block "$BIN_DIR"

if command -v veysh >/dev/null 2>&1; then
    printf "Ready! Run 'veysh' from any directory to launch.\n"
else
    printf 'Restart your terminal (or run: export PATH="%s:$%s") and type %s to launch.\n' "$BIN_DIR" "PATH" "'veysh'"
fi

if [ "$PREFIX_EXPLICIT" -eq 1 ]; then
    printf 'To uninstall: sh scripts/install.sh --uninstall --prefix "%s"\n' "$PREFIX"
else
    printf 'To uninstall: sh scripts/install.sh --uninstall\n'
fi