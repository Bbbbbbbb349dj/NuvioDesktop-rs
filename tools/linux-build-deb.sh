#!/usr/bin/env bash
# Build the Linux .deb with the service keys from an env file (default: .env.local at the
# repository root). The file is read like dotenv reads it in debug builds: CRLF line endings,
# `export` prefixes, comments and one pair of surrounding quotes are handled, so no value keeps a
# carriage return (a key with one makes an invalid HTTP header and the account service reports
# "Invalid account configuration"). Only key names are printed, never values.
#
#   tools/linux-build-deb.sh [ENV_FILE] [-- extra tauri build arguments]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
env_file="${1:-$root/.env.local}"
[[ $# -gt 0 ]] && shift
[[ "${1:-}" == "--" ]] && shift

# The variables the app bakes in with `option_env!` (see `build.rs`, `baked_service_keys`).
keys=(SUPABASE_URL SUPABASE_ANON_KEY SUPABASE_FALLBACK_URL TRAKT_CLIENT_ID TRAKT_CLIENT_SECRET
  TMDB_API_KEY SIMKL_CLIENT_ID MDBLIST_CLIENT_ID INTRODB_API_URL INTRODB_BASE_URL
  IMDB_RATINGS_API_BASE_URL IMDB_RATINGS_BASE_URL PREMIUMIZE_CLIENT_ID)

if [[ ! -f "$env_file" ]]; then
  echo "env file not found: $env_file (building without service keys: local mode)" >&2
else
  while IFS= read -r line || [[ -n "$line" ]]; do
    line="${line%$'\r'}"
    [[ "$line" =~ ^[[:space:]]*(#|$) ]] && continue
    line="${line#"${line%%[![:space:]]*}"}"
    line="${line#export }"
    name="${line%%=*}"
    [[ "$line" == *=* && "$name" =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || {
      echo "skipping a line that is not NAME=VALUE" >&2
      continue
    }
    value="${line#*=}"
    value="${value#"${value%%[![:space:]]*}"}"
    value="${value%"${value##*[![:space:]]}"}"
    if [[ ${#value} -ge 2 && ( ( "$value" == \"*\" ) || ( "$value" == \'*\' ) ) ]]; then
      value="${value:1:${#value}-2}"
    fi
    export "$name=$value"
  done < "$env_file"
fi

for key in "${keys[@]}"; do
  if [[ -n "${!key:-}" ]]; then echo "  $key: present"; else echo "  $key: absent"; fi
done

cd "$root"
CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}" \
  pnpm --dir apps/desktop tauri build --ci --bundles deb "$@" -- --locked
