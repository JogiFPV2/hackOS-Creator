# Supported hardware

The scan decides support per component. As a summary:

| Hardware | Status |
|---|---|
| Intel Core 2 (Penryn) through 10th gen (Comet Lake), desktops and laptops | Supported. The newest macOS depends on the CPU (Penryn: High Sierra, or Catalina with telemetrap; Nehalem to Ivy Bridge: Monterey; Haswell and newer: Tahoe) and on the graphics below |
| Intel 10th gen Ice Lake laptops (Iris Plus G4/G7) | Supported |
| Intel 11th–14th gen desktops (Rocket Lake, Alder Lake, Raptor Lake) | Supported with a supported AMD graphics card; the integrated graphics cannot be used |
| Intel HEDT: X58, X79, X99, X299 | Supported with a supported graphics card |
| AMD FX, A-series and AM1 Athlon (Bulldozer and Jaguar families) | Supported up to macOS 12 Monterey, with a supported graphics card |
| AMD Ryzen and Threadripper desktops (Zen 1 to Zen 5) | Supported with a supported graphics card |
| AMD Ryzen laptops and desktops with Vega graphics (Raven Ridge to Barcelo: Ryzen 2000–5000 and 7030-series APUs, Athlon 200GE/3000G) | Supported through NootedRed (macOS 10.15 and newer) |
| Intel Arrow Lake desktops | Experimental, with a supported AMD graphics card |
| Intel 11th gen and newer laptops (Iris Xe, Arc graphics); AMD laptops with RDNA graphics (Radeon 600M and newer: Ryzen 6000, 7035, 7040 series and later); Atom-class Celeron/Pentium N and N100 | Not supported: their graphics have no macOS driver |

Graphics:

| GPU | macOS |
|---|---|
| Intel HD 3000 (Sandy Bridge) | 10.13 High Sierra |
| Intel HD 4000 (Ivy Bridge) | Up to 11 Big Sur |
| Intel HD/Iris (Haswell, Broadwell) | Up to 12 Monterey |
| Intel HD 520/530, Iris 540/550 (Skylake) | Up to 26 Tahoe; from Ventura on it runs as Kaby Lake through a device-id spoof (Iris Pro 580 and HD 510: up to Monterey) |
| Intel UHD/Iris (Kaby Lake, Coffee Lake, Comet Lake), Iris Plus G4/G7 (Ice Lake) | Up to 26 Tahoe |
| AMD RX 460–590 (Polaris), Vega 56/64, Radeon VII, RX 5500–5700 (Navi 10/14), RX 6600/6600 XT, 6800, 6800 XT, 6900 XT (Navi 21/23) | Native up to 26 Tahoe (Navi 21 from 11.4, Navi 23 from 12.1) |
| AMD RX 6650 XT, RX 6950 XT, RX 6900 XT XTXH | Up to 26 Tahoe through a device-id spoof or NootRX |
| AMD RX 6700/6750 series (Navi 22) | macOS 12 to 26 Tahoe through NootRX |
| AMD HD 7000, R7/R9 200/300 and Fury (GCN 1–3) | Up to 12 Monterey |
| NVIDIA Kepler (GTX 650–780 Ti, GTX Titan, Kepler GT 640/710/720/730) | Native through Big Sur. Monterey through Sequoia require post-install graphics patches. |
| NVIDIA Fermi | High Sierra with native drivers. Big Sur through Sequoia offer the experimental OpenGL patch path. |
| NVIDIA Maxwell and Pascal (GTX 745–1080 Ti, GT 1030) | 10.13.6 High Sierra with a matching Web Driver. Big Sur through Sequoia offer experimental OpenGL acceleration after patching. Apps that require Metal remain unavailable. |
| AMD RX 6300/6400/6500 (Navi 24), RX 7000, RX 9000; NVIDIA GTX 16 / RTX series | No Apple driver. NVIDIA Turing and newer desktop cards can use the third-party NullMoth Metal driver on macOS 15.5+ and 26 (installed afterwards); other cards are disabled so another GPU can drive the display |

Some cards need a device-id spoof that the app adds for you (for example
Lexa-based RX 550/560 variants); a few have no macOS driver at all (RX 580
2048SP, RX 590 GME, and the GT1 graphics of most Pentium and Celeron chips).
The scan checks the exact PCI id, not the marketing name.

macOS 13 Ventura and newer need a CPU with AVX2 (Intel Haswell / 4th gen or
newer except Pentium and Celeron, AMD Zen). CPUs without it stop at Monterey
at the latest; the only way past that is CryptexFixup, which has real
drawbacks (no delta updates, and AMD Polaris, Vega and Navi cards lose
acceleration), so the app says so before you pick it. The app also accounts
for the SMBIOS models Apple still supports in each release, Wi-Fi and
Bluetooth chipsets, audio codecs and Ethernet controllers, and says which
features will not work (for example Intel Wi-Fi needs HeliPort on Tahoe, and
analog audio needs an extra step on Tahoe because Apple removed AppleHDA).

## macOS versions

macOS 10.13 High Sierra through **macOS 26 Tahoe**. Tahoe is the last macOS
that runs on Intel processors: macOS 27 supports Apple silicon only, so no
PC can run it.
