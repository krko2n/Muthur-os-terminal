#!/bin/bash

# MUTHUR OS Terminal - Professional Update Flow
# Syncs the source, then lets install.sh build and install everything it
# installs the first time, with a clean progress display.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

ESC=$'\033'
HIDE="${ESC}[?25l"
SHOW="${ESC}[?25h"
CLEAR="${ESC}[2K"
UP="${ESC}[1A"
GREEN="${ESC}[32m"
RED="${ESC}[31m"
CYAN="${ESC}[36m"
DIM="${ESC}[2m"
BOLD="${ESC}[1m"
RESET="${ESC}[0m"

BUILD_LOG="${TMPDIR:-/tmp}/muthur-update-build.log"
START_TIME=$SECONDS

SUDO_KEEPER_PID=""
STASHED=""
KEPT_BRANCH=""
cleanup() {
    [ -n "$SUDO_KEEPER_PID" ] && kill "$SUDO_KEEPER_PID" 2>/dev/null || true
    restore_changes
    printf "%b" "$SHOW"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

draw_frame() {
    printf "\n"
    printf "  ${BOLD}${CYAN}+--------------------------------------------------+${RESET}\n"
    printf "  ${BOLD}${CYAN}|${RESET}  ${GREEN}MUTHUR OS TERMINAL${RESET}  ${DIM}// UPDATE CONTROL${RESET}       ${BOLD}${CYAN}|${RESET}\n"
    printf "  ${BOLD}${CYAN}+--------------------------------------------------+${RESET}\n"
    printf "\n"
}

draw_progress() {
    local percent=$1
    local label=$2
    local width=42
    local filled=$((percent * width / 100))
    local empty=$((width - filled))
    local elapsed=$((SECONDS - START_TIME))
    local mins
    local secs
    mins=$(printf "%02d" $((elapsed / 60)))
    secs=$(printf "%02d" $((elapsed % 60)))

    local bar_fill
    local bar_empty
    bar_fill=$(printf '%*s' "$filled" | tr ' ' '=')
    bar_empty=$(printf '%*s' "$empty" | tr ' ' '.')

    printf "\r${CLEAR}  ${DIM}%s:%s${RESET}  ${GREEN}[%-42s]${RESET} ${GREEN}%3d%%${RESET}" "$mins" "$secs" "${bar_fill}${bar_empty}" "$percent"
    printf "\n${CLEAR}  ${DIM}%s${RESET}" "$label"
}

rewind_progress() {
    printf "\r${CLEAR}${UP}\r${CLEAR}"
}

fail() {
    rewind_progress || true
    printf "\n\n  ${RED}${BOLD}UPDATE FAILED${RESET}\n"
    printf "  ${DIM}%s${RESET}\n" "$1"
    if [ -f "$BUILD_LOG" ]; then
        printf "\n  ${BOLD}Last build output:${RESET}\n"
        tail -20 "$BUILD_LOG" | sed 's/^/    /'
    fi
    printf "\n"
    exit 1
}

run_step() {
    local percent=$1
    local label=$2
    shift 2
    rewind_progress
    draw_progress "$percent" "$label"
    "$@" >> "$BUILD_LOG" 2>&1
}

# Local changes are set aside during the update and always come back, also
# when it fails.
set_changes_aside() {
    [ -z "$(git status --porcelain)" ] && return 0
    git stash push --quiet --include-untracked -m "before make update" >> "$BUILD_LOG" 2>&1 \
        || fail "Your local changes could not be set aside. Commit them, then try again."
    STASHED="true"
}

restore_changes() {
    [ "$STASHED" = "true" ] || return 0
    STASHED=""
    if ! git stash pop --quiet >/dev/null 2>&1; then
        git reset --hard --quiet
        printf "\n  Your local changes clash with the new version. They are safe in: git stash list\n"
    fi
}

sync_source() {
    git pull --ff-only origin main --quiet >> "$BUILD_LOG" 2>&1 && return 0
    # Commits of your own, or upstream was rewritten: keep the old state on a branch.
    KEPT_BRANCH="before-update-$(date +%Y%m%d-%H%M%S)"
    git branch "$KEPT_BRANCH" >> "$BUILD_LOG" 2>&1 || fail "Your own commits could not be kept."
    git reset --hard origin/main --quiet >> "$BUILD_LOG" 2>&1 || fail "Could not switch to the latest version."
}

# The folder install.sh recorded, so an update never makes a second install.
install_prefix() {
    local record="$HOME/.config/muthur/install-prefix"
    if [ -s "$record" ]; then
        head -n1 "$record"
    else
        echo "${MUTHUR_PREFIX:-/usr/local}"
    fi
}

load_toolchains() {
    [ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env" || true
    unset PREFIX NPM_CONFIG_PREFIX npm_config_prefix
    export NVM_DIR="${NVM_DIR:-$HOME/.nvm}"
    [ -s "$NVM_DIR/nvm.sh" ] && . "$NVM_DIR/nvm.sh" || true
}

PREFIX_DIR="$(install_prefix)"

printf "%b" "$HIDE"
rm -f "$BUILD_LOG"

# Acquire sudo credentials up front (before progress display hides the prompt)
if [ "$EUID" -ne 0 ] && [ "${PREFIX_DIR#"$HOME"/}" = "$PREFIX_DIR" ]; then
    printf "%b" "$SHOW"
    echo "  Sudo access is required to install the update."
    sudo -v || { echo "Sudo authentication failed."; exit 1; }
    printf "%b" "$HIDE"
    # Keep sudo alive in background during the build
    (while true; do sudo -n true 2>/dev/null; sleep 50; done) &
    SUDO_KEEPER_PID=$!
fi

draw_frame
draw_progress 2 "Preparing update controller..."
sleep 0.15

[ -d ".git" ] || fail "This directory is not a git repository."
load_toolchains
set_changes_aside

run_step 8 "Fetching latest source..." git fetch origin --quiet || fail "The latest source could not be fetched. Is there a network?"

rewind_progress
draw_progress 14 "Syncing to latest version..."
sync_source

NEW_VERSION=$(grep '^version' src-tauri/Cargo.toml | head -1 | cut -d'"' -f2 2>/dev/null || echo "unknown")

rewind_progress
draw_progress 22 "Checking toolchains..."
command -v npm >/dev/null 2>&1 || fail "npm was not found. Install Node.js first."
command -v cargo >/dev/null 2>&1 || fail "cargo was not found. Install Rust first."

# install.sh asks before privileged steps; running the update is the answer.
# Boot setup and optional downloads stay as they are.
MUTHUR_ALLOW_PRIVILEGED_INSTALL=1 bash "$ROOT_DIR/scripts/install.sh" \
    --quiet --no-deps --no-ollama --no-boot --prefix "$PREFIX_DIR" >> "$BUILD_LOG" 2>&1 < /dev/null &
INSTALL_PID=$!
percent=22

while kill -0 "$INSTALL_PID" 2>/dev/null; do
    case "$(grep -aoE 'Installing frontend dep|Compiling application|Build complete|Verifying installation' "$BUILD_LOG" | tail -1)" in
        Installing*) limit=40; label="Installing frontend dependencies..." ;;
        Compiling*) limit=90; label="Compiling (5 to 10 minutes)..." ;;
        Build*) limit=95; label="Installing..." ;;
        Verifying*) limit=98; label="Verifying installation..." ;;
        *) limit=26; label="Checking this system..." ;;
    esac
    [ "$percent" -lt "$limit" ] && percent=$((percent + 1))
    rewind_progress
    draw_progress "$percent" "$label"
    sleep 1
