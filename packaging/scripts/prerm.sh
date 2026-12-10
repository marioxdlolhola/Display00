#!/bin/sh
# Display00 pre-remove (deb prerm / rpm %preun). Acts only on real removal, not upgrade.
# deb: $1=remove|upgrade|deconfigure... rpm: $1=0 removal, 1 upgrade.
case "$1" in
  remove|0) ;;
  *) exit 0 ;;
esac
UNIT=display00d.service

have() { command -v "$1" >/dev/null 2>&1; }
have systemctl || exit 0

systemctl --global disable "$UNIT" >/dev/null 2>&1 || true

if [ -d /run/systemd/system ]; then
  systemctl disable --now display00-update.timer >/dev/null 2>&1 || true
  have loginctl || exit 0
  loginctl list-users --no-legend 2>/dev/null | while read -r uid user _; do
    [ -n "$uid" ] && [ -n "$user" ] || continue
    [ "$uid" -ge 1000 ] 2>/dev/null || continue
    systemctl --user -M "$user@" stop "$UNIT" >/dev/null 2>&1 \
      || runuser -u "$user" -- env XDG_RUNTIME_DIR="/run/user/$uid" \
        systemctl --user stop "$UNIT" >/dev/null 2>&1 \
      || true
  done
fi
exit 0
