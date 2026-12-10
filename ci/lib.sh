# Shared by the GitLab CI scripts (sourced, bash): the project's generic package registry, where
# everything Mors publishes lives (see launcher/src/gitlab.rs for the layout the launcher reads):
#   deps/1/<file>             the build inputs (Horizon's launcher, exporters, kept bases, tools)
#   mors/<version>/<file>     a release's files
#   mors-index/main/<file>    releases.json and the repository files the launcher reads
#   mod-<id>/<version>/<file> a first-party optional mod's .hmod
#
# In CI the job's own token is used; elsewhere (the Mac, a shell on the VPS) GITLAB_TOKEN, a personal
# access token with the api scope.

CI_API_V4_URL=${CI_API_V4_URL:-https://gitlab.com/api/v4}
CI_PROJECT_ID=${CI_PROJECT_ID:-fosoaq%2Fmors}
PKG="$CI_API_V4_URL/projects/$CI_PROJECT_ID/packages/generic"

if [ -n "${CI_JOB_TOKEN:-}" ]; then
  AUTH="JOB-TOKEN: $CI_JOB_TOKEN"
elif [ -n "${GITLAB_TOKEN:-}" ]; then
  case "$GITLAB_TOKEN" in
    glpat-*) AUTH="PRIVATE-TOKEN: $GITLAB_TOKEN" ;;
    gldt-*) AUTH="Deploy-Token: $GITLAB_TOKEN" ;;
    *) AUTH="Authorization: Bearer $GITLAB_TOKEN" ;;
  esac
elif command -v glab > /dev/null 2>&1; then
  _glab_token=$(glab config get token --host gitlab.com 2>/dev/null || true)
  [ -n "$_glab_token" ] || { echo "error: neither CI_JOB_TOKEN nor GITLAB_TOKEN is set, and glab has no token" >&2; exit 1; }
  case "$_glab_token" in
    glpat-*) AUTH="PRIVATE-TOKEN: $_glab_token" ;;
    *) AUTH="Authorization: Bearer $_glab_token" ;;
  esac
  unset _glab_token
else
  echo "error: neither CI_JOB_TOKEN nor GITLAB_TOKEN is set" >&2
  exit 1
fi

say() { printf '\n== %s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

# pkg_get PACKAGE VERSION FILE DEST: the redirect to storage is followed without the token.
pkg_get() {
  local url="$PKG/$1/$2/$3" loc
  loc=$(curl -sS --fail --retry 3 -o "$4" -w '%{redirect_url}' -H "$AUTH" "$url") || return 1
  if [ -n "$loc" ]; then
    curl -sS --fail --retry 3 -L -o "$4" "$loc" || return 1
  fi
}

# pkg_has PACKAGE VERSION FILE: whether the registry keeps that file.
pkg_has() {
  local code
  code=$(curl -s -o /dev/null -w '%{http_code}' -r 0-0 -H "$AUTH" "$PKG/$1/$2/$3")
  case "$code" in 200|206|302|303|307) return 0 ;; *) return 1 ;; esac
}

# pkg_put PACKAGE VERSION PATH [NAME]: a new upload of a name replaces it for downloads.
pkg_put() {
  local name=${4:-$(basename "$3")}
  curl -sS --fail --retry 3 -o /dev/null -H "$AUTH" --upload-file "$3" "$PKG/$1/$2/$name" \
    || die "upload of $name to $1/$2 failed"
  echo "uploaded $1/$2/$name"
}

# The Python of this machine: python3 on Linux and macOS, python on the Windows runners.
PY=$(command -v python3 || command -v python || true)
[ -n "$PY" ] || die "no Python"

# A path as native programs take it: C:/w/... on Windows, unchanged elsewhere.
native() {
  if command -v cygpath > /dev/null 2>&1; then cygpath -m "$1"; else printf '%s\n' "$1"; fi
}

# rust_toolchain TOOLCHAIN: rustup (installed when missing) with TOOLCHAIN as the default.
rust_toolchain() {
  if ! command -v rustup > /dev/null 2>&1; then
    case "$(uname -s)" in
      MINGW*|MSYS*|CYGWIN*)
        curl -sSfL -o /tmp/rustup-init.exe https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe
        /tmp/rustup-init.exe -y --profile minimal --default-toolchain none > /dev/null
        export PATH="$(cygpath -u "$USERPROFILE")/.cargo/bin:$PATH"
        ;;
      *)
        curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none > /dev/null
        export PATH="$HOME/.cargo/bin:$PATH"
        ;;
    esac
  fi
  rustup toolchain install "$1" --profile minimal
  rustup default "$1"
  rustc -vV
}

# The value of `key = "..."` in a TOML file, the first one, carriage returns dropped.
toml_value() {
  sed -n "s/^$1 = \"\\(.*\\)\".*/\\1/p" "$2" | head -1 | tr -d '\r'
}
