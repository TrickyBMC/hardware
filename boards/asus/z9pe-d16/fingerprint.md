# Z9PE-D16 — identity fingerprint

Used by the firmware's self-identify board table. **Model-level only** — per-unit
values (baseboard serial, SMBIOS UUID, the BMC MAC) are deliberately omitted.

## BMC-readable (the runtime key)

The BMC can read these itself over the AST2300, so they are the matching key when
firmware runs on an unknown board.

| Source | Register | Value |
|---|---|---|
| Silicon revision | SCU `0x1E6E207C` | `0x01010303` (AST2300 rev A1) |
| Hardware strap | SCU `0x1E6E2070` | `0x0A19C496` |
| GPIO data A–D | `0x1E780000` | `0xFFFFF7BD` (dir `0x00000801`) |
| GPIO data E–H | `0x1E780020` | `0xFBFFFF38` (dir `0x00000046`) |
| GPIO data I–L | `0x1E780070` | `0xFFFFCFFE` (dir `0x00000018`) |
| GPIO `0x078` / `0x080` | | `0xFF0000FF` / `0x00300EFF` |

Input-sense mirrors at `0x0C0/0x0C4/0x0C8` match the A–D/E–H/I–L data registers.
Decoding *which* GPIO bits are ASUS board-ID straps needs a second ASMB-based board
to diff against; until then this is a fingerprint, not a decoded ID.

## Host-readable (the human label)

From host SMBIOS/DMI (the BMC cannot read this itself):

| Field | Value |
|---|---|
| System / Baseboard product | `Z9PE-D16 Series` (ASUSTeK) |
| Board version | `1.0X` |
| BIOS | AMI, version `5601`, dated 2015-06-11 |
| Onboard devices (DMI type 10) | Intel I350 (Ethernet), AST2300 (Video), Intel C600 SCU (SAS) |

*(Baseboard serial, SMBIOS UUID, and the BMC MAC exist on real units but are
per-unit identifiers and are not published here.)*
