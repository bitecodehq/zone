#!/bin/sh
set -eu

root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"

if [ "$#" -eq 0 ]; then
    set -- chromium firefox webkit
fi

if ! command -v bun >/dev/null 2>&1; then
    echo "bun is not on PATH. Install it from https://bun.sh, then run this again." >&2
    exit 1
fi

# Large tarballs such as playwright-core fail to download at bun's default
# network concurrency on some networks, reported as an integrity error rather
# than a timeout. Fewer parallel downloads clears it.
installed=
for concurrency in default 8 2 1; do
    if [ "$concurrency" = default ]; then
        echo "==> bun install --frozen-lockfile"
        if bun install --frozen-lockfile; then
            installed=yes
            break
        fi
    else
        echo "==> bun install --frozen-lockfile --network-concurrency $concurrency"
        if bun install --frozen-lockfile --network-concurrency "$concurrency"; then
            installed=yes
            break
        fi
    fi
    echo "    bun install failed. Retrying with fewer parallel downloads."
done

if [ -z "$installed" ]; then
    echo "bun install failed on every attempt. The errors above say why." >&2
    exit 1
fi

# `bunx playwright` resolves the latest release rather than the pinned one, and
# then cannot launch the browser build it downloaded.
playwright=manager/frontend/node_modules/.bin/playwright
if [ ! -x "$playwright" ]; then
    echo "$playwright is missing even though bun install reported success." >&2
    exit 1
fi

echo "==> $("$playwright" --version), installing: $*"
"$playwright" install "$@"

cat <<'READY'

Ready. The browsers live in Playwright's cache outside this checkout
(~/.cache/ms-playwright on Linux, ~/Library/Caches/ms-playwright on macOS).

  make test-e2e                               every spec, every browser
  cd manager/frontend && bun run test:e2e     the same thing
  cd manager/frontend && ./node_modules/.bin/playwright test \
      e2e/chats.e2e.ts --project=chromium -g "Create Chat"

manager/frontend/e2e/CONTEXT.md says what the suite does and does not prove.
READY
