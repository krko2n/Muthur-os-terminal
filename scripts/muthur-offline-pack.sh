#!/bin/bash
#
# MUTHUR OS Terminal - voluntary offline pack installer.
#
# Modules:
#   AI   - Ollama runtime and a local model
#   WIKI - offline ZIM archive from a user-provided URL
#   MAPS - offline map bundle from a user-provided URL
#   DOCS - a short guide to this folder
#
# The survival field notes and the MUTHUR manual are content packs that come
# with MUTHUR itself (packs/), so they need no download.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
PACK_DIR="${MUTHUR_OFFLINE_DIR:-$DATA_HOME/muthur/offline}"
PACK_VERSION="${MUTHUR_OFFLINE_PACK_VERSION:-2026.06.20.1}"
MANIFEST="$PACK_DIR/manifest.json"
MODEL="${MUTHUR_AI_MODEL:-llama3.2}"
WIKI_PACK="${MUTHUR_WIKI_PACK:-wikipedia_en_simple_all}"
MAP_REGION="${MUTHUR_MAP_REGION:-world-low}"
WIKI_URL="${MUTHUR_WIKI_ZIM_URL:-}"
MAPS_URL="${MUTHUR_MAPS_URL:-}"
AUTO=0
STATUS_ONLY=0

GREEN='\033[0;32m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
DIM='\033[2m'
BOLD='\033[1m'
RESET='\033[0m'

info() { echo -e "${GREEN}[OK]${RESET} $*"; }
warn() { echo -e "${YELLOW}[!!]${RESET} $*"; }
step() { echo -e "${BOLD}==>${RESET} $*"; }
fail() { echo -e "${RED}[ERR]${RESET} $*"; exit 1; }

for arg in "$@"; do
    case "$arg" in
        --auto|--update) AUTO=1 ;;
        --install) ;;
        --status) STATUS_ONLY=1 ;;
        --help|-h)
            echo "Usage: $(basename "$0") [--install] [--auto|--update] [--status]"
            exit 0
            ;;
        *) echo "Unknown option: $arg" >&2; exit 2 ;;
    esac
done

manifest_string() {
    local key="$1"
    [ -f "$MANIFEST" ] || return 1
    sed -nE "s/.*\"$key\"[[:space:]]*:[[:space:]]*\"([^\"]*)\".*/\1/p" "$MANIFEST" | head -1
}

manifest_bool() {
    local key="$1"
    [ -f "$MANIFEST" ] || return 1
    sed -nE "s/.*\"$key\"[[:space:]]*:[[:space:]]*(true|false).*/\1/p" "$MANIFEST" | head -1
}

pack_status() {
    if [ ! -f "$MANIFEST" ]; then
        echo "missing"
        return 10
    fi

    local version
    version="$(manifest_string version || true)"
    if [ "$version" = "$PACK_VERSION" ]; then
        echo "current"
        return 0
    fi

    echo "stale"
    return 11
}

if [ "$STATUS_ONLY" = "1" ]; then
    pack_status
    exit $?
fi

ask_yes() {
    local prompt="$1"
    local default="${2:-n}"
    local suffix="[y/N]"
    [ "$default" = "y" ] && suffix="[Y/n]"
    if [ "$AUTO" = "1" ]; then
        return 0
    fi
    read -r -p "$prompt $suffix " answer || answer=""
    answer="${answer:-$default}"
    [[ "$answer" =~ ^[Yy]$ ]]
}

download_file() {
    local url="$1"
    local target="$2"
    [ -n "$url" ] || return 2
    mkdir -p "$(dirname "$target")"
    if command -v curl >/dev/null 2>&1; then
        curl -L --fail --continue-at - -o "$target.part" "$url" || return 1
    elif command -v wget >/dev/null 2>&1; then
        wget -c -O "$target.part" "$url" || return 1
    else
        fail "curl or wget is required for downloads"
    fi
    # Only a finished download gets its real name.
    mv "$target.part" "$target"
}

module_from_manifest() {
    local key="$1"
    [ "$(manifest_bool "$key" || true)" = "true" ]
}

