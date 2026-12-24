#!/bin/bash

# MUTHUR OS Terminal - Quick Upgrade
# The old name of the update. There is one way to update: muthur-update.sh.
exec "$(dirname "${BASH_SOURCE[0]}")/muthur-update.sh" "$@"
