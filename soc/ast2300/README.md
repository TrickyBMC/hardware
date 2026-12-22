# ASPEED AST2300 — SoC reference

Notes for TrickyBMC. The AST2300 is an ARM926EJ-S (ARMv5TEJ) BMC SoC.

## Family relationship

The AST2300 peripheral map matches the AST2400's; mainline Linux's AST2400 ("g4")
drivers cover essentially every block, so TrickyBMC targets it as `aspeed-g4` plus
small AST2300 deltas rather than a new port. Confirmed by booting mainline Linux
6.12 on real silicon (device tree `#include "aspeed-g4.dtsi"`,
`compatible = "aspeed,ast2300", "aspeed,ast2400"`).

## Key blocks (base addresses)

| Block | Base | Notes |
|---|---|---|
| SCU (clock/reset/straps) | `0x1E6E2000` | silicon id `0x7C`, hw strap `0x70` |
| SDRAM controller (MCR) | `0x1E6E0000` | |
| FMC (SPI flash) | `0x1E620000` | flash mapped at AHB `0x20000000` |
| Video engine | `0x1E700000` | ASPEED compressed output (no JFIF) |
| USB vHub (gadget/UDC) | `0x1E6A0000` | mainline `aspeed-vhub` drives it (IRQ 5, SCU bit 14) |
| GPIO | `0x1E780000` | board-ID straps live here |
| Watchdog | `0x1E785000` | SoC reset: reload `0x04`←`0x10`, ctrl `0x0C`←`0x03` |
| UART5 (console) | `0x1E784000` | `ttyS4` |

## Recovery

Host-side PCIe→AHB ("P2A") over the ASPEED VGA BAR can read **and** write the BMC
flash with the BMC CPU clock-gated — the brick-safe path. See `../../host-tools/`
and the recovery runbook.