should_install_ai() {
    [ "${MUTHUR_OFFLINE_AI:-}" = "1" ] && return 0
    [ "${MUTHUR_OFFLINE_AI:-}" = "0" ] && return 1
    if [ "$AUTO" = "1" ]; then
        module_from_manifest ai
        return $?
    fi
    ask_yes "Download/install offline AI pack?" "n"
}

should_install_wiki() {
    [ "${MUTHUR_OFFLINE_WIKI:-}" = "1" ] && return 0
    [ "${MUTHUR_OFFLINE_WIKI:-}" = "0" ] && return 1
    if [ "$AUTO" = "1" ]; then
        module_from_manifest wiki
        return $?
    fi
    ask_yes "Download offline wiki pack?" "n"
}

should_install_maps() {
    [ "${MUTHUR_OFFLINE_MAPS:-}" = "1" ] && return 0
    [ "${MUTHUR_OFFLINE_MAPS:-}" = "0" ] && return 1
    if [ "$AUTO" = "1" ]; then
        module_from_manifest maps
        return $?
    fi
    ask_yes "Download offline map pack?" "n"
}

should_install_docs() {
    [ "${MUTHUR_OFFLINE_DOCS:-}" = "0" ] && return 1
    [ "${MUTHUR_OFFLINE_DOCS:-}" = "1" ] && return 0
    if [ "$AUTO" = "1" ]; then
        module_from_manifest docs
        return $?
    fi
    return 0
}

install_ai() {
    step "Offline AI"
    if ! command -v ollama >/dev/null 2>&1; then
        # An unattended update must never run a downloaded installer by itself.
        if [ "$AUTO" = "1" ]; then
            warn "Ollama is not installed. Run muthur-offline-pack --install to be asked about it."
            return 0
        fi
        warn "Ollama's upstream installer may request sudo; review its prompt before accepting."
        if ask_yes "Ollama is missing. Install it now?" "n"; then
            curl -fsSL https://ollama.com/install.sh | sh || warn "Ollama installer failed"
        else
            warn "AI runtime skipped"
            return 0
        fi
    fi

    if command -v ollama >/dev/null 2>&1; then
        pgrep -x ollama >/dev/null 2>&1 || (ollama serve >/dev/null 2>&1 & sleep 2)
        if ollama pull "$MODEL"; then
            AI_ENABLED=1
            info "AI model ready: $MODEL"
        else
            warn "Model pull failed. Retry with: ollama pull $MODEL"
        fi
    fi
}

install_wiki() {
    [ "${MUTHUR_OFFLINE_WIKI:-}" = "1" ] && return 0
    [ "${MUTHUR_OFFLINE_WIKI:-}" = "0" ] && return 1
    if [ "$AUTO" = "1" ]; then
        module_from_manifest wiki
        return $?
    fi
    ask_yes "Download offline wiki pack?" "n"
}

should_install_maps() {
    [ "${MUTHUR_OFFLINE_MAPS:-}" = "1" ] && return 0
    [ "${MUTHUR_OFFLINE_MAPS:-}" = "0" ] && return 1
    if [ "$AUTO" = "1" ]; then
        module_from_manifest maps
        return $?
    fi
    ask_yes "Download offline map pack?" "n"
}

should_install_docs() {
    [ "${MUTHUR_OFFLINE_DOCS:-}" = "0" ] && return 1
    [ "${MUTHUR_OFFLINE_DOCS:-}" = "1" ] && return 0
    if [ "$AUTO" = "1" ]; then
        module_from_manifest docs
        return $?
    fi
    return 0
}

