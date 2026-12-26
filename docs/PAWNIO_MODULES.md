# Bundled Signed PawnIO SMBus Modules

LumenRGB bundles four unmodified, cryptographically signed PawnIO SMBus modules in `assets/` for optional DDR4/DDR5 RGB RAM lighting control across AMD and Intel platforms without `WinRing0.sys`:

- **Upstream Repository:** https://github.com/namazso/PawnIO.Modules
- **Upstream Release Tag:** `0.2.12` (`release_0_2_12.zip`)
- **Kernel Driver Requirement:** [PawnIO](https://pawnio.eu/) (`PawnIO.sys` verifies the module signature before executing any SMBus ioctl; unsigned or modified binaries are rejected by the driver).

## SHA-256 Verification Checksums

| File | Size | SHA-256 | Target SMBus Controller |
| --- | --- | --- | --- |
| `assets/SmbusPIIX4.bin` | 42,404 B | `91F9B4B1C39E3D399CE48477A89D8F6BD3E58A2241064A4DAEC3A1513DFF56E5` | AMD AM4 / AM5 PIIX4 SMBus |
| `assets/SmbusI801.bin` | 55,540 B | `A0F7D066E7EFDA28C0E754C1F52DBD8DC280D388BA8575B514A80CB67490530C` | Intel PCH I801 SMBus |
| `assets/SmbusIntelSkylakeIMC.bin` | 19,828 B | `2E2D6C1E541FDFE598AA8DF4D334E11C491C8A84F23E8256DD18119DD420DBD2` | Intel Skylake / Cascade Lake IMC SMBus |
| `assets/SmbusNCT6793.bin` | 21,244 B | `DB068C6A87C0066EBFB7F691D88422FEE8AF350898E7A7F0DB100FD6632BAB17` | Nuvoton NCT6793 SuperIO SMBus |

All SMBus transfers are serialized through the Windows named mutex `Global\Access_SMBUS.HTP.Method` with a bounded 300 ms timeout (`src/hw/ene_ram.rs`). If PawnIO is not installed, LumenRGB skips SMBus RAM control cleanly while running all USB HID devices normally.
