#!/bin/bash
#
# MUTHUR OS Terminal - Unified Installer & Upgrader
#
# This script handles BOTH fresh installation and upgrades through a single
# idempotent execution path. Every operation is safe to re-run.
#
# Usage:
#   ./install.sh          Full install/upgrade (interactive)
#   ./install.sh --quiet  Suppress non-essential prompts
#   ./install.sh --dry-run  Show detected actions, then exit before changes
#   ./install.sh --no-deps  Skip system/Rust/Node dependency installation
#   ./install.sh --no-ollama  Skip optional Ollama/offline-AI steps
#   ./install.sh --prefix ~/.local  Install user binaries under a custom prefix
#   ./install.sh --no-boot  Do not make MUTHUR the session that starts at boot
#   MUTHUR_ALLOW_PRIVILEGED_INSTALL=1 ./install.sh --quiet  Allow quiet privileged changes
#
# Supports: Arch Linux, Ubuntu/Debian, Fedora
#
# Portability: All source paths are resolved relative to script location.
# This script can be run from any directory on any target device.
#

set -euo pipefail

# ─── Script Location (portable, follows symlinks) ──────────────────────────

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}" 2>/dev/null || echo "${BASH_SOURCE[0]}")")/.." && pwd)"

# ─── Configuration ──────────────────────────────────────────────────────────

VERSION="0.1.1"
PREFIX="${MUTHUR_PREFIX:-/usr/local}"
INSTALL_DIR=""
SYSTEM_BIN="/usr/bin"
CONFIG_DIR="$HOME/.config/muthur"
DATA_DIR="$HOME/.config/xKOR_3RR0R"
SESSION_DIR="/usr/share/wayland-sessions"
DESKTOP_DIR="$HOME/.local/share/applications"

QUIET=""
DRY_RUN="false"
SKIP_DEPS="false"
SKIP_OLLAMA="false"
SKIP_BOOT="false"
ALLOW_PRIVILEGED_INSTALL="false"

case "${MUTHUR_ALLOW_PRIVILEGED_INSTALL:-}" in
    1|true|TRUE|yes|YES) ALLOW_PRIVILEGED_INSTALL="true" ;;
esac

usage() {
    cat <<EOF
Usage: ./install.sh [options]

Options:
  --quiet              Suppress non-essential prompts
  --dry-run            Print detected install plan and exit before changes
  --no-deps            Skip system, Rust, and Node dependency installation
  --no-ollama          Skip optional Ollama/offline-AI steps
  --prefix <path>      Install user binaries under <path>/bin (default: /usr/local)
  --no-boot            Do not make MUTHUR start at boot (default: boot into MUTHUR;
                       with a desktop login it autostarts after login, without
                       one it becomes the greetd autologin session)
  --help, -h          Show this help

Environment:
  MUTHUR_ALLOW_PRIVILEGED_INSTALL=1
        Allow --quiet runs to perform privileged system changes after the plan
        has been printed. Interactive runs still prompt before privileged work.
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --quiet)
            QUIET="--quiet"
            ;;
        --dry-run)
            DRY_RUN="true"
            ;;
        --no-deps)
            SKIP_DEPS="true"
            ;;
        --no-ollama)
            SKIP_OLLAMA="true"
            ;;
        --no-boot)
            SKIP_BOOT="true"
            ;;
        --prefix)
            [ "${2:-}" ] || { echo "Missing value for --prefix" >&2; exit 2; }
            PREFIX="$2"
            shift
            ;;
        --prefix=*)
            PREFIX="${1#--prefix=}"
            ;;
        --help|-h)
            usage
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
    shift
done

case "$PREFIX" in
    "~") PREFIX="$HOME" ;;
    "~/"*) PREFIX="$HOME/${PREFIX#"~/"}" ;;
esac

INSTALL_DIR="$PREFIX/bin"
SYSTEM_ASSETS="true"
case "$PREFIX" in
    /usr/local) SYSTEM_ASSETS="true" ;;
    *) SYSTEM_ASSETS="false" ;;
esac

# ─── Colors ─────────────────────────────────────────────────────────────────

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
DIM='\033[2m'
BOLD='\033[1m'
NC='\033[0m'

# ─── Helpers ────────────────────────────────────────────────────────────────

info()    { echo -e "${GREEN}[OK]${NC} $*"; }
warn()    { echo -e "${YELLOW}[!!]${NC} $*"; }
err()     { echo -e "${RED}[ERR]${NC} $*"; }
step()    { echo -e "${BLUE}[>>]${NC} $*"; }
dimtext() { echo -e "${DIM}$*${NC}"; }

PRIVILEGE_CONFIRMATIONS=""

has_privilege_confirmation() {
    case " $PRIVILEGE_CONFIRMATIONS " in
        *" $1 "*) return 0 ;;
        *) return 1 ;;
    esac
}

confirm_privileged_operation() {
    local key="$1"
    local title="$2"
    shift 2

    has_privilege_confirmation "$key" && return 0

    echo ""
    warn "Privileged operation: $title"
    while [ "$#" -gt 0 ]; do
        echo "  - $1"
        shift
    done

    if [ "$DRY_RUN" = "true" ]; then
        return 0
    fi

    if [ "$QUIET" = "--quiet" ] && [ "$ALLOW_PRIVILEGED_INSTALL" != "true" ]; then
        err "--quiet refuses privileged changes without MUTHUR_ALLOW_PRIVILEGED_INSTALL=1."
        err "Rerun interactively, use --prefix \"\$HOME/.local\", or set the env var intentionally."
        return 1
    fi

    if [ "$ALLOW_PRIVILEGED_INSTALL" = "true" ]; then
        warn "Allowed by MUTHUR_ALLOW_PRIVILEGED_INSTALL=1."
        PRIVILEGE_CONFIRMATIONS="$PRIVILEGE_CONFIRMATIONS $key"
        return 0
    fi

    if [ ! -t 0 ]; then
        err "Cannot confirm privileged operation without an interactive terminal."
        err "Use --prefix \"\$HOME/.local\" or set MUTHUR_ALLOW_PRIVILEGED_INSTALL=1 for automation."
        return 1
    fi

    local answer=""
    read -r -p "  Continue with this privileged operation? [y/N] " answer || answer=""
    case "$answer" in
        y|Y|yes|YES)
            PRIVILEGE_CONFIRMATIONS="$PRIVILEGE_CONFIRMATIONS $key"
            return 0
            ;;
        *)
            warn "Privileged operation declined: $title"
            return 1
            ;;
    esac
}