install_ai() {
    step "Offline AI"
    if ! command -v ollama >/dev/null 2>&1; then
        # An unattended update must never run a downloaded installer by itself.
        if [ "$AUTO" = "1" ]; then
            warn "Ollama is not installed. Run muthur-offline-pack --install to be asked about it."
            return 0
        fi
        warn "Ollama's upstream installer may request sudo; review its prompt before accepting."
        if ask_yes "Ollama is missing. Install it now?" "n"; then
            curl -fsSL https://ollama.com/install.sh | sh || warn "Ollama installer failed"
        else
            warn "AI runtime skipped"
            return 0
        fi
    fi

    if command -v ollama >/dev/null 2>&1; then
        pgrep -x ollama >/dev/null 2>&1 || (ollama serve >/dev/null 2>&1 & sleep 2)
        if ollama pull "$MODEL"; then
            AI_ENABLED=1
            info "AI model ready: $MODEL"
        else
            warn "Model pull failed. Retry with: ollama pull $MODEL"
        fi
    fi
}

install_starter_wiki() {
    mkdir -p "$PACK_DIR/wiki"
    local target="$PACK_DIR/wiki/survival-field-manual.jsonl"
    cat > "$target" <<'JSONL'
{"title":"Water: locate, filter, disinfect","source":"MUTHUR survival-field-manual","text":"Treat unknown water as contaminated. Prefer flowing water over stagnant water. Filter sediment through clean cloth, sand, charcoal, or a purpose-built filter before disinfection. Boil clear water at a rolling boil for at least one minute, longer at high elevation. If boiling is impossible, use verified purification tablets or unscented household bleach only at safe emergency ratios. Store treated water in clean sealed containers and label the time."}
{"title":"Shelter: heat, weather, visibility","source":"MUTHUR survival-field-manual","text":"Prioritize dry insulation from the ground, wind shielding, and a smaller warm air volume. In cold conditions, keep clothing dry, layer loose insulation, and protect head, hands, and feet. In heat, prioritize shade, airflow, and slow work cycles. Do not run flame or combustion heaters in closed shelters without ventilation because carbon monoxide can kill silently."}
{"title":"Power: low-energy operating plan","source":"MUTHUR survival-field-manual","text":"Inventory power sources before use: wall, vehicle, battery bank, solar, hand crank, UPS. Run devices in scheduled windows instead of continuously. Keep one charged reserve for radio, light, and navigation. Disable radios, screens, and background services when idle. Label cables and keep a manual list of voltages and connectors."}
{"title":"Radio: resilient communications","source":"MUTHUR survival-field-manual","text":"Keep a written frequency plan, call signs, local repeater notes, and listening schedule. Test receive before transmit. Use the lowest power that reaches the other station. For emergencies, write message traffic before sending: who, where, what happened, what is needed, and when. Keep an offline copy of local emergency channels where legally available."}
{"title":"Medical: first response boundaries","source":"MUTHUR survival-field-manual","text":"Stabilize immediate threats first: danger to responder, severe bleeding, airway, breathing, circulation, temperature. Use direct pressure for major bleeding and call trained help as soon as possible. Keep wounds clean and covered. Do not give advanced medical treatment beyond your training. Maintain a paper list of allergies, medications, blood type if known, and emergency contacts."}
{"title":"Food: ration and spoilage logic","source":"MUTHUR survival-field-manual","text":"Water matters sooner than food. Inventory food by calories, preparation water, shelf life, and cooking fuel. Eat perishable food first if safe. Discard food that smells wrong, has swollen containers, unknown contamination, or unsafe temperature history. Keep dry staples sealed against moisture and pests. Record ration plans visibly."}
{"title":"Navigation: offline map discipline","source":"MUTHUR survival-field-manual","text":"Keep local paper maps or offline map tiles for home area, water points, clinics, fuel, rail, terrain, and safe routes. Mark hazards and blocked routes with date and source. Carry compass knowledge even if GPS works. When moving, leave a written route plan and return time. Avoid unnecessary travel during unstable conditions."}
{"title":"Data: offline archive hygiene","source":"MUTHUR survival-field-manual","text":"Store critical knowledge in formats readable without cloud access: plain text, PDF, MBTiles, ZIM, CSV, and printed notes. Keep at least two offline copies on separate media. Test search and retrieval before an emergency. Document where AI models, wiki packs, maps, passwords, and recovery keys live."}
JSONL
    info "Starter wiki: $target"
}

