# p2a — host-side AST2300 P2A peek/poke + flash read/write

Runs on the x86_64 host. Accesses the BMC's AHB (SoC registers and
memory-mapped SPI flash at 0x20000000) through the ASPEED VGA function's P2A window.

Status: register read/poke and flash **read** are **proven on hardware** (2026-12-21: AST2300 A1,
u-boot region read matches the BMC-side backup byte-for-byte). The flash **write** path and the ARM
clock-gate are **built but UNTESTED on hardware** — validate per docs/p2a-runbook.md.

## Build (on the Mac, static, no host toolchain needed)
    cargo build --release --target x86_64-unknown-linux-musl   # -> target/.../release/p2a
Copy to the host (ephemeral RAM disk) and run as root.

## Read / poke
    p2a id                        # strap + silicon id + ARM-clock state
    p2a rd 0x1e6e2000 4           # 4 words of SCU
    p2a dump 0x20000000 0x2000000 flash-p2a.bin   # full 32 MB flash read (read-only)
    p2a wr <ahb> <val>            # one 32-bit AHB write (register poke)

## BMC ARM quiesce (reversible clock-gate; keeps AHB/P2A + FMC alive)
    p2a armstop                   # unlock SCU, set SCU70[0] -> stop ARM core
    p2a armstart                  # clear SCU70[0] -> restart ARM core
Stopping the ARM drops the BMC (KVM/IPMI/sensors) until armstart. Required before any flash write
(the BMC writes /conf jffs2 on this same chip; concurrent FMC use corrupts writes).

## Flash write path (FMC user-mode command engine, CE0, flash @ 0x20000000)
    p2a flashid                   # JEDEC ID via RDID 0x9f (non-destructive; ARM must be stopped)
    p2a erase <ahb> <4k|64k> --force
    p2a prog  <ahb> <file>  --force            # region must be pre-erased
    p2a writetest <ahb> --force                # orchestrated SAFE recovery proof

`writetest` (64 KiB-aligned addr, >= 0x1000000) runs atomically with an ARM-restart drop-guard:
pre-check sector all-0xFF -> armstop -> flashid -> erase -> verify 0xFF -> program pattern ->
verify -> erase back to 0xFF -> armstart. Point it at a scratch sector in the empty upper 16 MB.

## Safety
- Destructive ops require `--force`; erase/prog refuse addr < 0x40000 (u-boot); writetest refuses
  addr < 0x1000000, non-64K-aligned, or a sector that isn't already all-0xFF.
- Get explicit user OK at the time of any write, and warn the KVM-viewer session to close first.
- Keep a verified full 32 MB backup before any non-trivial write.
- The P2A key is unlocked on start and re-locked on exit.
- Mechanism follows culvert src/bridge/p2a.c + src/soc/{sfc,clk}.c and the AMI GPL u-boot SPI driver
  (all referenced in docs/p2a-runbook.md and research/notes/p2a-live-dump.md).
