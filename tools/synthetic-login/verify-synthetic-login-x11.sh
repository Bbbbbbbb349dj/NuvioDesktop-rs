#!/usr/bin/env bash
# Invoke inside a disposable, loopback-only kernel net namespace, after Xvfb/dbus isolation.
set -euo pipefail
bin=$(realpath -e -- "$1")
helper=$(realpath -e -- "$(dirname "$0")/check-login-ocr.py")
test "$(ip -o link show | wc -l)" -eq 1
ip -o link show | grep -q ': lo:'
test -z "$(ip route show)"
test -z "$(ip -6 route show default)"
: "${RUNNER_TEMP:?Use a disposable CI runner}"
base=$(mktemp -d "$RUNNER_TEMP/local-profile.XXXXXXXX")
mkdir -p "$base"/{home,config,cache,data,state,runtime}
chmod 700 "$base/runtime"
export HOME="$base/home" XDG_CONFIG_HOME="$base/config" XDG_CACHE_HOME="$base/cache" XDG_DATA_HOME="$base/data" XDG_STATE_HOME="$base/state" XDG_RUNTIME_DIR="$base/runtime" LANG=C.UTF-8 LC_ALL=C.UTF-8
unset WAYLAND_DISPLAY
wm=; app=
cleanup(){ if [[ -n "$app" ]]; then kill "$app" 2>/dev/null || true; fi; if [[ -n "$wm" ]]; then kill "$wm" 2>/dev/null || true; fi; }
trap cleanup EXIT
# Openbox may not publish _NET_CLIENT_LIST until the first client maps. A live,
# identified WM is sufficient to launch our own process, never to operate it.
# wait_app_window independently requires the readable client list and viewability.
wait_wm(){
  local info clients transient=0
  for ((i=0;i<100;i++)); do
    if ! kill -0 "$wm" 2>/dev/null; then
      echo 'Openbox exited before WM identification.' >&2; return 1
    fi
    if info=$(wmctrl -m 2>/dev/null) && grep -qi openbox <<<"$info"; then
      if clients=$(wmctrl -lp 2>/dev/null); then
        echo 'Openbox identified; initial client list readable.' >&2
      else
        echo 'Openbox identified; initial client list not yet readable. Launch only.' >&2
      fi
      return 0
    fi
    transient=$((transient+1)); sleep .1
  done
  printf 'WM identification deadline: openbox_identified=0 retries=%d\n' "$transient" >&2
  return 1
}
wait_app_window(){
  local clients candidate seen_list=0 seen_owner=0 transient=0
  win=
  for ((i=0;i<200;i++)); do
    if ! kill -0 "$app" 2>/dev/null; then echo 'Application exited before mapping its client window.' >&2; return 1; fi
    if ! kill -0 "$wm" 2>/dev/null; then echo 'Window manager exited while waiting for app.' >&2; return 1; fi
    if clients=$(wmctrl -lp 2>/dev/null); then
      seen_list=1
      # Require the PID from the process we just launched, not the title of another window.
      candidate=$(awk -v pid="$app" '$3==pid && $1 ~ /^0x[0-9a-fA-F]+$/ {print $1; exit}' <<<"$clients")
      if [[ -n "$candidate" ]]; then
        seen_owner=1
        if xwininfo -id "$candidate" 2>/dev/null | grep -q 'Map State: IsViewable'; then
          win=$candidate
          echo 'Expected application PID owns a viewable client window.' >&2
          return 0
        fi
      fi
    else
      transient=$((transient+1))
    fi
    sleep .1
  done
  printf 'App window deadline: client_list_readable=%d matching_pid_seen=%d transient_list_errors=%d viewable=0\n' "$seen_list" "$seen_owner" "$transient" >&2
  return 1
}
openbox >"$base/wm.log" 2>&1 & wm=$!
wait_wm
"$bin" >"$base/app.log" 2>&1 & app=$!
wait_app_window
# Re-check the discovered client's visibility after WM operations. Fail closed if
# either operation failed; do not capture another window or click stale coordinates.
if ! wmctrl -ir "$win" -b add,maximized_vert,maximized_horz 2>/dev/null; then echo 'Maximize request failed.' >&2; exit 1; fi
if ! wmctrl -ia "$win" 2>/dev/null; then echo 'Activate request failed.' >&2; exit 1; fi
if ! xwininfo -id "$win" 2>/dev/null | grep -q 'Map State: IsViewable'; then echo 'Application client not viewable after activation.' >&2; exit 1; fi
# Synthetic login screen only: no clicks, typing, real account or remote session.
# Confirm the login pane on the right, using observed fixed labels and order.
ready=0
for ((i=0;i<30;i++)); do
  kill -0 "$app"; kill -0 "$wm"
  xwininfo -id "$win" | grep -q 'Map State: IsViewable'
  import -window "$win" "$base/client.png"
  read -r width height < <(identify -format '%w %h\n' "$base/client.png")
  (( width >= 1200 && width <= 1600 && height >= 750 && height <= 1000 ))
  # Production left-brand/right-form layout, use right half for OCR; no pixels leave runner.
  crop=$((width/2))
  convert "$base/client.png" -crop "${crop}x${height}+${crop}+0" +repage "$base/right.png"
  for psm in 11 6; do
    tesseract "$base/right.png" "$base/ocr" -l eng --psm "$psm" tsv 2>/dev/null
    if python3 "$helper" "$base/ocr.tsv" "$crop" "$height"; then ready=1; break; fi
  done
  ((ready)) && break
  sleep .5
done
if ((!ready)); then echo 'Synthetic login screen was not positively established.' >&2; exit 1; fi
wmctrl -ic "$win"
for ((i=0;i<150;i++)); do
  if ! kill -0 "$app" 2>/dev/null; then
    wait "$app"; app=
    echo 'Synthetic offline login form visible and app closed cleanly. No real sign-in tested.'
    exit 0
  fi
  sleep .1
done
exit 1
