# Contributing to Zone

Thank you for your interest in contributing to Zone! This document provides guidelines and instructions for contributing to the project.

## Table of Contents

- [Code of Conduct](#code-of-conduct)
- [Getting Started](#getting-started)
- [Development Setup](#development-setup)
- [Making Changes](#making-changes)
- [Testing](#testing)
- [Submitting Changes](#submitting-changes)
- [Coding Standards](#coding-standards)
- [Project Structure](#project-structure)

## Code of Conduct

Be respectful, professional, and constructive in all interactions. We aim to maintain a welcoming environment for all contributors.

## Getting Started

1. **Fork the repository**

   Click the "Fork" button on GitHub to create your own copy.

2. **Clone your fork**

   ```bash
   git clone https://github.com/yourusername/zone.git
   cd zone
   ```

3. **Add upstream remote**

   ```bash
   git remote add upstream https://github.com/original/zone.git
   ```

4. **Create a feature branch**

   ```bash
   git checkout -b feature/your-feature-name
   ```

## Development Setup

### Prerequisites

- Docker 20.10+
- Docker Compose v2.0+
- Git
- Make (optional but recommended)
- Text editor or IDE

### Local Development Environment

1. **Configure for development**

   Edit `.env` with local development values:

   ```env
   DOMAIN_HOST_WEBUI=webui.localhost
   ADVANCED_LITELLM_WORKERS=2  # Lower for dev
   ```

2. **Generate test credentials**

   ```bash
   ./scripts/setup.sh --yes --features chat --chat-preset 8gb
   ```

3. **Start development stack**

   ```bash
   make dev
   # or with VPN and Prometheus/Grafana:
   make dev PROFILES=vpn,monitoring
   ```

### Development Tips

- **Expose services locally**: Uncomment port mappings in `docker-compose.override.yml`
- **Disable VPN**: Use `make up` (not `make up-vpn`) for faster local testing
- **Combine profiles**: `make up PROFILES=dev,vpn,monitoring`
- **Use smaller models**: Set `OLLAMA_MODEL_FAST=llama3.2:3b` for faster startup
- **Enable debug logging**: Add `--debug` flag to LiteLLM command

## Making Changes

### Branch Naming

Use descriptive branch names:

- `feature/add-something` - New features
- `fix/bug-description` - Bug fixes
- `docs/update-readme` - Documentation updates
- `refactor/improve-component` - Code refactoring
- `test/add-tests` - Test additions

### Commit Messages

Write clear, descriptive commit messages:

```
type: Short summary (50 chars or less)

More detailed explanation if needed. Wrap at 72 characters.

- Bullet points are okay
- Reference issues: Fixes #123
```

Types: `feat`, `fix`, `docs`, `style`, `refactor`, `test`, `chore`

Examples:

```
feat: Add support for custom model configurations

fix: Resolve environment variable parsing in setup script

docs: Update README with VPN troubleshooting steps

refactor: Simplify LiteLLM routing configuration
```

## Testing

### Manual Testing

1. **Start fresh environment**

   ```bash
   make clean
   make up
   ```

2. **Verify all services start**

   ```bash
   make health
   ```

3. **Test core functionality**
   - Access web UI
   - Send test queries
   - Verify model routing
   - Test web search integration

4. **Check logs for errors**

   ```bash
   make logs
   ```

### Smoke Tests

Run basic automated tests:

```bash
make test
```

### Console end-to-end tests

```bash
make test-e2e-setup   # once per machine: the packages and browser builds
make test-e2e
```

The setup step is the only part that reaches the network, because the suite
mocks every API call and serves the console from vite. `manager/frontend/e2e/CONTEXT.md`
covers running one spec against one engine, the platforms the browsers are
known to launch on, and what to do when `bun install` reports failed packages.

### Verifying a feature in the console

The Playwright suite under `manager/frontend/e2e` mocks every API call and signs
itself in with a forged token, so it can pass while nothing works. A feature is
not verified until it has been seen in the console against a real server.

`make live-verify` does that: it builds `zone-server`, migrates the database,
registers two tenants through the real registration endpoint, starts the console
against that server, and runs `manager/frontend/live` headless.

```bash
export DATABASE_URL=postgres://…   # the server migrates it on startup
export REDIS_URL=redis://127.0.0.1:6379
export JWT_SECRET=… ENCRYPTION_KEY=…

make live-verify                        # everything
make live-verify ARGS=live/train        # one file
ZONE_LIVE_KEEP=1 make live-verify       # leave the rig up to poke at

# Two checks drive a real agent end to end. They are skipped unless a model
# that reliably calls tools is named, because whether a model reaches for one
# is the model's decision. `llama3.2:3b` never did in five attempts.
ZONE_LIVE_AGENT_MODEL=qwen3.8:27b make live-verify
```

Chat, tasks and captions use the host Ollama. ComfyUI is replaced by a stand-in
that speaks the real `/prompt`, `/history`, `/view` protocol and returns real
PNG, WebM and FLAC bytes, so the server's whole media path runs without the
weights — each lane is asserted byte-exact against the fixture it should have
collected.

**The stand-in says nothing about what a model produces.** It is deliberately
silent on that, and a lane passing here is not evidence the model works: the
MPS upscale defect in `inference_hooks.py` passed every check in this suite. So
do not describe a stand-in run as verifying generation, upscaling, audio or
training.

### The agent, with a scripted model

Whether a model reaches for a tool is the model's decision; whether the
server then executes it, gates it, records it, renders it and hands the next
round what the code says is the server's. `ZONE_LIVE_MODEL_STUB=1` puts a
scripted model behind both doors the server uses (`LITELLM_HOST` and
`OLLAMA_HOST`, served by `scripts/live-verify/model-stub.py`), and the agent
lanes drive the console as a person would while each lane says what the
"model" answers:

```bash
ZONE_LIVE_MODEL_STUB=1 make live-verify ARGS="live/agent-chat.live.ts live/agent-tasks.live.ts"
```

`live/agent-chat.live.ts` covers a streamed reply with reasoning and the tool
catalog, an outward write approved and denied, a question card and its
answer, a background command with `wait_for` and `tail_job`, memory across two
chats with the badge, a deferred tool found and loaded, a reminder that fires
and one that runs a turn, a skill indexed and read, a knowledge search cited,
and an upstream failure reported. `live/agent-tasks.live.ts` covers the
plan-approval hold, a run parked on a question and on a wait, and, opt-in with
`ZONE_LIVE_REPO_URL`, a run that works in a worktree and publishes. Each lane
reads back from the stand-in what the server sent the model, so a tool the
catalog stopped offering or a prompt block that went missing fails the lane.

The same stand-in forwards rounds no script answers to an OpenAI-compatible
server, which is how a real model runs through the identical rig:

```bash
ZONE_LIVE_MODEL_STUB=1 MODEL_STUB_UPSTREAM=http://127.0.0.1:8080/v1 \
  MODEL_STUB_EMBED_UPSTREAM=http://127.0.0.1:8081/v1 \
  ZONE_LIVE_AGENT_MODEL=qwen2.5-7b make live-verify ARGS=live/real-agent.live.ts
```

`live/real-agent.live.ts` types what a person would and records which tools
the model called; a lane there failing says something about the model, not
the console. `ZONE_LIVE_BROWSER_PATH` names an installed Chromium when the
pinned Playwright would otherwise download one.

### Verifying the models themselves

`live/real-media.live.ts` and `live/real-train.live.ts` drive the same console
against real ComfyUI and real weights, and assert the model's own output — that
an upscale is four times its source on both axes, that an audio clip is FLAC of
a real length, that a trained adapter beats its base by more than the 15% a
run that learned nothing scores. They need the weights and take tens of
minutes, so they skip unless asked for:

```bash
make setup-comfyui-macos                 # pinned native ComfyUI
PYTHON_BIN=python3.13 ./scripts/setup-comfyui-macos.sh --download-model --bundle upscale
make vision-model                        # U2-Net, for subject-aware crops

# Start that ComfyUI, then bring the rig up against it. ZONE_LIVE_REAL_MODELS=1
# skips the stand-in, points the server at the weights the installer put in
# place, leaves training to the server's own path, and sets deadlines a real
# render fits. Name the ComfyUI with ZONE_LIVE_COMFYUI_URL if it is not on
# 127.0.0.1:8188.
ZONE_LIVE_REAL_MODELS=1 ./scripts/live-verify.sh live/real-media.live.ts
ZONE_LIVE_REAL_MODELS=1 ZONE_TRAIN_CLIP=/path/to/subject.mp4 \
  ./scripts/live-verify.sh live/real-train.live.ts

# `make live-real` reruns the lanes against a rig that is already up, given a
# ZONE_LIVE_STATE naming the state file that rig wrote.
```

Name the real lanes explicitly rather than running the whole suite in this
mode: the stand-in lanes drive the stand-in's own control endpoints, which a
real ComfyUI does not serve.

Adapter quality also has its own measured check that needs no console:
`make test-lora-live` trains against the running ComfyUI and scores the result
against its base.

### Testing Checklist

Before submitting a PR, verify:

- [ ] All services start without errors
- [ ] Configuration validation passes (`make validate`)
- [ ] Web UI is accessible
- [ ] Basic chat functionality works
- [ ] Model pulling completes successfully
- [ ] No secrets committed to repository
- [ ] Documentation is updated
- [ ] Docker images use pinned versions

## Submitting Changes

### Pull Request Process

1. **Update from upstream**

   ```bash
   git fetch upstream
   git rebase upstream/main
   ```

2. **Push to your fork**

   ```bash
   git push origin feature/your-feature-name
   ```

3. **Create Pull Request**
   - Go to GitHub and click "New Pull Request"
   - Select your feature branch
   - Fill out the PR template completely
   - Link related issues

### Pull Request Template

```markdown
## Description

Brief description of changes

## Type of Change

- [ ] Bug fix
- [ ] New feature
- [ ] Breaking change
- [ ] Documentation update

## Testing

Describe how you tested your changes

## Checklist

- [ ] Code follows project style guidelines
- [ ] Documentation updated
- [ ] No secrets in commits
- [ ] All services start successfully
- [ ] Backward compatible (or breaking changes documented)
```

### Review Process

1. [CodeRabbit](https://coderabbit.ai) posts an AI review on the pull request
   (free for this public repository). On repositories with fewer than 10 stars,
   trigger it with `@coderabbitai review` or `@coderabbitai full review`.
   CodeRabbit's App refuses a pull request whose author GitHub reports as a bot,
   which is every pull request Zone opens through its GitHub App: its check ends
   "Review skipped: bot user not eligible for review", because a GitHub App never
   holds a CodeRabbit seat. The `CodeRabbit Bot PR Review` workflow covers those
   by running the CodeRabbit CLI, which authenticates with an Agentic API key
   instead of the author's seat, and posting the findings as a comment. It needs
   a `CODERABBIT_API_KEY` repository secret holding an Agentic API key from an
   organization where the key's owner has a seat; without it the workflow says so
   and stops. CLI reviews draw on that owner's review allowance.
2. GitHub Actions CI runs lint, tests, and other checks
3. A maintainer reviews the change
4. Address review feedback
5. Approval and merge

Common CodeRabbit commands:

- `@coderabbitai review` — incremental review of new commits
- `@coderabbitai full review` — review the entire pull request again
- `@coderabbitai summary` — regenerate the PR summary
- `@coderabbitai ignore` — skip further reviews on this PR

## Coding Standards

### Shell Scripts

- Use `#!/usr/bin/env bash` or `#!/bin/sh`
- Include `set -euo pipefail` for bash scripts
- Use `readonly` for constants
- Quote all variables: `"${VARIABLE}"`
- Add error handling
- Include usage comments

Example:

```bash
#!/usr/bin/env bash
set -euo pipefail

readonly SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

log_info() {
    echo "[INFO] $1"
}

main() {
    log_info "Starting process..."
    # Implementation
}

main "$@"
```

### Docker Compose

- Pin all image versions (no `:latest`)
- Use health checks for all services
- Add resource limits
- Use environment variables for configuration
- Include clear comments
- Group related services

### YAML

- Use 2-space indentation
- Keep lines under 100 characters
- Use consistent quoting style
- Add inline comments for complex configurations

### Documentation

- Use GitHub-flavored Markdown
- Include code examples
- Add table of contents for long docs
- Keep language clear and concise
- Update README when adding features

## Project Structure

```
zone/
├── .env.example              # Environment configuration template
├── .gitignore                # Git ignore rules
├── docker-compose.yml        # Main service definitions
├── docker-compose.dev.yml    # Hot-reload overlay (`dev` profile)
├── docker-compose.vpn.yml    # Full-tunnel overlay (`vpn` profile)
├── Makefile                  # Common tasks
├── README.md                 # Main documentation
├── CONTRIBUTING.md           # This file
│
├── auth/                     # Basic authentication
│   └── users.htpasswd        # Generated by setup
│
├── litellm/                  # LiteLLM configuration
│   └── config.yaml           # Routing and model config
│
├── ollama/                   # Ollama configuration
│   └── pull-models.sh        # Model initialization
│
├── searxng/                  # SearXNG configuration
│   └── settings.yml          # Search engine settings
│
├── scripts/                  # Utility scripts
│   ├── setup.sh              # Interactive setup and model downloads
│   ├── setup-models.py       # Feature plan, RAM/disk gates, progress
│   └── setup-features.json   # Feature-to-model catalog
│
└── backups/                  # Backup directory (gitignored)
```

### Adding New Services

1. Add service to `docker-compose.yml`
2. Pin image version
3. Add health check
4. Add resource limits
5. Configure networks appropriately
6. Update `.env.example` with new variables
7. Document in README.md
8. Add Makefile targets if needed

### Modifying Configurations

1. Update relevant config file
2. Update `.env.example` if adding variables
3. Update `docker-compose.yml` if changing service config
4. Test changes locally
5. Update documentation
6. Note breaking changes in PR description

## Security Considerations

### Never Commit

- Real `.env` files
- `auth/users.htpasswd`
- Private keys or certificates
- VPN credentials
- API keys

### Always

- Use `.env.example` for templates
- Pin Docker image versions
- Validate user input in scripts
- Use secure defaults
- Document security implications

## Documentation Guidelines

### README Updates

When adding features, update:

- Features list
- Configuration section
- Usage examples
- Troubleshooting if applicable
- Architecture diagram if needed

### Code Comments

- Explain **why**, not **what**
- Document complex logic
- Add TODO comments for future improvements
- Use consistent comment style

### Configuration Comments

- Explain purpose of each setting
- Document valid values/ranges
- Link to external documentation
- Warn about security implications

## Releasing

Releases are immutable once published: GitHub refuses any asset added afterwards. The **Release** workflow therefore builds into a draft and publishes it last, once every asset is attached.

```sh
git tag v1.2.3 <commit on main whose CI is green>
git push origin v1.2.3
gh release create v1.2.3 --draft --verify-tag --title 'Zone 1.2.3' --notes-file notes.md
gh workflow run release.yml --ref main -f tag=v1.2.3
```

Dispatch the workflow from `main`: only runs from `main` can reach the signing certificates, so a run from any other branch can't sign. Skipping `gh release create` is fine: the workflow then drafts the release with generated notes. Never publish the draft by hand. Homebrew and APT follow in the **Release Channels** workflow, which also runs on its own (`gh workflow run release-channels.yml -f tag=v1.2.3`) for a release that's already published. A tag whose release is already published can't be released again, so fix forward with the next version.

LTS tags (`vX.Y.Z-lts`) follow [docs/LTS.md](docs/LTS.md) instead.

### Signing

Apple certificates and profiles live in [fastlane match](https://docs.fastlane.tools/actions/match/) storage: the S3 bucket `bitecode-zone-signing` in `ap-southeast-2`, encrypted with `MATCH_PASSWORD`. The signing jobs run in the protected `signing` environment, which deploys only from `main` and holds the `MATCH_PASSWORD` secret. They read the bucket through the read-only AWS role `zone-signing-reader`, named by the `ZONE_SIGNING_ROLE` repository variable and assumed with GitHub OIDC. The role trusts only tokens for `environment:signing`, so pull requests and other branches build unsigned. The Release workflow also refuses a tag whose commit isn't on `main`, checked against the fully qualified `refs/remotes/origin/main` so a tag named `origin/main` can't stand in for the branch, and an unmerged commit can't reach the signing certificate.

The bucket (private, versioned, encrypted, TLS-only), the role, the `signing` environment and the repository variables `ZONE_SIGNING_ROLE` and `ZONE_SIGNING_BUCKET` already exist in the Bitecode AWS account (`730986603828`). `ZONE_SIGNING_BUCKET` and `ZONE_SIGNING_REGION` are optional and override the default bucket and region.

- **macOS**: with `MATCH_PASSWORD`, the macOS jobs run `fastlane mac signing` to install the Developer ID certificate, and `package-tauri.sh` signs the app, then notarizes it when the three App Store Connect secrets are set. Without `MATCH_PASSWORD` the app ships ad-hoc signed; with it but without the App Store Connect secrets, it ships signed but not notarized. Either way the run warns, and Gatekeeper refuses to open the app.
- **iOS**: publishing is opt-in. Set the repository variable `ZONE_IOS_PUBLISH` to `true` once the app record exists in App Store Connect. It then needs `MATCH_PASSWORD`, `APPLE_TEAM_ID`, `ZONE_SIGNING_ROLE` and the three App Store Connect secrets. With the opt-in unset, iOS is skipped with a warning and the rest of the release goes ahead; with it set and anything missing, the run fails and names what's missing.
- **Android**: publishes only when all of its secrets are set. None set skips it with a warning; some set fails the run, naming the missing ones.

One-time setup:

1. Create a team API key at [App Store Connect → Integrations](https://appstoreconnect.apple.com/access/integrations/api) under **Team Keys**, with the Developer role. Set the secrets `APP_STORE_CONNECT_API_KEY` (the `.p8`, base64-encoded), `APP_STORE_CONNECT_API_KEY_ID` and `APP_STORE_CONNECT_API_ISSUER_ID`:

   ```sh
   base64 -i AuthKey_XXXX.p8 | gh secret set APP_STORE_CONNECT_API_KEY -R bitecodehq/zone
   gh secret set APP_STORE_CONNECT_API_KEY_ID -R bitecodehq/zone
   gh secret set APP_STORE_CONNECT_API_ISSUER_ID -R bitecodehq/zone
   ```

2. The Apple Account Holder runs the signing setup, since only they can create Developer ID certificates. The team ID is under **Membership details** at [developer.apple.com/account](https://developer.apple.com/account). Log in to AWS right before: the script exports the session's credentials once, and they don't refresh during the run.

   ```sh
   aws login --profile bitecode
   FASTLANE_USER=<Apple ID> scripts/signing-setup.sh <team id>
   ```

   The script keeps `MATCH_PASSWORD` in their macOS login keychain (service `zone-match-password`) and stops if it can't store it there. It runs the iOS lanes first, registering the App ID with `produce` and creating or reusing the App Store certificate and profile, then the macOS lanes for the Developer ID certificate. Last, it sets `MATCH_PASSWORD` in the `signing` environment and `APPLE_TEAM_ID` as a repository variable.

Rerun `scripts/signing-setup.sh` when a certificate expires or the profile lapses: it renews what has expired and reuses the rest. A revoked certificate still looks valid to match, so remove it first, then rerun. Either delete its objects under `<team id>/` in the bucket, or run `bundle exec fastlane match nuke distribution` (iOS) or `bundle exec fastlane match nuke developer_id` (macOS) with the same `MATCH_PASSWORD`, `APPLE_TEAM_ID` and AWS credentials the script uses. `nuke` revokes every certificate of that type on the team, not only the revoked one.

## Getting Help

- **Issues**: Search existing issues or open a new one
- **Discussions**: Use GitHub Discussions for questions
- **Documentation**: Check README and wiki
- **Examples**: Look at `docker-compose.override.yml.example`

## Recognition

Contributors will be acknowledged in:

- Release notes
- README contributors section
- Git commit history

Thank you for contributing to Zone!
