#!/usr/bin/env bash
# Builds the E2B template a hosted branch runs in, `shakedown-worker-<shaked rev>`, and prints its
# id (see README.md). Needs the E2B CLI, E2B_API_KEY, and release builds of shaked and the package
# programs for Linux x86_64 (glibc 2.39 or older: Ubuntu 24.04).
#   SHAKED_BIN_DIR       where those builds are (default core/target/release)
#   SHAKED_LINK          the control box's /worker (default wss://sd.coppertide.ai/worker)
#   TEMPLATE             the template's name (default shakedown-worker-<rev>)
#   CPU_COUNT MEMORY_MB  a sandbox's size (default 2 and 4096: software-factory takes about 3 GB)
#   EXTRA_PROJECTS       git checkouts of project repositories whose packages the template also carries
#                        (space-separated, e.g. CopperTide/ops-desks): each one's committed tree goes to
#                        /opt/projects/<folder name>, and its benchmarks/ and parts/ join SHAKEDOWN_PACKAGES
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
: "${E2B_API_KEY:?set E2B_API_KEY (the owner keeps it in ~/.bashrc)}"
rev=$(git -C "$repo" rev-parse --short=12 HEAD)
git -C "$repo" diff --quiet HEAD -- || rev="$rev-dirty"
bin=${SHAKED_BIN_DIR:-$repo/core/target/release}
link=${SHAKED_LINK:-wss://sd.coppertide.ai/worker}
template=${TEMPLATE:-shakedown-worker-$rev}
[ -x "$bin/shaked" ] || {
  echo "no shaked in $bin: cargo build --release in core/ and in the root workspace first" >&2
  exit 1
}

# Each EXTRA_PROJECTS checkout's committed tree (never its local files) into <ctx>/projects/<name>, its
# package folders added to the worker's SHAKEDOWN_PACKAGES and its commit to SHAKED_PROJECTS.
extra_projects() {
  local ctx=$1 packages=/opt/shakedown/integrations:/opt/shakedown/benchmarks revs=() p name
  mkdir -p "$ctx/projects"
  for p in ${EXTRA_PROJECTS:-}; do
    name=$(basename "$(cd "$p" && pwd)")
    git -C "$p" diff --quiet HEAD -- || { echo "$p has uncommitted changes" >&2; exit 1; }
    mkdir -p "$ctx/projects/$name"
    git -C "$p" archive HEAD | tar -x -C "$ctx/projects/$name"
    for d in benchmarks parts; do
      [ -d "$ctx/projects/$name/$d" ] && packages="$packages:/opt/projects/$name/$d"
    done
    revs+=("$name@$(git -C "$p" rev-parse --short=12 HEAD)")
  done
  [ ${#revs[@]} -eq 0 ] && return
  printf 'SHAKEDOWN_PACKAGES=%s\nSHAKED_PROJECTS=%s\n' "$packages" "${revs[*]}" >>"$ctx/sandbox/worker.env"
  echo "extra projects: ${revs[*]}"
}

# The context: bin/, shakedown/ (the packages), projects/ (EXTRA_PROJECTS), sandbox/ (this folder) and the Dockerfile.
ctx=$(mktemp -d)
trap 'rm -rf "$ctx"' EXIT
mkdir -p "$ctx/bin" "$ctx/shakedown/kits"
find "$bin" -maxdepth 1 -type f -perm -u+x \
  \( -name shaked -o -name 'shakedown-*' -o -name worldclock-gateway \) \
  -exec cp {} "$ctx/bin/" \;
# Each package's own tests stay out (`/*/*/tests/`); a world template's repositories keep theirs.
skip=(--exclude .venv --exclude __pycache__ --exclude .pytest_cache --exclude target
  --exclude node_modules --exclude '/*/*/tests/')
rsync -a "${skip[@]}" "$repo/integrations" "$repo/benchmarks" "$repo/data" "$ctx/shakedown/"
rsync -a "${skip[@]}" "$repo/kits/python" "$ctx/shakedown/kits/"
mkdir -p "$ctx/shakedown/designs" "$ctx/shakedown/tools/worldclock-gateway"
rsync -a "$repo/designs/software-factory" "$ctx/shakedown/designs/"
cp "$repo/tools/worldclock-gateway/Dockerfile" "$ctx/shakedown/tools/worldclock-gateway/"
rsync -a --exclude /README.md --exclude /Dockerfile --exclude /build-template.sh \
  --exclude /check-template.sh "$here/" "$ctx/sandbox/"
cp "$here/Dockerfile" "$ctx/Dockerfile"
printf 'SHAKED_LINK=%s\nSHAKED_AGENT_IMAGE=shakedown-agent:%s\n' "$link" "$rev" >>"$ctx/sandbox/worker.env"
extra_projects "$ctx"

echo "building $template ($(ls "$ctx/bin" | wc -l) programs, link $link)"
e2b template create "$template" -p "$ctx" -d Dockerfile \
  -c /opt/shakedown/sandbox/start.sh --ready-cmd "docker info" \
  --cpu-count "${CPU_COUNT:-2}" --memory-mb "${MEMORY_MB:-4096}"
e2b template list | grep -E "/$template +" || { echo "$template is not listed" >&2; exit 1; }