print_privileged_plan() {
    echo -e " ${BOLD}Privileged operations that may be requested:${NC}"

    if [ "$SKIP_DEPS" != "true" ]; then
        echo "  - install system packages for $OS with the distro package manager"
    fi

    if needs_sudo_for_install_dir; then
        echo "  - write launchers and binaries under $INSTALL_DIR"
    fi

    if [ "$SYSTEM_ASSETS" = "true" ]; then
        echo "  - write system command links under $SYSTEM_BIN"
        echo "  - write native session files under $SESSION_DIR"
    fi

    if [ "$SKIP_BOOT" != "true" ]; then
        echo "  - boot setup: with a desktop login manager, add a user autostart entry (no sudo)"
        echo "  - boot setup: without one, write /etc/greetd/config.toml (autologin into MUTHUR),"
        echo "    enable greetd and seatd, add the user to the seat group, set graphical.target"
    fi
    echo "  - generated launcher prompts before runtime package/service/group fixes"
    echo ""
}

is_disposable_env() {
    # Explicit override
    [ "${MUTHUR_ALLOW_ROOT:-}" = "1" ] && return 0
    # CI environments
    [ "${CI:-}" = "true" ] && return 0
    [ -n "${GITHUB_ACTIONS:-}" ] && return 0
    [ -n "${GITLAB_CI:-}" ] && return 0
    # Container (Docker, Podman, LXC, systemd-nspawn)
    [ -f /.dockerenv ] && return 0
    [ -f /run/.containerenv ] && return 0
    grep -qsw 'container' /proc/1/environ 2>/dev/null && return 0
    # Live ISO (no persistent root password, archiso marker, or tmpfs root)
    [ -d /run/archiso ] && return 0
    [ -f /etc/calamares ] && return 0
    findmnt -n -o FSTYPE / 2>/dev/null | grep -qs 'tmpfs\|squashfs\|overlay' && return 0
    # Virtual machine (optional, less strict)
    if command -v systemd-detect-virt &>/dev/null; then
        local vtype
        vtype="$(systemd-detect-virt 2>/dev/null || true)"
        [ "$vtype" != "none" ] && [ -n "$vtype" ] && return 0
    fi
    return 1
}

maybe_sudo() {
    if [ "$EUID" -eq 0 ]; then
        "$@"
    else
        sudo "$@"
    fi
}

