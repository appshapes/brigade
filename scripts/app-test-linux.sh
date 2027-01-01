#!/bin/sh
# Runs the tests of the board's app (server/app) with the letters that CI has, in a Linux container (work item 776). The app takes each machine's own
# letters, and those of GitHub's Linux are up to a fifth wider than a Mac's, so a page can fit on a Mac and break in CI's `lint`. Run it before a push that
# changes how the app is laid out:
#
#   scripts/app-test-linux.sh                                               every test
#   scripts/app-test-linux.sh test/app.test.ts                              one file
#   scripts/app-test-linux.sh '--test-name-pattern=the shell' test/app.test.ts
#
# It takes what test/run.ts takes, and BROWSERS=chromium,firefox,webkit for more than CI's one. It needs Docker, and nothing of this machine's Node or
# browsers. It reads the working tree as it is, with what is not committed, and writes nothing there: the container has a copy, with packages of its own.
# The first run gets the image, about 4 GB.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
of_the_app() { sed -n "s/.*\"$1\": \"[^0-9]*\\([0-9.]*\\)\".*/\\1/p" "$root/server/app/package.json"; }
# An image has the browsers of one version of Playwright, so it is the version that the app has. Its Node is the app's too.
playwright=$(of_the_app playwright-core)
node=$(of_the_app node)
if [ -z "$playwright" ] || [ -z "$node" ]; then
	echo "app-test-linux: server/app/package.json names no version of playwright-core or of node" >&2
	exit 1
fi
if ! docker info >/dev/null 2>&1; then
	echo "app-test-linux: Docker does not answer; start it and run this again" >&2
	exit 1
fi

# DejaVu Sans is what GitHub's Ubuntu has for `system-ui`: with it a red run of CI is red here by the same numbers. The image has others, of which it would
# take one that is as wide as no other machine's, and a green run would then say nothing.
image="brigade-app-test:playwright-$playwright-node-$node"
docker build --quiet --tag "$image" - >/dev/null <<IMAGE
FROM node:$node-bookworm-slim AS node
FROM mcr.microsoft.com/playwright:v$playwright-noble
COPY --from=node /usr/local/bin/node /usr/local/bin/node
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends fonts-dejavu-core \
 && apt-get purge -y -qq fonts-wqy-zenhei fonts-ipafont-gothic fonts-tlwg-loma-otf fonts-unifont fonts-freefont-ttf \
 && rm -rf /var/lib/apt/lists/* \
 && fc-cache -f \
 && fc-match system-ui family | grep -qx "DejaVu Sans"
IMAGE

# The container's own script comes on its stdin, so that the arguments stay arguments.
exec docker run --rm --init --ipc=host --interactive \
	--env BROWSERS="${BROWSERS:-chromium}" --env BRIGADE_SERVER= \
	--volume "$root/server/app:/from/server/app:ro" --volume "$root/brand:/from/brand:ro" \
	--volume "$root/server/crates/brigade-board/src:/from/server/crates/brigade-board/src:ro" \
	--volume "$root/server/crates/brigade-connect/testdata:/from/server/crates/brigade-connect/testdata:ro" \
	"$image" /bin/sh -s -- "$@" <<'IN'
set -eu
mkdir /work
tar -C /from --exclude=server/app/node_modules -cf - . | tar -C /work -xf -
cd /work/server/app
npm ci --ignore-scripts --no-audit --no-fund --no-update-notifier --loglevel=error </dev/null
echo "letters: $(fc-match system-ui family)"
exec node test/run.ts "$@" </dev/null
IN
