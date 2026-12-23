import type { TroubleText } from './troubleshoot';

/** Polish troubleshooting texts, by entry id. */
export const TROUBLE_PL = {
  'black-screen': {
    title: 'Czarny ekran lub brak obrazu po uruchomieniu',
    symptoms: [
      'Ekran gaśnie po tekście startowym lub logo Apple',
      'Monitor zgłasza brak sygnału, gdy zaczyna się ładować macOS',
      'Log startowy zatrzymuje się na „IOConsoleUsers: gIOScreenLockState 3”',
    ],
    causes: [
      'Monitor jest podłączony do wyjścia, którego macOS nie obsługuje (złącza na płycie przy iGPU bez ekranu albo odwrotnie)',
      'Nadal aktywna jest karta, której macOS nie obsługuje (NVIDIA GTX 10/RTX, AMD RX 6400/6500 oraz RX 7000 i nowsze, Intel Arc)',
      'Błędne lub brakujące właściwości framebuffera iGPU (AAPL,ig-platform-id, łatki złączy)',
      'Karta AMD RX 5000 / RX 6000 (Navi) bez boot-arg agdpmod=pikera',
    ],
    fixes: [
      'Uruchom z -v (tryb szczegółowy), aby zobaczyć ostatni wiersz przed zgaśnięciem ekranu',
      'Podłącz monitor do karty graficznej, gdy iGPU działa bez ekranu, a do płyty głównej, gdy obraz daje iGPU',
      'Wyłącz nieobsługiwane karty w BIOS-ie albo zostaw włączoną opcję „Wyłącz nieobsługiwane karty graficzne”',
      'AMD RX 5000 / RX 6000 (Navi): dodaj agdpmod=pikera (nie dla kart Polaris ani Vega); w macOS 26 z WhateverGreen zalecane jest agdpmod=ignore',
      'Laptopy: ekran wewnętrzny musi obsługiwać iGPU, a podświetlenie wymaga SSDT-PNLF',
    ],
    advanced: [
      'Wypróbuj inne złącze (DisplayPort lub HDMI); część framebufferów włącza tylko niektóre',
      'Przy zgłaszaniu problemu pomagają boot-args diagnostyczne WhateverGreen, np. -igfxdump',
    ],
  },
  exitbs: {
    title: 'Zatrzymanie na [EB|#LOG:EXITBS:START] lub „End RandomSeed”',
    symptoms: [
      'Log startowy zatrzymuje się na [EB|#LOG:EXITBS:START]',
      'Ostatni wiersz przed startem jądra to „End RandomSeed”',
      'Komputer restartuje się zaraz po wybraniu macOS w menu',
    ],
    causes: [
      'Ustawienia Booter nie pasują do tego firmware’u (DevirtualiseMmio, SetupVirtualMap, RebuildAppleMemoryMap, SyncRuntimePermissions, EnableWriteUnprotector)',
      'Brak łatek procesora: AMD wymaga łatek jądra AMD_Vanilla z właściwą liczbą rdzeni',
      'W profilu jest zła platforma procesora, więc EFI zbudowano dla innej generacji',
      'CSM jest włączony albo firmware nie działa w czystym trybie UEFI',
    ],
    fixes: [
      'Sprawdź platformę procesora w kroku Sprzęt i zbuduj EFI ponownie; ustawienia Booter zależą od platformy',
      'AMD: upewnij się, że Kernel → Patch zawiera łatki AMD_Vanilla, a liczba rdzeni zgadza się z liczbą rdzeni fizycznych',
      'Wyłącz CSM, włącz Above 4G Decoding, jeśli jest dostępne, i wczytaj domyślne ustawienia BIOS przed ponownym przejściem listy',
      'Intel 12. generacji i nowszy: wyłącz w BIOS-ie VT-d',
      'Gdy BIOS jest ustawiony, zbuduj EFI z kolejną próbą w polu „Ustawienia pamięci” w kroku Budowa EFI, po jednej naraz',
      'Zaktualizuj BIOS; na niektórych płytach przyczyną bywa stary firmware',
    ],
    advanced: [
      'Na niektórych płytach DevirtualiseMmio wymaga wpisów MmioWhitelist; zobacz poradnik Dortania dla swojej platformy',
      'OpenCore w wersji DEBUG (opcja budowy) zapisuje na partycji EFI log z ostatnim wykonanym krokiem',
    ],
  },
  'pci-config': {
    title: 'Zatrzymanie na „PCI Configuration Begin”',
    symptoms: [
      'Log startowy zatrzymuje się na „[ PCI configuration begin ]”',
      'Uruchamianie wisi przez kilka minut bez nowych komunikatów',
    ],
    causes: [
      'Nie udaje się przydzielić zasobów PCI (ustawienie Above 4G Decoding)',
      'Konflikty IRQ na starszych laptopach i komputerach stacjonarnych',
      'Nieobsługiwany kontroler dysków lub dysk NVMe',
      'Problemy z NVRAM lub RTC (zegar AWAC na chipsetach Intel serii 300 i nowszych)',
    ],
    fixes: [
      'Włącz Above 4G Decoding; jeśli BIOS nie ma takiej opcji, dodaj do boot-args npci=0x2000 (lub npci=0x3000)',
      'Na czas instalacji wyjmij lub wyłącz dodatkowe karty PCIe i dyski',
      'Zresetuj NVRAM z menu OpenCore',
      'Płyty Intel serii 300 i nowsze wymagają SSDT-AWAC lub SSDT-RTC0; sprawdź listę SSDT w kroku Przegląd',
    ],
  },
  'root-device': {
    title: '„Waiting for Root Device” lub znak zakazu',
    symptoms: [
      'Log startowy kończy się na „Still waiting for root device”',
      'Zamiast instalatora pojawia się przekreślone kółko',
    ],
    causes: [
      'macOS nie widzi kontrolera USB, do którego podłączony jest instalator',
      'Ponad 15 portów na kontrolerze bez mapy portów albo wyłączony XHCI hand-off',
      'Dyski w trybie RAID / Intel RST / VMD zamiast AHCI',
      'Chipset bez natywnej obsługi XHCI (na przykład H310, B360, H370, X79, X99, X299) i brak XHCI-unsupported.kext',
    ],
    fixes: [
      'Podłącz instalator do portu USB 2.0 albo innego portu USB 3 z tyłu obudowy',
      'Włącz w BIOS-ie XHCI hand-off i ustaw tryb SATA na AHCI (wyłącz Intel VMD)',
      'Przed instalacją zmapuj porty USB w Windows programem USBToolBox albo zostaw XhciPortLimit włączone tylko do czasu przygotowania mapy',
      'macOS 26: UTBMap.kext wymaga USBToolBox.kext 1.2.0 lub nowszego; natywny USBMap.kext wymaga nowych kluczy portów (usb-port-number / usb-port-type)',
    ],
  },
  'security-violation': {
    title: 'OCB: LoadImage failed - Security Violation',
    symptoms: [
      '„OCB: LoadImage failed - Security Violation” po wybraniu macOS',
      'Po wybraniu instalatora menu wraca lub się zawiesza',
    ],
    causes: [
      'Apple Secure Boot (SecureBootModel) jest włączony, ale na woluminie Preboot brakuje pasujących manifestów Secure Boot',
      'Stare wartości NVRAM po wcześniejszej konfiguracji',
      'Podczas instalacji ustawiono ApECID',
    ],
    fixes: [
      'Ustaw Misc → Security → SecureBootModel na Disabled; dla macOS 14.4 i nowszych krok Przegląd powinien już pokazywać Disabled, a po zmianie wersji zbuduj EFI ponownie',
      'Zresetuj NVRAM z menu OpenCore i spróbuj ponownie',
      'Zostaw ApECID równe 0, dopóki macOS nie będzie zainstalowany i zaktualizowany',
    ],
  },
  'memory-allocation': {
    title: 'Błędy przydziału pamięci (OCABC)',
    symptoms: [
      '„OCABC: Memory pool allocation failure - Not Found”',
      '„Couldn\'t allocate runtime area” lub „Error allocating 0x… pages”',
      '„OCABC: Only N/256 slide values are usable!”',
    ],
    causes: [
      'Firmware zostawia za mało ciągłej pamięci dla jądra macOS',
      'Ustawienia Booter nie pasują do płyty (ProvideCustomSlide, AvoidRuntimeDefrag, SetupVirtualMap)',
      'Włączony CSM albo ustawienia Above 4G / Resizable BAR, z którymi firmware sobie nie radzi',
    ],
    fixes: [
      'Zostaw włączone ProvideCustomSlide i AvoidRuntimeDefrag (Booter → Quirks)',
      'Wyłącz CSM i wczytaj zoptymalizowane ustawienia domyślne BIOS, a potem przejdź listę od nowa',
      'Włącz Above 4G Decoding; jeśli działa Resizable BAR, wyłącz go w BIOS-ie albo ustaw ResizeAppleGpuBars na 0',
      'Zaktualizuj BIOS albo wróć do starszej wersji; niektóre mają pofragmentowaną mapę pamięci',
    ],
    advanced: ['W ostateczności oblicz działającą wartość slide z mapy pamięci OpenCore i dodaj slide=N do boot-args'],
  },
  'cfg-lock': {
    title: 'Wczesny restart lub panic przez CFG Lock',
    symptoms: [
      'Restart lub panic na samym początku uruchamiania',
      'W treści panic pojawia się xcpm, MSR 0xE2 lub AppleIntelCPUPowerManagement',
    ],
    causes: [
      'Firmware blokuje MSR 0xE2 (CFG Lock), a macOS próbuje do niego zapisać',
      'Opcja CFG Lock jest ukryta w BIOS-ie',
    ],
    fixes: [
      'Wyłącz CFG Lock w BIOS-ie (często w ustawieniach procesora lub zasilania)',
      'Jeśli nie da się go wyłączyć, zostaw włączone Kernel → Quirks → AppleXcpmCfgLock (Haswell i nowsze) lub AppleCpuPmCfgLock (Ivy Bridge i starsze)',
      'Narzędziem ControlMsrE2 z OpenCore sprawdź, czy CFG Lock jest naprawdę wyłączony',
    ],
  },
  'kernel-panic': {
    title: 'Kernel panic podczas uruchamiania',
    symptoms: [
      'Ekran wypełnia tekst o „panic” i komputer się restartuje',
      'Log panic wymienia w backtrace nazwę kexta',
    ],
    causes: [
      'Kext nie pasuje do wersji macOS lub sprzętu',
      'Na AMD brakuje łatek AMD_Vanilla lub liczba rdzeni jest zła',
      'Hybrydowy procesor Intel (12. generacja i nowsze) bez podmiany identyfikatora CPU',
      'Zła platforma procesora lub model SMBIOS w profilu',
    ],
    fixes: [
      'Uruchom z -v keepsyms=1 debug=0x100, aby panic został na ekranie, i zapisz nazwę kexta z backtrace',
      'Sprawdź platformę i liczbę rdzeni w kroku Sprzęt, a potem zbuduj EFI ponownie',
      'Usuwaj opcjonalne kexty po jednym, aż znajdziesz winny',
      'Zbuduj EFI z przetestowanymi wydaniami (wyłącz „Używaj najnowszych wydań”)',
    ],
    advanced: [
      'Procesory hybrydowe: Kernel → Quirks → ProvideCurrentCpuInfo musi być włączone, a Kernel → Emulate musi podawać obsługiwany procesor',
    ],
  },
  'alder-lake': {
    title: 'Alder Lake / Raptor Lake: rdzenie E i procesory hybrydowe',
    symptoms: [
      'Panic lub zawieszenie na procesorach Intel 12., 13. lub 14. generacji',
      'Widać tylko część rdzeni albo system działa bardzo wolno',
      'Brak akceleracji na zintegrowanej grafice UHD 7xx',
    ],
    causes: [
      'macOS nie obsługuje natywnie procesorów z rdzeniami P i E',
      'Grafika UHD 730/770 nie ma sterownika w macOS',
    ],
    fixes: [
      'EFI musi podmieniać identyfikator procesora (Kernel → Emulate Cpuid1Data/Cpuid1Mask) i mieć włączone ProvideCurrentCpuInfo',
      'Dodaj CPUTopologyRebuild.kext, aby lepiej wykorzystać rdzenie E, albo wyłącz je w BIOS-ie, jeśli płyta na to pozwala',
      'Użyj obsługiwanej karty AMD (na przykład RX 580 lub RX 6600); zintegrowana grafika nie zadziała',
    ],
  },
  'amd-cpur': {
    title: 'Płyty AMD B550 / A520: SSDT-CPUR',
    symptoms: [
      'Zawieszenie lub panic na początku uruchamiania na płytach B550 lub A520',
      'System przestał się uruchamiać po aktualizacji BIOS na płycie B550/A520',
    ],
    causes: ['Te płyty zgłaszają rdzenie procesora jako urządzenia ACPI0007, których macOS nie rozpoznaje bez SSDT-CPUR'],
    fixes: [
      'Sprawdź, czy SSDT-CPUR.aml jest na liście w kroku Przegląd i jest włączony w ACPI → Add',
      'Jeśli go brakuje, sprawdź chipset w kroku Sprzęt i zbuduj EFI ponownie',
      'Zostaw łatki AMD_Vanilla z właściwą liczbą rdzeni',
    ],
  },
  'recovery-server': {
    title: '„The recovery server could not be contacted”',
    symptoms: [
      'Instalator zatrzymuje się na „The recovery server could not be contacted”',
      '„This copy of the Install macOS application is damaged”',
      'Pobieranie macOS przerywa się w trakcie',
    ],
    causes: [
      'Zegar w Recovery jest źle ustawiony, więc certyfikaty Apple wyglądają na nieważne',
      'W Recovery nie działa karta sieciowa (Intel Wi-Fi z itlwm tam nie działa; brak kexta Ethernet)',
      'Serwery Apple chwilowo odrzucają żądania',
    ],
    fixes: [
      'Otwórz Terminal z menu Narzędzia i sprawdź czas poleceniem „date”; ustaw go przez date MMDDhhmmYYYY, na przykład „date 100512302026”',
      'Użyj sieci przewodowej i sprawdź, czy kext Ethernet jest w EFI (krok Przegląd)',
      'Spróbuj później lub w innej sieci',
    ],
  },
  tahoe: {
    title: 'macOS 26 Tahoe: znane ograniczenia',
    symptoms: [
      'Brak dźwięku analogowego (głośniki, gniazdo słuchawek)',
      'Brak menu Wi-Fi z kartą Intel',
      'Bluetooth Intel przestaje działać',
      'Adapter Wi-Fi lub Bluetooth na USB przestał działać',
      'Woluminu FileVault nie da się odblokować przy starcie',
    ],
    causes: [
      'Apple usunęło AppleHDA.kext z macOS 26, więc sam AppleALC nie uruchomi dźwięku z płyty',
      'AirportItlwm nie ma oficjalnej kompilacji dla macOS 15 ani 26; działa tylko itlwm z HeliPort',
      'IntelBluetoothFirmware 2.4.0 powstał przed Sequoia i Tahoe',
      'Usunięto IOUSBFamily.kext, przez co nie działa wiele adapterów USB',
      'Sterownik APFS z Tahoe nie odblokowuje woluminów FileVault na systemach z OpenCore',
    ],
    fixes: [
      'Dźwięk: użyj VoodooHDA, karty dźwiękowej USB, dźwięku HDMI/DisplayPort z karty AMD albo przywróć AppleHDA łatką root (znika przy każdej aktualizacji)',
      'Intel Wi-Fi: użyj itlwm z aplikacją HeliPort',
      'Intel Bluetooth: dodaj -ibtcompatbeta do boot-args',
      'FileVault: wczytaj apfs_aligned.efi z macOS 15 i ustaw UEFI → APFS → EnableJumpstart na false albo nie włączaj FileVault',
      'Jeśli zależy Ci na którejś z tych funkcji, zainstaluj macOS 15 Sequoia',
    ],
  },
  'no-wifi': {
    title: 'Wi-Fi nie działa',
    symptoms: ['Brak Wi-Fi w Ustawieniach systemowych', 'Karta nie jest wykrywana', 'Sieci są widoczne, ale nie można się połączyć'],
    causes: [
      'Karty Intel wymagają kextów OpenIntelWireless; macOS nie ma sterownika Intel Wi-Fi',
      'Natywne karty Broadcom (BCM94360, BCM43602, BCM4350) straciły wbudowaną obsługę w macOS 14 Sonoma',
      'Obecne karty Qualcomm/Atheros, Realtek i MediaTek nie mają sterownika w macOS',
    ],
    fixes: [
      'Intel: itlwm z aplikacją HeliPort działa do macOS 26; AirportItlwm (menu systemowe) tylko do macOS 14',
      'Broadcom w macOS 14 i nowszych: łatki root OpenCore Legacy Patcher albo AppleBCMWLANCompanion dla BCM43602/BCM4350 w macOS 15/26 (wymaga VT-d, więc nie na AMD)',
      'Nieobsługiwane karty: użyj sieci przewodowej, obsługiwanego adaptera USB albo wymień kartę; w macOS 14 i nowszych nawet Broadcom wymaga łatek root',
      'W Informacjach o systemie → PCI / USB sprawdź, czy macOS widzi kartę',
    ],
  },
  'no-audio': {
    title: 'Brak dźwięku',
    symptoms: ['Brak urządzeń wyjściowych w ustawieniach dźwięku', 'Urządzenie jest na liście, ale milczy', 'Działa tylko dźwięk HDMI/DisplayPort'],
    causes: [
      'layout-id AppleALC nie pasuje do okablowania płyty',
      'Kodek nie został wykryty lub AppleALC go nie obsługuje',
      'macOS 26 Tahoe nie zawiera AppleHDA, więc dźwięk analogowy z płyty tam nie działa',
      'Dźwięk Intel SST / SoundWire w nowszych laptopach nie jest obsługiwany',
    ],
    fixes: [
      'Sprawdź kodek w kroku Sprzęt, wpisz inną wartość w polu Layout ID i zbuduj EFI ponownie; do szybkich prób użyj alcid=N w boot-args',
      'Upewnij się w kroku Przegląd, że AppleALC.kext i Lilu.kext są włączone',
      'macOS 26: zobacz wpis o Tahoe (VoodooHDA, dźwięk USB lub łatka root)',
      'Uruchom ponownie usługę dźwięku poleceniem „sudo killall coreaudiod”',
    ],
  },
  'no-bluetooth': {
    title: 'Bluetooth nie działa',
    symptoms: ['Brak Bluetooth w Ustawieniach systemowych', 'Urządzenia się parują, ale ciągle rozłączają'],
    causes: [
      'W macOS 12 i nowszych Bluetooth Intel wymaga IntelBluetoothFirmware razem z IntelBTPatcher',
      'Bluetooth Broadcom wymaga BrcmPatchRAM3 z BrcmFirmwareData',
      'W macOS 12 i nowszych potrzebny jest BlueToolFixup',
      'W mapie USB brakuje wewnętrznego portu modułu Bluetooth',
    ],
    fixes: [
      'Intel: IntelBluetoothFirmware + IntelBTPatcher + BlueToolFixup; w macOS 15 i 26 dodaj -ibtcompatbeta do boot-args',
      'Broadcom: BrcmPatchRAM3 + BrcmFirmwareData + BlueToolFixup',
      'Uwzględnij w mapie USB wewnętrzny port Bluetooth',
      'Adaptery USB: większość z układami CSR i Realtek nie działa; te z Broadcom BCM20702 działają z BrcmPatchRAM',
    ],
  },
  usb: {
    title: 'Porty USB nie działają lub działają niestabilnie',
    symptoms: [
      'Część portów nie działa',
      'Urządzenia USB 3 pracują z szybkością USB 2',
      'Urządzenia losowo się rozłączają',
      'Klawiatura lub mysz przestają działać podczas uruchamiania',
    ],
    causes: [
      'macOS obsługuje najwyżej 15 portów na kontroler, a nie przygotowano mapy portów',
      'Kontrolery bez natywnej obsługi wymagają XHCI-unsupported.kext (na przykład H310, B360, H370, X79, X99, X299 i część płyt ASRock)',
      'W BIOS-ie wyłączony jest XHCI hand-off',
    ],
    fixes: [
      'Zmapuj porty: USBToolBox w Windows działa jeszcze przed instalacją i tworzy UTBMap.kext',
      'Używaj XhciPortLimit tylko do czasu przygotowania mapy (dla macOS 26 poprawiono go w OpenCore 1.0.7)',
      'Włącz XHCI hand-off w BIOS-ie',
      'USBInjectAll jest przestarzały dla nowych chipsetów; usuń go, gdy masz mapę',
    ],
    advanced: [
      'Zostaw wewnętrzny port Bluetooth i porty, których naprawdę używasz; resztę pomiń, aby zmieścić się w 15',
      'macOS 26: mapy USBToolBox (UTBMap.kext) działają bez zmian z USBToolBox.kext 1.2.0 lub nowszym; natywny USBMap.kext wymaga starych i nowych kluczy portów',
    ],
  },
  storage: {
    title: 'Problemy z NVMe i dyskami',
    symptoms: ['Instalator nie widzi dysku', 'Kernel panic z nazwą IONVMeFamily', 'Losowe zawieszenia lub bardzo wolny dysk'],
    causes: [
      'Niezgodne kontrolery: Samsung PM981/PM991 i Micron 2200S (oraz dyski na nich oparte)',
      'Dyski Intel 600p są zawodne; Optane Memory i hybrydowe H10/H20 nie są obsługiwane',
      'Kontroler SATA działa w trybie RAID / Intel RST / VMD',
    ],
    fixes: [
      'Jeśli masz PM981, PM991 lub 2200S, zainstaluj macOS na innym dysku; NVMeFix nie czyni ich bezpiecznymi',
      'NVMeFix.kext poprawia zarządzanie energią na obsługiwanych dyskach',
      'Ustaw w BIOS-ie tryb SATA na AHCI i wyłącz Intel VMD',
      'Wyjmij dyski Optane albo wyłącz akcelerację Optane',
    ],
  },
  iservices: {
    title: 'Nie działa logowanie do iMessage, FaceTime lub App Store',
    symptoms: ['Wiadomości lub FaceTime zgłaszają, że nie mogą się zalogować', 'Pobieranie z App Store kończy się błędem'],
    causes: [
      'Brakuje numeru seryjnego, MLB lub ROM, są zduplikowane albo używa ich prawdziwy Mac',
      'Wbudowany port Ethernet nie jest interfejsem en0',
      'Apple oznaczyło konto Apple lub numer seryjny',
    ],
    fixes: [
      'Używaj numerów wygenerowanych dla tego EFI i zachowuj je przy ponownej budowie (opcja „Zachowaj numery seryjne”)',
      'Sprawdź numer seryjny na stronie gwarancji Apple: powinien zostać uznany za nieprawidłowy',
      'Ustaw wbudowany Ethernet jako en0: usuń wszystkie interfejsy w Ustawieniach systemowych → Sieć, skasuj /Library/Preferences/SystemConfiguration/NetworkInterfaces.plist i uruchom komputer ponownie',
      'Wyloguj się ze wszystkich usług Apple, zresetuj NVRAM, a potem zaloguj się najpierw do iCloud',
    ],
    advanced: ['Błąd z „customer code” trzeba wyjaśnić z pomocą techniczną Apple'],
  },
  'cpu-power': {
    title: 'Zarządzanie energią procesora',
    symptoms: ['Procesor stale pracuje z pełną częstotliwością', 'Bateria laptopa szybko się rozładowuje', 'Wysokie temperatury w spoczynku'],
    causes: [
      'Model SMBIOS nie pasuje do generacji procesora',
      'Brak SSDT-PLUG w macOS 12.2 i starszych (od Haswell do Comet Lake)',
      'Wektory częstotliwości nie są dostrojone do tego komputera',
    ],
    fixes: [
      'Upewnij się w kroku Przegląd, że model SMBIOS pasuje do procesora',
      'Dostrój zarządzanie za pomocą CPUFriend i CPUFriendDataProvider utworzonego w CPUFriendFriend',
      'Sprawdź częstotliwości poleceniem „sudo powermetrics --samplers cpu_power” lub w Hackintool; Intel Power Gadget nie jest już rozwijany',
      'AMD: zarządzanie energią działa natywnie z łatkami AMD_Vanilla; AMDRyzenCPUPowerManagement to opcjonalny, nierozwijany kext do monitorowania',
    ],
  },
} satisfies Record<string, TroubleText>;
