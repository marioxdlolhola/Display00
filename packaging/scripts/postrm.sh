#!/bin/sh
# Display00 post-remove: refresh systemd after the unit files are gone.
command -v systemctl >/dev/null 2>&1 || exit 0
[ -d /run/systemd/system ] && systemctl daemon-reload >/dev/null 2>&1
exit 0
