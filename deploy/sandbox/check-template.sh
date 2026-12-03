#!/usr/bin/env bash
# The template's live check, `live_e2b_template_boots_the_worker`: a sandbox made from it has
# dockerd answering, the agent and world images (software-factory's included), the Postgres server
# retail's parts use, `shaked worker` waiting for its ticket, and an agent network that reaches the
# agent port and nothing else. The sandbox is killed afterwards, also on failure (it costs a cent).
#   check-template.sh [template]   (default shakedown-worker-<rev>)
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
: "${E2B_API_KEY:?set E2B_API_KEY (the owner keeps it in ~/.bashrc)}"
template=${1:-shakedown-worker-$(git -C "$repo" rev-parse --short=12 HEAD)}

id=$(e2b sandbox create "$template" --detach --timeout 300)
[[ $id =~ ^[a-z0-9]+$ ]] || { echo "no sandbox: $id" >&2; exit 1; }
trap 'e2b sandbox kill "$id" >/dev/null' EXIT
# Each check runs as root with the worker's settings and prints what it saw.
# (`e2b sandbox exec` waits for its stdin to close.)
check() { e2b sandbox exec -u root "$id" "set -a; . /etc/shaked/worker.env; set +a; $1" </dev/null; }

check 'docker info --format "dockerd {{.ServerVersion}} answers"'
check 'docker image inspect -f "agent image {{.RepoTags}}" "$SHAKED_AGENT_IMAGE"'
check 'grep -v -e "^#" -e "^\$" /opt/shakedown/sandbox/images.txt |
  xargs docker image inspect -f "world image {{.RepoTags}}"'
check 'pg_isready -q -d "$SHAKEDOWN_PG_URL" &&
  echo "postgres $(psql "$SHAKEDOWN_PG_URL" -Atc "show server_version") answers at ${SHAKEDOWN_PG_URL#*@}"'
check 'for i in $(awk "\$1 == \"image:\" { print \$2 }" /opt/shakedown/benchmarks/world/templates/*/images.yaml); do
    docker image inspect "$i" >/dev/null && echo "world template image ${i%%@*}" || exit 1
  done
  docker system df --format "{{.Type}}: {{.Size}}" | head -1'
# Each extra project's benchmarks describe themselves offline, from their own folder (as the worker starts them).
check 'for m in /opt/projects/*/benchmarks/*/shakedown-package.toml; do
    case $m in /opt/projects/Shakedown/*) continue ;; esac  # the link to the kit, not a project
    [ -e "$m" ] || continue
    cd "$(dirname "$m")"
    python3 -c "import json, subprocess, tomllib
cmd = tomllib.load(open(\"shakedown-package.toml\", \"rb\"))[\"run\"][\"command\"]
req = json.dumps({\"jsonrpc\": \"2.0\", \"id\": 1, \"method\": \"describe\", \"params\": {}})
out = subprocess.run(cmd, input=req + \"\\n\", capture_output=True, text=True, timeout=120)
print(\"project benchmark\", json.loads(out.stdout.splitlines()[0])[\"result\"][\"name\"], \"describes itself\")" || exit 1
  done; echo "projects: ${SHAKED_PROJECTS:-none}"'
check 'pgrep -f "shaked worker --link" >/dev/null && echo "shaked worker runs, link $SHAKED_LINK"'
check 'test -d /run/shaked && ! test -e /run/shaked/ticket && echo "it waits for /run/shaked/ticket"'
# The worker listens on the agent port only once it has its branch: stand-ins listen there and on
# the next port. A container jailed as the worker jails a CLI agent (agents/jail.rs) reaches the
# first, not the second nor the internet.
check 'host=${SHAKED_AGENT_LISTEN%:*} port=${SHAKED_AGENT_LISTEN##*:}
  for p in "$port" "$((port + 1))"; do python3 -m http.server "$p" --bind "$host" >/dev/null 2>&1 & done
  sleep 1
  docker run --rm --network "$SHAKED_AGENT_NETWORK" --user 1000:1000 --cap-drop ALL \
    --security-opt no-new-privileges --memory 1g --pids-limit 256 --read-only --tmpfs /tmp \
    --tmpfs /home/agent:uid=1000,gid=1000,mode=0700 "$SHAKED_AGENT_IMAGE" node -e "
    const get = (u) => fetch(u, {signal: AbortSignal.timeout(3000)}).then((r) => r.status, () => 0);
    Promise.all([\"http://$host:$port/\", \"http://$host:$((port + 1))/\", \"https://registry.npmjs.org/\"]
      .map(get)).then(([agent, other, out]) => {
        console.log(\"uid\", process.getuid(), \"agent port\", agent, \"other port\", other, \"internet\", out);
        process.exit(agent === 200 && other === 0 && out === 0 ? 0 : 1);
      });"'
echo "PASS: $template boots the worker (sandbox $id)"