needs_sudo_for_install_dir() {
    case "$INSTALL_DIR" in
        "$HOME"/*) return 1 ;;
        *) return 0 ;;
    esac
}

install_binary_file() {
    local source="$1"
    local target="$2"
    if needs_sudo_for_install_dir; then
        confirm_privileged_operation \
            "system-install-paths" \
            "write files under system install paths" \
            "sudo mkdir/install/chmod for $INSTALL_DIR" \
            "target file: $target" || exit 1
        maybe_sudo mkdir -p "$(dirname "$target")"
        maybe_sudo install -Dm755 "$source" "$target"
        maybe_sudo chmod 755 "$target"
    else
        mkdir -p "$(dirname "$target")"
        install -Dm755 "$source" "$target"
        chmod 755 "$target"
    fi
}

# ─── Pre-flight Checks ─────────────────────────────────────────────────────

preflight() {
    echo ""
    echo "================================================================"
    echo -e "${BOLD} MUTHUR OS TERMINAL - INSTALLER${NC}"
    echo "================================================================"
    echo ""

    # Architecture check
    ARCH=$(uname -m)
    if [ "$ARCH" != "x86_64" ]; then
        err "Unsupported architecture: $ARCH (requires x86_64)"
        exit 1
    fi

    # Root check -- allow in disposable environments, block on installed systems
    if [ "$EUID" -eq 0 ]; then
        if is_disposable_env; then
            warn "Running as root in a disposable environment."
            warn "Config will be written to /root -- acceptable for ISO/container/CI use."
        else
            err "Do not run as root/sudo on an installed system."
            err "The script elevates with sudo when needed."
            err "Override: set MUTHUR_ALLOW_ROOT=1 if you know what you are doing."
            exit 1
        fi
    fi

    # Detect existing installation
    EXISTING=""
    if [ -x "$INSTALL_DIR/muthur" ] || [ -x "$SYSTEM_BIN/muthur-os-terminal" ]; then
        EXISTING="true"
        echo -e " ${BOLD}Mode:${NC} UPGRADE (existing installation detected)"
    else
        echo -e " ${BOLD}Mode:${NC} FRESH INSTALL"
    fi

    # Detect OS
    detect_os

    # Show preflight summary
    echo ""
    echo -e " ${BOLD}Source:${NC}   $SCRIPT_DIR"
    echo -e " ${BOLD}Target:${NC}   $OS ($ARCH)"
    echo -e " ${BOLD}Version:${NC}  $VERSION"
    echo -e " ${BOLD}Binary:${NC}   $INSTALL_DIR/muthur"
    echo -e " ${BOLD}Config:${NC}   $CONFIG_DIR"
    echo -e " ${BOLD}Options:${NC}  dry-run=$DRY_RUN no-deps=$SKIP_DEPS no-ollama=$SKIP_OLLAMA system-assets=$SYSTEM_ASSETS privileged-env=$ALLOW_PRIVILEGED_INSTALL"
    echo ""
    print_privileged_plan

    # Advisory checks (non-fatal)
    check_optional_deps
}

detect_os() {
    if [ -f /etc/arch-release ]; then
        OS="arch"
    elif [ -f /etc/debian_version ]; then
        OS="debian"
    elif [ -f /etc/fedora-release ]; then
        OS="fedora"
    else
        err "Unsupported OS. Supports: Arch, Debian/Ubuntu, Fedora."
        exit 1
    fi
}

check_optional_deps() {
    dimtext "  Optional dependencies:"
    if command -v cage &>/dev/null; then
        dimtext "    native session host: installed"
    else
        dimtext "    native session host: not found (needed for boot-to-MUTHUR startup)"
    fi
    if command -v greetd &>/dev/null || systemctl is-active --quiet greetd 2>/dev/null; then
        dimtext "    greetd:  installed (session login available)"
    else
        dimtext "    greetd:  not found (install for auto-login: pacman -S greetd)"
    fi
    if command -v ollama &>/dev/null; then
        dimtext "    ollama:  installed (optional offline AI available)"
    else
        dimtext "    ollama:  not found (optional offline pack can install it)"
    fi
    echo ""
}

# ─── System Dependencies ───────────────────────────────────────────────────

install_deps() {
    step "Installing system dependencies..."
    confirm_privileged_operation \
        "system-packages" \
        "install system packages" \
        "uses sudo with pacman, apt-get, or dnf when not already root" \
        "packages include build tools, WebKit/GTK, GStreamer audio, cage, greetd, seatd, and polkit" || exit 1

    case $OS in
        arch)
            maybe_sudo pacman -Sy --noconfirm --needed \
                base-devel curl wget file openssl xdg-utils \
                gtk3 libappindicator-gtk3 librsvg webkit2gtk-4.1 \
                cage greetd seatd polkit mesa ttf-dejavu \
                gst-plugins-base gst-plugins-good
            ;;
        debian)
            maybe_sudo apt-get update -qq
            maybe_sudo apt-get install -y -qq \
                build-essential curl wget file xdg-utils \
                libssl-dev libgtk-3-dev libayatana-appindicator3-dev \
                librsvg2-dev libwebkit2gtk-4.1-dev \
                cage greetd seatd policykit-1 fonts-dejavu-core \
                gstreamer1.0-plugins-base gstreamer1.0-plugins-good
            ;;
        fedora)
            maybe_sudo dnf install -y -q \
                gcc gcc-c++ make curl wget file xdg-utils \
                openssl-devel gtk3-devel libappindicator-gtk3-devel \
                librsvg2-devel webkit2gtk4.1-devel \
                cage greetd seatd polkit dejavu-sans-mono-fonts \
                gstreamer1-plugins-base gstreamer1-plugins-good
            ;;
    esac

    info "System dependencies satisfied"
}

# ─── Toolchain ─────────────────────────────────────────────────────────────

# rustup puts cargo in ~/.cargo/bin, which non-interactive shells (ssh, CI,
# --no-deps reruns) do not have on PATH. Load it when it is there.
load_rust_env() {
    if ! command -v cargo &>/dev/null && [ -f "$HOME/.cargo/env" ]; then
        # shellcheck disable=SC1091
        source "$HOME/.cargo/env"
    fi
}

install_rust() {
    load_rust_env
    if command -v rustc &>/dev/null; then
        info "Rust $(rustc --version | cut -d' ' -f2)"
    else
        step "Installing Rust toolchain..."
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
        source "$HOME/.cargo/env"
        info "Rust installed"
    fi
}

install_node() {
    if command -v node &>/dev/null; then
        info "Node.js $(node --version)"
    else
        step "Installing Node.js via nvm..."

        # nvm refuses to run when PREFIX/NPM_CONFIG_PREFIX are set.
        # Our own PREFIX variable (install path) and any inherited npm prefix
        # must be cleared before nvm can operate.
        local _saved_prefix="${PREFIX:-}"
        unset PREFIX NPM_CONFIG_PREFIX npm_config_prefix

        curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.0/install.sh | bash
        export NVM_DIR="$HOME/.nvm"
        [ -s "$NVM_DIR/nvm.sh" ] && \. "$NVM_DIR/nvm.sh"

        if ! command -v nvm &>/dev/null; then
            err "nvm failed to load. Check ~/.nvm/nvm.sh exists."
            PREFIX="$_saved_prefix"
            return 1
        fi

        nvm install 24
        nvm use 24

        # Restore installer PREFIX
        PREFIX="$_saved_prefix"
        info "Node.js installed"
    fi
}

install_ollama() {
    if command -v ollama &>/dev/null; then
        info "Ollama available"
    else
        step "Installing Ollama for AI features..."
        curl -fsSL https://ollama.com/install.sh | sh 2>/dev/null || {
            warn "Ollama install failed (non-fatal). Install manually: https://ollama.com"
            return 0
        }
        info "Ollama installed"
    fi

    # Pull model if ollama is available and running
    if command -v ollama &>/dev/null; then
        if ! pgrep -x "ollama" >/dev/null 2>&1; then
            ollama serve >/dev/null 2>&1 &
            sleep 2
        fi
        step "Pulling AI model (llama3.2)..."
        ollama pull llama3.2 2>/dev/null || warn "Model pull failed - retry with: ollama pull llama3.2"
    fi
}

run_health_check() {
    if [ -f "$SCRIPT_DIR/scripts/muthur-health-check.sh" ]; then
        step "Running installer health check..."
        bash "$SCRIPT_DIR/scripts/muthur-health-check.sh" || warn "Health check reported warnings/errors; continuing installer path"
    fi
}

offer_offline_pack() {
    if [ "$QUIET" = "--quiet" ]; then
        dimtext "  Offline pack skipped in quiet mode"
        return 0
    fi

    if [ ! -f "$SCRIPT_DIR/scripts/muthur-offline-pack.sh" ]; then
        warn "Offline pack helper missing"
        return 0
    fi

    local pack_state
    pack_state="$(bash "$SCRIPT_DIR/scripts/muthur-offline-pack.sh" --status 2>/dev/null || true)"

    if [ "$pack_state" = "current" ]; then
        dimtext "  Offline pack current"
        return 0
    fi

    echo ""
    echo -e "${BOLD}Optional offline pack${NC}"
    if [ "$pack_state" = "stale" ]; then
        echo "  Your offline pack is installed but needs a refresh."
        echo "  If accepted, existing selected modules update automatically."
        read -r -p "  Update optional offline pack now? [y/N] " answer || answer=""
    else
        echo "  AI model, local docs, wiki archive, and map bundles can be added now."
        echo "  Large downloads are voluntary and can be skipped."
        read -r -p "  Install optional offline pack now? [y/N] " answer || answer=""
    fi
    case "$answer" in
        y|Y)
            if [ "$pack_state" = "stale" ]; then
                if [ "$SKIP_OLLAMA" = "true" ]; then
                    MUTHUR_OFFLINE_AI=0 bash "$SCRIPT_DIR/scripts/muthur-offline-pack.sh" --auto || warn "Offline pack update did not finish cleanly"
                else
                    bash "$SCRIPT_DIR/scripts/muthur-offline-pack.sh" --auto || warn "Offline pack update did not finish cleanly"
                fi
            else
                if [ "$SKIP_OLLAMA" = "true" ]; then
                    MUTHUR_OFFLINE_AI=0 bash "$SCRIPT_DIR/scripts/muthur-offline-pack.sh" --install || warn "Offline pack step did not finish cleanly"
                else
                    bash "$SCRIPT_DIR/scripts/muthur-offline-pack.sh" --install || warn "Offline pack step did not finish cleanly"
                fi
            fi
            ;;
        *)
            dimtext "  Offline pack skipped. Run later: muthur-offline-pack --install"
            ;;
    esac
}

# ─── Build ─────────────────────────────────────────────────────────────────

build_app() {
    echo ""
    step "Building MUTHUR OS Terminal (5-10 minutes)..."

    cd "$SCRIPT_DIR"

    step "[1/2] Installing frontend dependencies..."
    npm ci --legacy-peer-deps 2>/dev/null || npm install --legacy-peer-deps
    info "Dependencies installed"

    step "[2/2] Compiling application (frontend + backend + terminal CLI)..."
    npm run build
    npm run build:cli
    load_rust_env
    if ! command -v cargo &>/dev/null; then
        err "cargo not found. Install Rust (https://rustup.rs) or rerun without --no-deps."
        exit 1
    fi
    cd "$SCRIPT_DIR/src-tauri"
    cargo build --release
    cd "$SCRIPT_DIR"
    info "Build complete"
}

# ─── Install / Upgrade Assets ──────────────────────────────────────────────

install_assets() {
    echo ""
    step "Deploying MUTHUR assets..."

    # ── Core Binary ──
    # Find the built binary (try multiple known locations)
    local binary=""
    for candidate in \
        "$SCRIPT_DIR/src-tauri/target/release/muthur-os-terminal" \
        "$SCRIPT_DIR/src-tauri/target/release/bundle/appimage/"*".AppImage"; do
        if [ -f "$candidate" ]; then
            binary="$candidate"
            break
        fi
    done

    if [ -z "$binary" ]; then
        err "Build artifact not found. Build may have failed."
        exit 1
    fi

    install_binary_file "$binary" "$INSTALL_DIR/muthur-bin"

    # Create launcher wrapper (self-healing: installs missing deps, configures seat)
    local wrapper="$INSTALL_DIR/muthur"
    cat > /tmp/muthur-launcher << 'WRAPPER'
#!/bin/bash
# MUTHUR OS Terminal launcher
# Auto-detects and fixes missing dependencies before starting.

# Any argument is a terminal-only CLI command (muthur status, muthur config
# show, muthur --help). It must never start the graphical session, so this
# check runs before the display/compositor logic below.
if [ "$#" -gt 0 ]; then
    MUTHUR_BIN_DIR="$(dirname "$(readlink -f "$0")")"
    MUTHUR_CLI="$MUTHUR_BIN_DIR/muthur-cli"
    # Packs live next to this install's prefix, whatever --prefix was used.
    export MUTHUR_PACKS_DIR="${MUTHUR_PACKS_DIR:-$MUTHUR_BIN_DIR/../share/muthur/packs}"
    if [ ! -x "$MUTHUR_CLI" ]; then
        echo "muthur: terminal CLI not installed at $MUTHUR_CLI" >&2
        echo "Rebuild it from the source folder with: npm run build:cli && ./install.sh" >&2
        exit 127
    fi
    exec "$MUTHUR_CLI" "$@"
fi

if [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; then
    exec muthur-bin "$@"
fi

PRIVILEGED_APPROVALS=""

confirm_launcher_privileged() {
    local key="$1"
    local title="$2"
    shift 2

    case " $PRIVILEGED_APPROVALS " in
        *" $key "*) return 0 ;;
    esac

    echo "MUTHUR launcher privileged operation: $title"
    while [ "$#" -gt 0 ]; do
        echo "  - $1"
        shift
    done

    if [ "${MUTHUR_LAUNCHER_ALLOW_PRIVILEGED:-}" = "1" ]; then
        echo "  Allowed by MUTHUR_LAUNCHER_ALLOW_PRIVILEGED=1"
        PRIVILEGED_APPROVALS="$PRIVILEGED_APPROVALS $key"
        return 0
    fi

    if [ ! -t 0 ]; then
        echo "Refusing privileged launcher change without an interactive terminal." >&2
        echo "Set MUTHUR_LAUNCHER_ALLOW_PRIVILEGED=1 only if this is intentional." >&2
        exit 1
    fi

    local answer=""
    read -r -p "Continue? [y/N] " answer || answer=""
    case "$answer" in
        y|Y|yes|YES)
            PRIVILEGED_APPROVALS="$PRIVILEGED_APPROVALS $key"
            ;;
        *)
            echo "Privileged launcher operation declined." >&2
            exit 1
            ;;
    esac
}

# --- Auto-install missing packages ---
install_missing() {
    local missing=()
    command -v cage &>/dev/null || missing+=(cage)
    command -v seatd &>/dev/null || missing+=(seatd)
    [ ${#missing[@]} -eq 0 ] && return 0

    echo "Installing missing dependencies: ${missing[*]}"
    confirm_launcher_privileged \
        "missing-packages" \
        "install missing runtime packages" \
        "sudo package manager install for: ${missing[*]}"
    if command -v pacman &>/dev/null; then
        sudo pacman -S --noconfirm --needed "${missing[@]}"
    elif command -v apt-get &>/dev/null; then
        sudo apt-get install -y "${missing[@]}"
    elif command -v dnf &>/dev/null; then
        sudo dnf install -y "${missing[@]}"
    else
        echo "Cannot auto-install: ${missing[*]}. Install manually." >&2
        exit 1
    fi
}
install_missing

# --- Ensure seatd service is enabled and running ---
if ! systemctl is-active --quiet seatd 2>/dev/null; then
    confirm_launcher_privileged \
        "seatd-service" \
        "enable/start seatd service" \
        "sudo systemctl enable seatd" \
        "sudo systemctl start seatd"
    sudo systemctl enable seatd 2>/dev/null || true
    sudo systemctl start seatd 2>/dev/null || true
    sleep 0.3
fi

# --- Ensure user is in seat group (apply immediately) ---
if ! id -nG | grep -qw seat; then
    confirm_launcher_privileged \
        "seat-group" \
        "add current user to seat group" \
        "sudo usermod -aG seat $USER"
    sudo usermod -aG seat "$USER"
    exec sg seat -c "$0 $*"
fi

# --- Ensure XDG_RUNTIME_DIR exists (critical for Wayland socket) ---
if [ -z "${XDG_RUNTIME_DIR:-}" ]; then
    XDG_RUNTIME_DIR="/run/user/$(id -u)"
    if [ ! -d "$XDG_RUNTIME_DIR" ]; then
        confirm_launcher_privileged \
            "xdg-runtime-dir" \
            "create runtime directory under /run/user" \
            "sudo mkdir/chown/chmod $XDG_RUNTIME_DIR"
        sudo mkdir -p "$XDG_RUNTIME_DIR"
        sudo chown "$(id -u):$(id -g)" "$XDG_RUNTIME_DIR"
        sudo chmod 0700 "$XDG_RUNTIME_DIR"
    fi
    export XDG_RUNTIME_DIR
fi

export WLR_RENDERER_ALLOW_SOFTWARE=1
export GDK_BACKEND=wayland
export XDG_SESSION_TYPE=wayland

USE_SOFTWARE=0
for dmi in /sys/class/dmi/id/sys_vendor /sys/class/dmi/id/product_name /sys/class/dmi/id/board_vendor; do
    if grep -qi 'vmware\|virtualbox\|qemu\|kvm\|hyperv\|parallels\|innotek\|bochs' "$dmi" 2>/dev/null; then
        USE_SOFTWARE=1
        break
    fi
done
if [ "$USE_SOFTWARE" = "0" ] && command -v systemd-detect-virt &>/dev/null; then
    if [ "$(systemd-detect-virt 2>/dev/null)" != "none" ]; then
        USE_SOFTWARE=1
    fi
fi
if ! ls /dev/dri/renderD* &>/dev/null 2>&1; then
    USE_SOFTWARE=1
fi

if [ "$USE_SOFTWARE" = "1" ]; then
    export WLR_RENDERER=pixman
    export LIBGL_ALWAYS_SOFTWARE=1
    export GALLIUM_DRIVER=llvmpipe
    export WLR_NO_HARDWARE_CURSORS=1
    export WEBKIT_DISABLE_COMPOSITING_MODE=1
    export WEBKIT_DISABLE_DMABUF_RENDERER=1
    export WEBKIT_DISABLE_GPU_PROCESS=1
    export WEBKIT_HARDWARE_ACCELERATION_POLICY=never
fi

# --- Startup logging ---
LOGDIR="${HOME}/.local/state/muthur"
mkdir -p "$LOGDIR"
LOGFILE="$LOGDIR/startup.log"
{
    echo "=== MUTHUR startup $(date '+%Y-%m-%d %H:%M:%S') ==="
    echo "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR"
    echo "USE_SOFTWARE=$USE_SOFTWARE"
    for dmi in /sys/class/dmi/id/sys_vendor /sys/class/dmi/id/product_name /sys/class/dmi/id/board_vendor; do
        [ -r "$dmi" ] && echo "DMI $(basename "$dmi")=$(cat "$dmi" 2>/dev/null)"
    done
    command -v systemd-detect-virt &>/dev/null && echo "systemd-detect-virt=$(systemd-detect-virt 2>/dev/null)"
    echo "WLR_RENDERER=${WLR_RENDERER:-<unset>}"
    echo "WLR_RENDERER_ALLOW_SOFTWARE=${WLR_RENDERER_ALLOW_SOFTWARE:-<unset>}"
    echo "WLR_NO_HARDWARE_CURSORS=${WLR_NO_HARDWARE_CURSORS:-<unset>}"
    echo "GDK_BACKEND=${GDK_BACKEND:-<unset>}"
    echo "LIBGL_ALWAYS_SOFTWARE=${LIBGL_ALWAYS_SOFTWARE:-<unset>}"
    echo "GALLIUM_DRIVER=${GALLIUM_DRIVER:-<unset>}"
    echo "WEBKIT_DISABLE_COMPOSITING_MODE=${WEBKIT_DISABLE_COMPOSITING_MODE:-<unset>}"
    echo "WEBKIT_DISABLE_DMABUF_RENDERER=${WEBKIT_DISABLE_DMABUF_RENDERER:-<unset>}"
    echo "WEBKIT_DISABLE_GPU_PROCESS=${WEBKIT_DISABLE_GPU_PROCESS:-<unset>}"
    echo "WEBKIT_HARDWARE_ACCELERATION_POLICY=${WEBKIT_HARDWARE_ACCELERATION_POLICY:-<unset>}"
    echo "CMD: cage -- muthur-bin $*"
} >> "$LOGFILE" 2>&1

# Run cage in foreground (not -d) so child inherits the full Wayland session
cage -- muthur-bin "$@" >> "$LOGFILE" 2>&1
EXIT_CODE=$?
echo "EXIT_CODE=$EXIT_CODE ($(date '+%H:%M:%S'))" >> "$LOGFILE"
if [ "$EXIT_CODE" -ne 0 ]; then
    sleep 2
fi
exit $EXIT_CODE
WRAPPER
    install_binary_file /tmp/muthur-launcher "$wrapper"
    rm -f /tmp/muthur-launcher

    # Symlink to standard system path only for the default system install.
    if [ "$SYSTEM_ASSETS" = "true" ]; then
        confirm_privileged_operation \
            "system-binary-link" \
            "write system command link" \
            "sudo ln -sf $INSTALL_DIR/muthur-bin $SYSTEM_BIN/muthur-os-terminal" || exit 1
        maybe_sudo ln -sf "$INSTALL_DIR/muthur-bin" "$SYSTEM_BIN/muthur-os-terminal"
    else
        dimtext "  System symlink skipped for custom prefix"
    fi
    info "Binary: $INSTALL_DIR/muthur"

    # ── Terminal-only CLI (muthur status / config / --help) ──
    if [ -f "$SCRIPT_DIR/dist-cli/muthur.cjs" ]; then
        install_binary_file "$SCRIPT_DIR/dist-cli/muthur.cjs" "$INSTALL_DIR/muthur-cli"
        info "Command: $INSTALL_DIR/muthur-cli (also: muthur <command>)"
    else
        warn "Terminal CLI not built (dist-cli/muthur.cjs missing); run: npm run build:cli"
    fi

    # ── Content packs (offline wiki, games) read by muthur wiki / package ──
    local packs_dir="$PREFIX/share/muthur/packs"
    local run=""
    if needs_sudo_for_install_dir; then
        confirm_privileged_operation \
            "system-install-paths" \
            "write files under system install paths" \
            "sudo install content packs into $packs_dir" || exit 1
        run="maybe_sudo"
    fi
    $run rm -rf "${packs_dir:?}.new"
    $run mkdir -p "$packs_dir.new"
    local pack
    for pack in "$SCRIPT_DIR"/packs/*/ "$SCRIPT_DIR"/games/*/; do
        [ -f "${pack}manifest.json" ] && $run cp -r "${pack%/}" "$packs_dir.new/"
    done
    $run rm -rf "${packs_dir:?}"
    $run mv "$packs_dir.new" "$packs_dir"
    info "Content packs: $packs_dir ($(find "$packs_dir" -mindepth 1 -maxdepth 1 -type d | wc -l) installed)"

    # Record the prefix so uninstall.sh removes commands from the same place.
    mkdir -p "$CONFIG_DIR"
    printf '%s\n' "$PREFIX" > "$CONFIG_DIR/install-prefix"
    dimtext "  Install prefix recorded: $CONFIG_DIR/install-prefix"

    # ── CLI Utilities ──
    if [ -f "$SCRIPT_DIR/packaging/bin/kys" ]; then
        install_binary_file "$SCRIPT_DIR/packaging/bin/kys" "$INSTALL_DIR/kys"
        info "Command: $INSTALL_DIR/kys"
    fi
    if [ -f "$SCRIPT_DIR/scripts/muthur-offline-pack.sh" ]; then
        install_binary_file "$SCRIPT_DIR/scripts/muthur-offline-pack.sh" "$INSTALL_DIR/muthur-offline-pack"
        info "Command: $INSTALL_DIR/muthur-offline-pack (voluntary AI/wiki/maps packs)"
    fi

    if [ -f "$SCRIPT_DIR/packaging/bin/muthur-ui" ]; then
        install_binary_file "$SCRIPT_DIR/packaging/bin/muthur-ui" "$INSTALL_DIR/muthur-ui"
        info "Command: $INSTALL_DIR/muthur-ui"
    fi

    # ── Session Infrastructure ──
    if [ "$SYSTEM_ASSETS" = "true" ] && [ -f "$SCRIPT_DIR/packaging/muthur-session" ]; then
        confirm_privileged_operation \
            "system-session-files" \
            "write native session files" \
            "sudo install $SYSTEM_BIN/muthur-session" \
            "sudo install $SESSION_DIR/muthur.desktop" || exit 1
        maybe_sudo install -Dm755 "$SCRIPT_DIR/packaging/muthur-session" "$SYSTEM_BIN/muthur-session"
        maybe_sudo chmod 755 "$SYSTEM_BIN/muthur-session"
        info "Session: $SYSTEM_BIN/muthur-session"
    fi

    if [ "$SYSTEM_ASSETS" = "true" ] && [ -f "$SCRIPT_DIR/packaging/muthur-session.desktop" ]; then
        maybe_sudo mkdir -p "$SESSION_DIR"
        maybe_sudo install -Dm644 "$SCRIPT_DIR/packaging/muthur-session.desktop" "$SESSION_DIR/muthur.desktop"
        info "Session entry: $SESSION_DIR/muthur.desktop"
    elif [ "$SYSTEM_ASSETS" != "true" ]; then
        dimtext "  Native session files skipped for custom prefix"
    fi

    # ── Desktop Entry ──
    mkdir -p "$DESKTOP_DIR"
    if [ -f "$SCRIPT_DIR/packaging/muthur.desktop" ]; then
        install -Dm644 "$SCRIPT_DIR/packaging/muthur.desktop" "$DESKTOP_DIR/muthur.desktop"
    else
        cat > "$DESKTOP_DIR/muthur.desktop" << 'EOF'
[Desktop Entry]
Version=1.0
Type=Application
Name=MUTHUR OS Terminal
Comment=Cinematic terminal interface with AI integration
Exec=muthur-os-terminal
Icon=utilities-terminal
Terminal=false
Categories=System;TerminalEmulator;
Keywords=terminal;shell;muthur;ai;
EOF
    fi
    if command -v update-desktop-database &>/dev/null; then
        update-desktop-database "$DESKTOP_DIR" 2>/dev/null || true
    fi
    info "Desktop entry: $DESKTOP_DIR/muthur.desktop"

    # ── User Configuration (preserve existing) ──
    mkdir -p "$CONFIG_DIR"
    mkdir -p "$DATA_DIR/crash_reports"
    mkdir -p "$DATA_DIR/logs"

    if [ -f "$SCRIPT_DIR/examples/config.toml.example" ] && [ ! -f "$CONFIG_DIR/config.toml" ]; then
        cp "$SCRIPT_DIR/examples/config.toml.example" "$CONFIG_DIR/config.toml"
        info "Config template: $CONFIG_DIR/config.toml"
    else
        dimtext "  Config preserved: $CONFIG_DIR/config.toml"
    fi

    # ── Compositor Profiles (reference copies, always refreshed) ──
    # ── Session hardening blueprints (reference copies, never auto-applied) ──
    mkdir -p "$CONFIG_DIR/kiosk"
    if [ -d "$SCRIPT_DIR/packaging/kiosk" ]; then
        cp -f "$SCRIPT_DIR/packaging/kiosk/"* "$CONFIG_DIR/kiosk/" 2>/dev/null || true
        dimtext "  Session hardening blueprints: $CONFIG_DIR/kiosk/"
    fi
}

# ─── Verification ──────────────────────────────────────────────────────────

verify_installation() {
    echo ""
    step "Verifying installation..."

    local errors=0

    # Binary check
    if [ -x "$INSTALL_DIR/muthur" ]; then
        local size
        size=$(du -h "$INSTALL_DIR/muthur" | cut -f1)
        info "Binary OK ($size)"
    else
        err "Binary missing: $INSTALL_DIR/muthur"
        errors=$((errors + 1))
    fi

    # Terminal CLI check: run it, do not just look for the file
    if "$INSTALL_DIR/muthur-cli" --version >/dev/null 2>&1; then
        info "Terminal CLI OK ($("$INSTALL_DIR/muthur-cli" --version))"
    else
        err "Terminal CLI does not run: $INSTALL_DIR/muthur-cli --version"
        errors=$((errors + 1))
    fi

    # Symlink check
    if [ "$SYSTEM_ASSETS" != "true" ]; then
        dimtext "  Symlink check skipped for custom prefix"
    elif [ -L "$SYSTEM_BIN/muthur-os-terminal" ]; then
        info "Symlink OK: $SYSTEM_BIN/muthur-os-terminal"
    else
        warn "Symlink missing (non-fatal)"
    fi

    # CLI utilities
    [ -x "$INSTALL_DIR/muthur-ui" ] && info "muthur-ui OK" || warn "muthur-ui missing"
    [ -x "$INSTALL_DIR/kys" ] && info "kys OK" || warn "kys missing"

    # Config directories
    [ -d "$CONFIG_DIR" ] && info "Config dir OK" || warn "Config dir missing"
    [ -d "$DATA_DIR" ] && info "Data dir OK" || warn "Data dir missing"

    if [ $errors -gt 0 ]; then
        err "Installation verification failed ($errors errors)"
        exit 1
    fi
}

# ─── Autostart Setup ──────────────────────────────────────────────────────

# Prints the systemd unit name behind display-manager.service (lightdm, gdm,
# sddm, greetd, ...) or nothing when the machine has no graphical login.
detect_display_manager() {
    local link="/etc/systemd/system/display-manager.service"
    if [ -L "$link" ]; then
        basename "$(readlink -f "$link")" .service
    fi
}

# The account greetd runs its greeter as differs between distros.
greetd_greeter_user() {
    local candidate
    for candidate in greeter _greetd greetd; do
        if id "$candidate" &>/dev/null; then
            echo "$candidate"
            return 0
        fi
    done
    echo "greeter"
}

# A desktop login manager already owns the screen, so MUTHUR starts fullscreen
# right after login through XDG autostart. No root access is needed.
enable_desktop_autostart() {
    local autostart_dir="$HOME/.config/autostart"
    local target="$autostart_dir/muthur-autostart.desktop"
    mkdir -p "$autostart_dir"
    sed "s|^Exec=.*|Exec=$INSTALL_DIR/muthur-bin|" \
        "$SCRIPT_DIR/packaging/muthur-autostart.desktop" > "$target"
    info "Autostart: $target"
    echo "  MUTHUR opens fullscreen as soon as you log in to $1."
}

# No graphical login exists: greetd logs the user straight into the MUTHUR
# session (cage + muthur-bin). The default session keeps a text login that
# also starts MUTHUR, so a crash or logout never leaves the machine stuck.
enable_greetd_boot() {
    local user="${SUDO_USER:-$USER}"
    local config="/etc/greetd/config.toml"
    local greeter
    greeter="$(greetd_greeter_user)"

    if [ ! -x "$SYSTEM_BIN/muthur-session" ]; then
        warn "Boot setup skipped: $SYSTEM_BIN/muthur-session is missing (custom --prefix)."
        return 0
    fi
    if ! command -v greetd &>/dev/null || ! command -v cage &>/dev/null; then
        warn "Boot setup skipped: greetd or cage is not installed (rerun without --no-deps)."
        return 0
    fi

    confirm_privileged_operation \
        "boot-session" \
        "boot straight into MUTHUR" \
        "write $config (the old file is kept as $config.muthur-backup)" \
        "sudo systemctl enable greetd seatd" \
        "sudo usermod -aG seat $user" \
        "sudo systemctl set-default graphical.target" || {
            warn "Boot setup skipped. Start MUTHUR manually with: muthur"
            return 0
        }

    if [ -f "$config" ] && [ ! -f "$config.muthur-backup" ]; then
        maybe_sudo cp "$config" "$config.muthur-backup"
    fi
    maybe_sudo mkdir -p "$(dirname "$config")"
    maybe_sudo tee "$config" >/dev/null <<GREETD
# Written by the MUTHUR installer. Restore the previous file from
# $config.muthur-backup to undo.
[terminal]
vt = 1

[default_session]
command = "agreety --cmd $SYSTEM_BIN/muthur-session"
user = "$greeter"

[initial_session]
command = "$SYSTEM_BIN/muthur-session"
user = "$user"
GREETD
    maybe_sudo systemctl enable seatd.service greetd.service
    maybe_sudo usermod -aG seat "$user" 2>/dev/null || true
    maybe_sudo systemctl set-default graphical.target
    info "Boot session: greetd logs $user into MUTHUR at startup"
    echo "  Reboot to start MUTHUR. Undo with: muthur-ui disable"
}

setup_boot_session() {
    if [ "$SKIP_BOOT" = "true" ]; then
        dimtext "  Boot setup skipped (--no-boot). Launch with: muthur"
        return 0
    fi

    step "Configuring MUTHUR to start at boot..."
    local dm
    dm="$(detect_display_manager)"
    case "$dm" in
        ""|greetd)
            enable_greetd_boot
            ;;
        *)
            enable_desktop_autostart "$dm"
            ;;
    esac
}

# ─── Summary ───────────────────────────────────────────────────────────────

print_summary() {
    echo ""
    echo "================================================================"
    if [ -n "$EXISTING" ]; then
        echo -e "${GREEN} UPGRADE COMPLETE${NC} - MUTHUR OS Terminal v$VERSION"
    else
        echo -e "${GREEN} INSTALLATION COMPLETE${NC} - MUTHUR OS Terminal v$VERSION"
    fi
    echo "================================================================"
    echo ""
    echo "  Commands:"
    echo "    muthur               Launch MUTHUR OS Terminal"
    echo "    muthur-ui enable     Enable fullscreen autostart"
    echo "    muthur-ui disable    Disable autostart"
    echo "    muthur-ui status     Show current configuration"
    echo "    kys                  System shutdown (10s countdown)"
    echo ""
    echo "  Configuration:"
    echo "    $CONFIG_DIR/config.toml"
    echo ""
    echo "  Native Session (advanced):"
    echo "    See: $CONFIG_DIR/kiosk/README-KIOSK.md"
    echo ""
    if command -v ollama &>/dev/null; then
        echo "  AI Features:"
        echo "    Ensure 'ollama serve' is running"
        echo "    Model: ollama pull llama3.2"
        echo ""
    fi
    echo "  Documentation:"
    echo "    https://github.com/krko2n/Muthur-os-terminal"
    echo ""
}

# ─── Error Handler ─────────────────────────────────────────────────────────

handle_error() {
    echo ""
    err "================================================================"
    err " INSTALLATION FAILED"
    err "================================================================"
    echo ""
    echo "  Log: /tmp/muthur-install.log"
    echo "  Report: https://github.com/krko2n/Muthur-os-terminal/issues/new"
    echo ""
    exit 1
}

trap 'handle_error' ERR

# ─── Main ──────────────────────────────────────────────────────────────────

main() {
    if [ "$DRY_RUN" != "true" ]; then
        exec > >(tee /tmp/muthur-install.log)
        exec 2>&1
    fi

    preflight
    if [ "$DRY_RUN" = "true" ]; then
        info "Dry run complete. No files were changed."
        exit 0
    fi

    if [ "$SKIP_DEPS" = "true" ]; then
        warn "Skipping system, Rust, and Node dependency installation (--no-deps)"
    else
        install_deps
        install_rust
        install_node
    fi
    load_rust_env
    run_health_check
    build_app
    install_assets
    offer_offline_pack
    verify_installation
    setup_boot_session
    print_summary
}

main
