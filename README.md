# trickybmc-hardware

The hardware reference & board database for
**[TrickyBMC](https://github.com/trickybmc)** — an independent, open alternative
firmware/KVM toolkit for ASPEED-based BMCs.

> Not affiliated with ASPEED, AMI, ASUS, or any other company. Trademarks are
> used only to describe compatibility. See [NOTICE](NOTICE).

## Layout

The directory tree *is* the index — no hand-maintained list to drift:

- **[`soc/`](soc/)** — SoC reference (register/peripheral maps, video-engine
  format, family deltas). e.g. `soc/ast2300/`.
- **[`modules/`](modules/)** `<vendor>/<module>/` — pluggable BMC modules
  (pinout, flash chip, which boards use them). A module spans many boards, so it
  is documented once. e.g. `modules/asus/asmb6/`.
- **[`boards/`](boards/)** `<vendor>/<board>/` — per-board database: `README.md`,
  `fingerprint.md` (identity), and (when known) `quirks.md`, `recovery.md`.
  e.g. `boards/asus/z9pe-d16/`.
- **[`host-tools/`](host-tools/)** — host-side flashing & diagnostics (backup →
  verify-recovery → gated flash → restore; emit a board fingerprint to submit).
- **`designs/`** — open-hardware PCB designs (a clone flash module, a USB-C
  flasher). See the roadmap in the firmware repo.

## Board fingerprints

Boards are identified by a runtime **fingerprint** the BMC can read itself (SCU
straps, silicon id, GPIO strap dump), labelled by host DMI. Published fingerprints
are **model-level only** — per-unit serials, SMBIOS UUIDs, and MACs are redacted.
Run [`scrub-check.sh`](scrub-check.sh) before any push.

## Contributing a board

See [`AGENTS.md`](AGENTS.md). Create `boards/<vendor>/<board>/`, add the
fingerprint (redacted), and let the directory tree be the index.
