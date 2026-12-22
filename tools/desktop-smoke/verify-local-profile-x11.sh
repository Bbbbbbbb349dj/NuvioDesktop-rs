#!/usr/bin/env bash
# Invoke inside a disposable, loopback-only kernel net namespace, after Xvfb/dbus isolation.
set -euo pipefail
bin=$(realpath -e -- "$1")
helper=$(realpath -e -- "$(dirname "$0")/text-target.py")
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
# Captured image and click coordinates are both in actual X11 client pixels.
capture(){ kill -0 "$app"; import -window "$win" "$base/client.png"; tesseract "$base/client.png" "$base/ocr" -l eng --psm 11 tsv 2>/dev/null; }
# Only positive and unambiguous exact spans authorize a click.
locate(){ local label=$1 mode=${2:---exact-line} xy; for ((i=0;i<20;i++)); do capture; if xy=$(python3 "$helper" "$base/ocr.tsv" "$label" "$mode"); then printf '%s\n' "$xy"; return 0; fi; sleep .5; done; printf 'Missing or ambiguous fixed label: %s\n' "$label" >&2; python3 "$helper" "$base/ocr.tsv" --counts >&2; return 1; }
expect(){ locate "$@" >/dev/null; }
click(){ local pos x y; pos=$(locate "$1"); read -r x y <<<"$pos"; xdotool mousemove --window "$win" "$x" "$y" click 1; }
# In the credential-free build Host::Local selects profile 1 and enters Home directly.
# Cloud guest sign-in requires a configured server and is NOT exercised here.
# Reveal adaptive sidebar at its measured width (68 px), without selecting a control.
xdotool mousemove --window "$win" 30 180
expect 'Home'
expect 'No content sources'
expect 'Add an addon' --phrase
click 'Settings'
expect 'Search settings...'
expect 'Account and sync status'
click 'Account'
expect 'Account'
expect 'This installation uses local storage.' --phrase
expect 'Edit profile'
click 'Edit profile'
expect 'Edit Profile'
expect 'This device only'
expect 'Choose your profile color.'
expect 'Save'
click 'Cancel'
expect 'Account'
expect 'This installation uses local storage.' --phrase
expect 'Edit profile'
# The Settings Account page is dismissed by Escape; verify real root body returns.
xdotool key Escape
expect 'Search settings...'
xdotool mousemove --window "$win" 30 180
click 'Home'
expect 'No content sources'
expect 'Add an addon' --phrase
wmctrl -ic "$win"
for ((i=0;i<150;i++)); do
 if ! kill -0 "$app" 2>/dev/null; then wait "$app"; app=; echo 'Production local-profile route: Home → Settings → Account → Edit profile → Cancel → Settings → Home → clean WM close.'; exit 0; fi
 sleep .1
done
echo 'App failed clean WM close' >&2; exit 1