install_wiki() {
    step "Offline wiki"
    local target="$PACK_DIR/wiki/$WIKI_PACK.zim"
    if [ -f "$target" ]; then
        info "Wiki pack already present: $target"
        return 0
    fi
    if [ -z "$WIKI_URL" ]; then
        warn "Set MUTHUR_WIKI_ZIM_URL to download a ZIM archive."
        warn "Example: MUTHUR_WIKI_ZIM_URL=https://... muthur-offline-pack --install"
        return 0
    fi
    download_file "$WIKI_URL" "$target" && info "Wiki pack: $target"
}

install_maps() {
    step "Offline maps"
    local target="$PACK_DIR/maps/$MAP_REGION.mbtiles"
    if [ -f "$target" ]; then
        info "Map pack already present: $target"
        return 0
    fi
    if [ -z "$MAPS_URL" ]; then
        warn "Set MUTHUR_MAPS_URL to download an MBTiles or map bundle."
        return 0
    fi
    download_file "$MAPS_URL" "$target" && info "Map pack: $target"
}

install_docs() {
    step "Offline docs"
    mkdir -p "$PACK_DIR/docs"
    cat > "$PACK_DIR/docs/README.md" <<'DOCS'
# MUTHUR Offline Pack

This folder can hold local AI models, wiki ZIM archives, map bundles, and MUTHUR docs.

Useful commands:

- `muthur doctor`
- `muthur wiki search <topic>`
- `muthur-offline-pack --status`
- `muthur-offline-pack --update`
DOCS
    info "Docs: $PACK_DIR/docs/README.md"
}

json_bool() {
    [ "$1" = "1" ] && echo "true" || echo "false"
}

write_manifest() {
    mkdir -p "$PACK_DIR"
    local ai="${1:-0}"
    local wiki="${2:-0}"
    local maps="${3:-0}"
    local docs="${4:-0}"
    cat > "$MANIFEST" <<JSON
{
  "version": "$PACK_VERSION",
  "updatedAt": "$(date -Iseconds)",
  "ai": $(json_bool "$ai"),
  "wiki": $(json_bool "$wiki"),
  "maps": $(json_bool "$maps"),
  "docs": $(json_bool "$docs"),
  "aiModel": "$MODEL",
  "wikiPack": "$WIKI_PACK",
  "mapRegion": "$MAP_REGION",
  "path": "$PACK_DIR",
  "source": "$ROOT_DIR"
}
JSON
    info "Manifest: $MANIFEST"
}

echo ""
echo -e "${BOLD}MUTHUR OPTIONAL OFFLINE PACK${RESET}"
echo -e "${DIM}Target: $PACK_DIR${RESET}"
echo -e "${DIM}Pack version: $PACK_VERSION${RESET}"
echo -e "${DIM}No download starts until an offline module is accepted.${RESET}"
echo ""

mkdir -p "$PACK_DIR"

AI_ENABLED=0
WIKI_ENABLED=0
MAPS_ENABLED=0
DOCS_ENABLED=0

should_install_ai && install_ai
# A failed download must not stop the modules after it.
should_install_wiki && { install_wiki || warn "Wiki download failed"; }
should_install_maps && { install_maps || warn "Map download failed"; }
should_install_docs && install_docs

# Record what is really there, not what was asked for.
[ "$AI_ENABLED" = "0" ] && module_from_manifest ai && command -v ollama >/dev/null 2>&1 && AI_ENABLED=1
compgen -G "$PACK_DIR/wiki/*.zim" >/dev/null && WIKI_ENABLED=1
compgen -G "$PACK_DIR/maps/*.mbtiles" >/dev/null && MAPS_ENABLED=1
[ -f "$PACK_DIR/docs/README.md" ] && DOCS_ENABLED=1

write_manifest "$AI_ENABLED" "$WIKI_ENABLED" "$MAPS_ENABLED" "$DOCS_ENABLED"

echo ""
echo -e "${GREEN}${BOLD}OFFLINE PACK STEP COMPLETE${RESET}"
echo ""