done

wait "$INSTALL_PID" || fail "The new version could not be built or installed."
SIZE=$(du -h "$PREFIX_DIR/bin/muthur-bin" | cut -f1)

restore_changes
sleep 0.2

rewind_progress
draw_progress 100 "Update complete."
printf "\n\n"
printf "  ${GREEN}${BOLD}UPDATE COMPLETE${RESET}\n"
printf "  ${DIM}Version:${RESET} v%s\n" "$NEW_VERSION"
printf "  ${DIM}Binary:${RESET}  %s\n" "$SIZE"
printf "  ${DIM}Path:${RESET}    %s\n" "$PREFIX_DIR/bin/muthur"
[ -n "$KEPT_BRANCH" ] && printf "  ${DIM}Your own commits are on the branch %s${RESET}\n" "$KEPT_BRANCH"
printf "\n"

if [ -t 0 ] && [ -f "$ROOT_DIR/scripts/muthur-offline-pack.sh" ]; then
    pack_state="$(bash "$ROOT_DIR/scripts/muthur-offline-pack.sh" --status 2>/dev/null || true)"
    offline_answer=""
    case "$pack_state" in
        current)
            printf "  ${DIM}Offline pack current.${RESET}\n"
            ;;
        stale)
            read -r -p "  Offline pack needs an update. Refresh selected modules now? [y/N] " offline_answer || offline_answer=""
            case "$offline_answer" in
                y|Y) bash "$ROOT_DIR/scripts/muthur-offline-pack.sh" --auto ;;
                *) printf "  ${DIM}Offline pack update skipped. Run later: scripts/muthur-offline-pack.sh --update${RESET}\n" ;;
            esac
            ;;
        *)
            read -r -p "  Optional offline pack is not installed. Install it now? [y/N] " offline_answer || offline_answer=""
            case "$offline_answer" in
                y|Y) bash "$ROOT_DIR/scripts/muthur-offline-pack.sh" --install ;;
                *) printf "  ${DIM}Offline pack skipped. Run later: scripts/muthur-offline-pack.sh${RESET}\n" ;;
            esac
            ;;
    esac
fi
