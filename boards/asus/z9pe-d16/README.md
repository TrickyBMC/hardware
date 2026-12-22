# ASUS Z9PE-D16 (Series)

| | |
|---|---|
| Vendor | ASUS |
| Board | Z9PE-D16 Series |
| BMC SoC | ASPEED AST2300 (rev A1) |
| BMC module | ASUS ASMB6 (see [`../../../../modules/asus/asmb6/`](../../../../modules/asus/asmb6/)) |
| Flash | 32 MB SPI NOR (Macronix MX25L256-class), on the pluggable ASMB6 module |
| Status | **mainline Linux 6.12 boots to userspace** (spike); firmware WIP |

Dual-LGA2011 server board; the AST2300 is soldered to the mainboard while the BMC
SPI flash lives on the pluggable ASMB6 module. This is TrickyBMC's reference board.

- Identity & fingerprint: [`fingerprint.md`](fingerprint.md)
- Board-specific quirks (GPIO/fan/LED/I²C): `quirks.md` *(TODO)*
- Recovery notes: `recovery.md` *(TODO)*

## Notes

- Onboard video is the AST2300; a mainboard strap (`VGA_SW1`) enables/disables it.
  The host-side PCIe→AHB ("P2A") recovery path needs onboard VGA enabled.
- The AST2300 video engine emits ASPEED's compressed format (no standard JFIF);
  the TrickyBMC viewer decodes it in the browser.
