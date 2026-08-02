# 8BitDo Ultimate 2C DInput report mapping

This mapping was measured from the wired controller in Android/DInput mode on macOS.

Byte indexes are zero-based. Each input report contains 10 bytes. Byte 0 is the report ID `0x01`.

## Digital buttons

| Control | Byte | Mask |
| --- | ---: | ---: |
| A | 1 | `0x01` |
| B | 1 | `0x02` |
| L4 | 1 | `0x04` |
| X | 1 | `0x08` |
| Y | 1 | `0x10` |
| R4 | 1 | `0x20` |
| L1 | 1 | `0x40` |
| R1 | 1 | `0x80` |
| LT digital flag | 2 | `0x01` |
| RT digital flag | 2 | `0x02` |
| Minus | 2 | `0x04` |
| Plus | 2 | `0x08` |
| Chess-pattern button | 2 | `0x10` |
| L3 | 2 | `0x20` |
| R3 | 2 | `0x40` |

The LT and RT digital flags activate near analog value `0x20`.

The Square and Star buttons produced no HID report and no visible LED change in DInput mode. The daemon cannot bind them through this interface.

## D-pad

Byte 3 contains a hat-switch value.

| Direction | Value | Evidence |
| --- | ---: | --- |
| Up | `0x00` | Measured |
| Up-right | `0x01` | Inferred from hat sequence |
| Right | `0x02` | Measured |
| Down-right | `0x03` | Inferred from hat sequence |
| Down | `0x04` | Measured |
| Down-left | `0x05` | Inferred from hat sequence |
| Left | `0x06` | Measured |
| Up-left | `0x07` | Inferred from hat sequence |
| Neutral | `0x0F` | Measured |

## Analog controls

| Control | Byte | Minimum | Center | Maximum |
| --- | ---: | ---: | ---: | ---: |
| Left stick X | 4 | Left `0x00` | `0x7F` | Right `0xFF` |
| Left stick Y | 5 | Up `0x00` | `0x7F` | Down `0xFF` |
| Right stick X | 6 | Left `0x00` | `0x7F` | Right `0xFF` |
| Right stick Y | 7 | Up `0x00` | `0x7F` | Down `0xFF` |
| RT | 8 | Released `0x00` | Not applicable | Pressed `0xFF` |
| LT | 9 | Released `0x00` | Not applicable | Pressed `0xFF` |

Cardinal stick movement also caused small changes on the other axis. Action bindings must use a deadzone instead of testing for exact center values. Trigger values also moved briefly between `0x00` and `0x01` while released, so analog trigger actions need a small release threshold.
