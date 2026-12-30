# MUTHUR OS Terminal - Makefile
#
# More installer options: make install ARGS="--prefix $$HOME/.local --no-deps"

.PHONY: help install install-interactive update quick-upgrade uninstall build dev clean test verify version

help:
	@echo "MUTHUR OS Terminal - Available Commands"
	@echo ""
	@echo "  make install    - Install the app and the terminal commands"
	@echo "  make install-interactive - The same, with AI setup and start at boot"
	@echo "  make update     - Update to latest version"
	@echo "  make uninstall  - Remove MUTHUR"
	@echo "  make build      - Build production binary"
	@echo "  make dev        - Run in development mode"
	@echo "  make clean      - Clean build artifacts"
	@echo "  make test       - Run the tests that need no desktop libraries"
	@echo "  make verify     - Verify setup"
	@echo "  make version    - Show the version and check that all files agree"
	@echo ""

install:
	@bash scripts/install.sh --no-boot --no-ollama $(ARGS)

install-interactive:
	@bash scripts/install.sh $(ARGS)

update:
	@chmod +x scripts/muthur-update.sh
	@./scripts/muthur-update.sh

quick-upgrade:
	@chmod +x scripts/quick-upgrade.sh
	@./scripts/quick-upgrade.sh

uninstall:
	@chmod +x scripts/uninstall.sh
	@./scripts/uninstall.sh

build:
	@chmod +x scripts/build.sh
	@./scripts/build.sh

dev:
	@npm run tauri dev

clean:
	@echo "Cleaning build artifacts..."
	@rm -rf dist/ dist-ssr/ target/ node_modules/.vite/
	@echo "[OK] Clean complete"

test:
	@[ -d node_modules ] || npm ci --legacy-peer-deps
	@npm test
	@cd src-tauri && cargo test -p muthur-core -p muthur-cli

verify:
	@chmod +x scripts/verify-setup.sh
	@./scripts/verify-setup.sh

version:
	@node scripts/version-check.cjs
