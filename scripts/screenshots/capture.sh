#!/bin/sh
# Takes the screenshots of the README and the documentation, in English, light and dark:
#
#   capture.sh IMAGE OUT_DIR
#
# IMAGE is a Mailcove image built from this repository's Dockerfile. It runs in demo mode next to
# a webhook receiver (receiver.py) that answers for the fictional hosts the webhooks point at;
# seed.py adds inboxes, webhooks and more fictional mail through the API and SMTP, then
# screens.spec.ts captures every screen with Playwright into OUT_DIR. Used by the Screenshots
# workflow (.github/workflows/screenshots.yml); the screenshots are never taken on a
# developer's machine.
set -eu
image=$1
out=$(mkdir -p "$2" && cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
name=mailcove-screenshots

cleanup() {
  status=$?
  [ "$status" -eq 0 ] || docker logs "$name" 2>&1 | tail -n 100 >&2 || true
  docker rm -f "$name" "$name-receiver" >/dev/null 2>&1 || true
  docker network rm "$name" >/dev/null 2>&1 || true
  exit "$status"
}
trap cleanup EXIT

docker network create "$name" >/dev/null
docker run -d --name "$name-receiver" --network "$name" \
  --network-alias ci.example.com --network-alias hooks.slack.example.com \
  -v "$here/receiver.py:/receiver.py:ro" python:3.13-alpine python /receiver.py >/dev/null
# Ready before the first webhook fires, so that every delivery succeeds on its first attempt.
ready='import urllib.request; urllib.request.urlopen(urllib.request.Request("http://localhost/", b"{}"), timeout=2)'
for _ in $(seq 1 30); do
  docker exec "$name-receiver" python -c "$ready" 2>/dev/null && break
  sleep 1
done
docker run -d --name "$name" --network "$name" -p 127.0.0.1:8025:8025 -p 127.0.0.1:1025:1025 \
  "$image" serve --demo --database :memory: >/dev/null

python3 "$here/seed.py" http://localhost:8025 localhost:1025
cd "$here"
MAILCOVE_URL=http://localhost:8025 SCREENSHOTS_DIR="$out" npx playwright test
ls -l "$out"
