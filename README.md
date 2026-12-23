# hackOS Creator

Aplikacja, która z komputera PC robi instalator macOS: skanuje sprzęt, sprawdza, które wydania macOS na nim zadziałają, buduje pasujące EFI z OpenCore i zapisuje startowy pendrive.

*English: hackOS Creator scans a PC, builds an OpenCore EFI for it and writes a macOS installer USB drive. The interface is available in English, Polish and Turkish. It is based on [OpCore-OneClick](https://github.com/redpersongpt/OpCore-OneClick) by redpersongpt.*

> **Wersja 0.1.0 jest wersją testową.** Na prawdziwym sprzęcie z kartą NVIDIA RTX 30 nie była jeszcze sprawdzona.

## Jak to działa

1. **Skanowanie.** Aplikacja odczytuje procesor, grafikę, chipset, dźwięk, sieć, dyski, kontrolery USB i tabele ACPI. Niczego przy tym nie zmienia.
2. **Sprzęt i zgodność.** Możesz poprawić wykryte dane. Aplikacja pokazuje, które wydania macOS da się uruchomić i dlaczego.
3. **BIOS.** Lista ustawień, które trzeba zmienić samodzielnie.
4. **Budowa EFI.** Najpierw widać plan, potem aplikacja pobiera OpenCore i kexty, tworzy `config.plist` i sprawdza go programem `ocvalidate`.

   **Mapa portów USB** (Windows): przycisk „Mapuj porty” pokazuje na żywo, które porty reagują, gdy wkładasz pendrive do kolejnych gniazd. Gotowa mapa trafia do EFI. macOS używa najwyżej 15 portów na kontroler.
5. **Instalator USB.** Aplikacja pobiera macOS Recovery z serwerów Apple, sprawdza obraz i zapisuje go razem z EFI na wybranym pendrivie. Reszta systemu pobiera się podczas instalacji, więc komputer potrzebuje internetu.

   **Instalacja bez internetu** (macOS 11 i nowsze, zapis tylko w Windowsie): po włączeniu tej opcji aplikacja pobiera też pełny instalator macOS i zapisuje go na drugiej partycji pendrive'a. W Recovery uruchamia się go jednym poleceniem w Terminalu; aplikacja pokazuje dokładną instrukcję po zapisie. Potrzebny jest pendrive 32 GB lub większy i około 18 GB wolnego miejsca na dysku. Cała instalacja tą drogą nie była jeszcze sprawdzona na prawdziwym sprzęcie.

   **Osobny dysk wewnętrzny** (tylko w Windowsie): zamiast pendrive'a można przygotować drugi dysk w komputerze. Dostaje partycję EFI (512 MB) i Recovery (10 GB), a reszta zostaje wolna na macOS. Aplikacja blokuje dyski z Windowsem, Linuksem, macOS, plikami rozruchowymi, BitLockerem albo zawartością, której nie umie rozpoznać, i każe wpisać model oraz pojemność dysku. Ten tryb sprawdzono na wirtualnym dysku, jeszcze nie na prawdziwym.

Szczegółowa lista obsługiwanego sprzętu: [docs/supported-hardware.md](docs/supported-hardware.md).

## Karty NVIDIA (GTX 16, RTX 20, 30, 40 i 50)

Apple nie ma sterownika do tych kart. Aplikacja przygotowuje EFI pod niezależny [sterownik NullMoth](https://github.com/nullmoth/nvidia-macos-driver) dla macOS 15.5 i nowszych oraz 26:

- `EFI/OC/config.plist` uruchamia instalator na podstawowym obrazie z firmware'u, bez akceleracji,
- `EFI/OC/config-nvidia.plist` zawiera ustawienia dla systemu z już zainstalowanym sterownikiem. Nie używaj go w instalatorze, bo nie będzie obrazu.

Autorzy sterownika oznaczają karty RTX 30 i 40 jako jeszcze niepotwierdzone testami. Sterownik nie jest częścią tej aplikacji i ma własną licencję (wydania do 3.4.1 włącznie: PolyForm Noncommercial, kolejne: GPL-3.0).

## Wymagania

- Windows 10 lub 11 (x64). Aplikacja prosi o uprawnienia administratora, bo wymaga ich zapis pendrive'a.
- Pendrive o pojemności co najmniej 4 GB (32 GB do instalacji bez internetu). **Zostanie wymazany.**
- Połączenie z internetem.

Kod działa też w Linuksie i macOS, ale celem projektu jest Windows.

## Bezpieczeństwo

- Do zapisu można wybrać tylko nośnik zewnętrzny. Dysk z działającym systemem jest zablokowany.
- Potwierdzenie wymaga wpisania pojemności nośnika, jest ważne kilka minut i działa raz. Tuż przed wymazaniem aplikacja ponownie sprawdza, czy to ten sam nośnik.
- Pobierane pliki są sprawdzane sumami SHA-256, a obraz Recovery listą sum kontrolnych Apple.
- Numery seryjne powstają na Twoim komputerze. Aplikacja nie zbiera danych.

## Budowanie ze źródeł

Potrzebne są Node.js 22, Rust (stable) i [wymagania Tauri](https://v2.tauri.app/start/prerequisites/).

```bash
git clone https://github.com/JogiFPV2/hackOS-Creator.git
cd hackOS-Creator
npm ci
npm run tauri:dev
npm run tauri:build
```

Testy:

```bash
npx tsc --noEmit && npx vitest run
cd src-tauri && cargo test && cargo clippy --all-targets -- -D warnings
```

Więcej: [CONTRIBUTING.md](CONTRIBUTING.md), [docs/architecture-map.md](docs/architecture-map.md), [SECURITY.md](SECURITY.md), [CHANGELOG.md](CHANGELOG.md).

## Autorzy i licencja

hackOS Creator powstał na bazie [OpCore-OneClick](https://github.com/redpersongpt/OpCore-OneClick), którego autorem jest redpersongpt i współtwórcy. Licencja: [Apache-2.0](LICENSE), informacje o pochodzeniu i zmianach: [NOTICE](NOTICE). Projekt korzysta z pracy wielu osób; każdy składnik jest pobierany z oryginalnego źródła i zachowuje swoją licencję:

- [Acidanthera](https://github.com/acidanthera): OpenCore, Lilu, WhateverGreen, AppleALC, VirtualSMC, RestrictEvents and the OpenCore utilities (`ocvalidate`, `macserial`, `macrecovery`)
- [Dortania](https://github.com/dortania): the OpenCore Install Guide and post-install guides this app follows
- [OpenIntelWireless](https://github.com/OpenIntelWireless): itlwm, AirportItlwm, IntelBluetoothFirmware, HeliPort
- [Mieze](https://github.com/Mieze): IntelMausi, RealtekRTL8111, LucyRTL8125Ethernet
- [ChefKiss](https://github.com/ChefKissInc): NootedRed, NootRX
- [VoodooI2C](https://github.com/VoodooI2C): VoodooI2C and its satellites
- [USBToolBox](https://github.com/USBToolBox): USB mapping tool and kext
- [AMD-OSX](https://github.com/AMD-OSX): AMD_Vanilla kernel patches
- [corpnewt](https://github.com/corpnewt): SSDTTime, ProperTree, GenSMBIOS; opis metody instalacji offline w [UnPlugged](https://github.com/corpnewt/UnPlugged)
- [NullMoth](https://github.com/nullmoth/nvidia-macos-driver): sterownik NVIDIA Metal dla macOS

Projekt nie jest powiązany z Apple. macOS jest znakiem towarowym Apple Inc. Przed instalacją na sprzęcie innym niż Apple przeczytaj umowę licencyjną macOS.
