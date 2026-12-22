# ASUS ASMB6 (BMC module)

A small pluggable module (~22×17 mm, 2×7-pin connector) carrying the **BMC SPI
flash** for ASUS server boards whose AST2300 is soldered to the mainboard. ASUS
reuses the ASMB6 across multiple boards, so it is documented once here and
referenced by each board under [`../../../boards/`](../../../boards/).

| | |
|---|---|
| Connector | 2×7 (14-pin). **Female** on ASMB6 (newer ASMB modules are male) |
| Carries | SPI NOR flash (32 MB, Macronix MX25L256-class) + decoupling |
| Flash bus | AST2300 FMC CS0 (SPI): CS#, CLK, SI, SO, WP#, HOLD#/RESET#, 3V3, GND |
| MAC/serial label | cosmetic — the real MAC lives in the flash `/conf`, not a separate EEPROM |

## Open items

- **Connector pinout** (14 pins → SPI signals): not yet traced. Needed to design a
  clone module and the USB-C flasher (`../../../designs/`).
- Confirm nothing else is on the module (no reset supervisor / I²C EEPROM / level
  shifter) — expected to be flash + caps only.

## Boards using this module

Walk [`../../../boards/`](../../../boards/) — e.g. `boards/asus/z9pe-d16/`.
(No hand-maintained list here on purpose; the board tree is the index.)
