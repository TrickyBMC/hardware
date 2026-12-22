# AGENTS.md — TrickyBMC hardware repo

Guidance for any coding agent (and humans) contributing here. Agent-agnostic on
purpose: no tool is assumed.

## What this repo is

The hardware reference & board database for **TrickyBMC** — an independent, open
alternative firmware/KVM toolkit for ASPEED-based BMCs. It holds: AST SoC notes
(`soc/`), BMC module docs (`modules/<vendor>/<module>/`), the per-board database
(`boards/<vendor>/<board>/`), host flashing/diagnostic tools (`host-tools/`), and
open-hardware PCB designs (`designs/`).

Not affiliated with ASPEED, AMI, ASUS, or any vendor — see `NOTICE`.

## Non-negotiable rules

1. **No vendor trademarks in names.** Directories, files, crates, and products use
   neutral names. Use ASPEED/AST/AMI/MegaRAC/ASUS/ASMB only as factual
   compatibility statements in prose.
2. **No secrets, no personal data, no per-unit identifiers.** Never commit IPs,
   credentials, emails, SSH keys, SMBIOS UUIDs, board/module serial numbers, or a
   specific unit's MAC. Board fingerprints are published with per-unit fields
   **redacted** (keep model-level identifiers only). Run `scrub-check.sh` before
   any push.
3. **No vendor binaries.** Never commit vendor firmware images, BIOS blobs, or
   decompiled vendor code. Original (clean-room) work and upstream OSS only.
4. **Flashing is dangerous.** Any procedure that writes a BMC's flash must back up
   first, prove a recovery path, and never touch the bootloader region
   unprompted. Document recovery alongside any flash procedure.

## Adding a board

Create `boards/<vendor>/<board>/` (lowercase, hyphenated). Include a `README.md`
(vendor, model, SoC, BMC module, status), `fingerprint.md` (SCU strap, silicon
id, GPIO strap dump, model-level DMI — serial/UUID/MAC redacted), and, when known,
`quirks.md` and `recovery.md`. The directory tree is the index; do not add a
hand-maintained board list to keep in sync.

## Working here: hooks & CI

- **Enable the pre-commit hook once per clone:** `git config core.hooksPath .githooks`.
  It runs the secret/PII scrub (and, in the hardware repo, `cargo fmt --check`)
  before each commit. Bypass only in an emergency with `git commit --no-verify`.
- **PRs run lightweight validation** (`.github/workflows/ci.yml`): the scrub as an
  enforced backstop, plus build/clippy/test or shellcheck. No artifacts are built.
- **Releases are cut from semver tags** (`.github/workflows/release.yml`):
  `git tag v0.1.0 && git push origin v0.1.0` builds and publishes the artifacts.
  Nothing heavy runs on an ordinary push.
- **Supply chain:** third-party Actions are pinned by commit SHA and bumped by
  Dependabot; workflows request least-privilege `permissions`.
