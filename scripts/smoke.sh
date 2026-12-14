#!/usr/bin/env bash
set -euo pipefail

name=open-home-smoke
trap 'docker logs "$name" || true; docker rm --force --volumes "$name" > /dev/null' EXIT
docker run --detach --name "$name" --publish 127.0.0.1::8443 "$1" > /dev/null
address=$(docker port "$name" 8443/tcp)
curl --insecure --silent --show-error --fail --retry 30 --retry-delay 1 --retry-all-errors "http://$address/health"
curl --insecure --silent --show-error --fail "https://$address/api/state"
curl --insecure --silent --show-error --fail "https://$address/" | grep --quiet '<title>'
