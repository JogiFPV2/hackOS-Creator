import type { BuildPlan, BuildResult } from '../bridge/types';
import type { Localized } from '../i18n/lang';

export interface GuideStep {
  id: 'boot' | 'boot-offline' | 'boot-internal' | 'boot-internal-offline' | 'boot-order' | 'copy-efi' | 'usb-map' | 'tahoe-audio' | 'root-patch' | 'nvidia-metal' | 'intel-xe' | 'rembrandt' | 'intel-wifi' | 'simple-mtk' | 'iservices' | 'backup';
  title: string;
  body: string;
  /** Text between backticks is a command to type. */
  steps: string[];
  link?: string;
}

export interface GuideContext {
  externalGraphics?: BuildPlan['externalGraphics'];
  hasUsbMap?: boolean;
  /** The USB drive holds the full installer. */
  offline?: boolean;
  /** An internal disk holds the EFI and Recovery partitions. */
  internal?: boolean;
  needsRootPatch: boolean;
  tahoe: boolean;
  intelWifi: boolean;
  simpleMtk: boolean;
  /** The profile has an onboard (analog) audio codec. */
  analogAudio: boolean;
}

export function buildGuideContext(result: BuildResult | null): GuideContext {
  const installed = (name: string) => result?.kexts.some((k) =>
    k.name === name && k.enabled && k.status !== 'skipped' && k.status !== 'failed',
  ) ?? false;
  // The planner sets CSR_ALLOW_UNAUTHENTICATED_ROOT when preparing a sealed-volume patch.
  const patchedVolume = ((result?.plan.csrActiveConfig ?? 0) & 0x800) !== 0;
  return {
    externalGraphics: result?.plan.externalGraphics,
    hasUsbMap: installed('UTBMap.kext'),
    needsRootPatch: patchedVolume,
    tahoe: result?.target === '26',
    intelWifi: installed('itlwm.kext'),
    simpleMtk: installed('SimpleMtkWlan.kext'),
    analogAudio: installed('AppleALC.kext') || Boolean(result?.plan.postInstall.some(
      (step) => step.component === 'audio' || step.component === 'voodoohda',
    )),
  };
}

const EN: GuideStep[] = [
  {
    id: 'boot',
    title: 'Install macOS from the USB drive',
    body: 'Boot the target PC from the USB drive and install macOS. The first boot after each install phase takes a while.',
    steps: [
      'Open the firmware boot menu (often F8, F11 or F12) and pick the USB drive (UEFI entry).',
      'In the OpenCore picker choose the recovery entry ("macOS Base System" or similar).',
      'In Disk Utility choose View → Show All Devices and erase only the disk you want macOS on (APFS, GUID partition map). Everything on that disk is deleted, so use a separate disk if you keep Windows or Linux.',
      'Run "Reinstall macOS". The installer downloads macOS from Apple, so a working (preferably wired) network connection is needed.',
      'Keep choosing the macOS installer / the disk name in the picker until the first macOS setup screen appears.',
      'Installing on the same disk as Windows needs an EFI partition of at least 200 MB as the first partition; Windows often creates only 100 MB. A separate disk avoids this.',
    ],
    link: 'https://dortania.github.io/OpenCore-Install-Guide/installation/installation-process.html',
  },
  {
    id: 'boot-offline',
    title: "Install macOS from the USB drive without internet",
    body: "Boot the target PC from the USB drive and start the full installer from the Terminal. It needs no network.",
    steps: [
      "Open the firmware boot menu (often F8, F11 or F12) and pick the USB drive (UEFI entry).",
      "In the OpenCore picker choose the recovery entry (\"macOS Base System\" or similar).",
      "In Disk Utility choose View → Show All Devices and erase only the disk you want macOS on (APFS, GUID partition map). Everything on that disk is deleted, so use a separate disk if you keep Windows or Linux. Then quit Disk Utility.",
      "Open Utilities → Terminal and type: `bash /Volumes/HACKOS/install.sh`",
      "If the file is not found, the USB partition is not mounted (usual since macOS 14). Type these two lines, then repeat the command above: `mkdir /Volumes/HACKOS` and `for d in /dev/disk*s[23]; do mount_exfat $d /Volumes/HACKOS && break; done`",
      "Type the number of the volume for macOS. The script unpacks the installer and opens it; keep the Terminal window open.",
      "Keep choosing the macOS installer / the disk name in the picker until the first macOS setup screen appears. Leave the USB drive plugged in until then.",
    ],
    link: 'https://github.com/corpnewt/UnPlugged',
  },
  {
    id: 'boot-internal',
    title: "Install macOS from the internal disk",
    body: "The disk now has an EFI and a RECOVERY partition. The rest is free, and macOS goes there.",
    steps: [
      "Open the firmware boot menu (often F8, F11 or F12) and pick the disk you prepared (UEFI entry).",
      "In the OpenCore picker choose the recovery entry (“macOS Base System” or similar).",
      "Open Utilities → Terminal and find the disk by its size and the partition named RECOVERY: `diskutil list`",
      "Create the macOS partition in the free space. Replace disk0s3 with the identifier of the RECOVERY partition: `diskutil addPartition disk0s3 APFS macOS 0`",
      "Do not erase the whole disk in Disk Utility: that would delete the EFI and RECOVERY partitions you are starting from.",
      "Quit Terminal and run “Reinstall macOS” on the volume “macOS”. The installer downloads macOS from Apple, so a working (preferably wired) network connection is needed.",
      "Keep choosing the macOS installer / the disk name in the picker until the first macOS setup screen appears.",
    ],
    link: 'https://dortania.github.io/OpenCore-Install-Guide/installation/installation-process.html',
  },
  {
    id: 'boot-internal-offline',
    title: "Install macOS from the internal disk without internet",
    body: "The disk now has the partitions EFI, RECOVERY and HACKOS (the full installer). The rest is free, and macOS goes there. No network is needed.",
    steps: [
      "Open the firmware boot menu (often F8, F11 or F12) and pick the disk you prepared (UEFI entry).",
      "In the OpenCore picker choose the recovery entry (“macOS Base System” or similar).",
      "Open Utilities → Terminal and find the disk by its size and the partitions RECOVERY and HACKOS: `diskutil list`",
      "Create the macOS partition in the free space. Replace disk0s4 with the identifier of the HACKOS partition: `diskutil addPartition disk0s4 APFS macOS 0`",
      "Do not erase the whole disk in Disk Utility: that would delete the partitions you are starting from.",
      "Start the script: `bash /Volumes/HACKOS/install.sh`",
      "If the file is not found, mount the partition first (disk0s4 is HACKOS again), then repeat the command above: `mkdir /Volumes/HACKOS` and `mount_exfat /dev/disk0s4 /Volumes/HACKOS`",
      "Type the number of the volume “macOS”. The script unpacks the installer and opens it; keep the Terminal window open.",
      "Keep choosing the macOS installer / the disk name in the picker until the first macOS setup screen appears.",
    ],
    link: 'https://github.com/corpnewt/UnPlugged',
  },
  {
    id: 'boot-order',
    title: "Start OpenCore first",
    body: "The EFI is on the macOS disk already, so nothing has to be copied.",
    steps: [
      "In the BIOS, put the macOS disk first in the boot order. Windows and Linux on other disks stay available in the OpenCore picker or the boot menu.",
      "If Windows keeps putting its boot manager first, set Misc → Boot → LauncherOption to Full in config.plist.",
      "Keep the RECOVERY partition: macOS Recovery starts from it when the system does not.",
    ],
    link: 'https://dortania.github.io/OpenCore-Post-Install/universal/oc2hdd.html',
  },
  {
    id: 'copy-efi',
    title: 'Copy the EFI to the internal disk',
    body: 'Until you do this the machine can only start macOS with the USB drive plugged in.',
    steps: [
      'In macOS, run "diskutil list" in Terminal and find the EFI partition of the macOS disk (for example disk0s1).',
      'Mount it with "sudo diskutil mount disk0s1". The USB drive written by this app shows up in Finder on its own.',
      'Copy the whole EFI folder from the USB drive (or the copy you exported from this app) to the internal EFI partition.',
      'Remove the USB drive, reboot and make sure the internal disk starts OpenCore. Set it as the first boot option in the firmware.',
      'If Windows keeps putting its boot manager first, set Misc → Boot → LauncherOption to Full in config.plist.',
    ],
    link: 'https://dortania.github.io/OpenCore-Post-Install/universal/oc2hdd.html',
  },
  {
    id: 'usb-map',
    title: 'Map your USB ports',
    body: 'macOS supports at most 15 ports per USB controller. A port map makes every port, including the internal Bluetooth one, work reliably.',
    steps: [
      'On Windows, before installing (easiest): use “Map ports” on the EFI build page and build the EFI again; the map is then already in it. The steps below are for a map made with the USBToolBox tool.',
      'Copy UTBMap.kext into EFI/OC/Kexts next to USBToolBox.kext, remove UTBDefault.kext if it is there, and update config.plist (ProperTree OC Snapshot).',
      'Remove USBInjectAll.kext if present and turn the XhciPortLimit quirk off.',
      'macOS 26 Tahoe: UTBMap.kext works as it is with USBToolBox.kext 1.2.0 or newer. A native USBMap.kext (without USBToolBox) needs both the old (port / UsbConnector) and the new (usb-port-number / usb-port-type) keys.',
    ],
    link: 'https://github.com/USBToolBox/tool',
  },
  {
    id: 'tahoe-audio',
    title: 'Onboard audio on macOS 26 Tahoe',
    body: 'macOS 26 no longer includes AppleHDA, so the speakers and the headphone jack do not work with AppleALC alone.',
    steps: [
      'HDMI/DisplayPort audio from an AMD graphics card and USB audio devices work without changes.',
      'VoodooHDA can drive the onboard codec (lower quality than AppleALC); it needs SIP partially disabled.',
      'AppleHDA can be restored with a root patch, but it has to be applied again after every macOS update.',
      'If onboard audio matters to you, macOS 15 Sequoia keeps working with AppleALC.',
    ],
    link: 'https://dortania.github.io/OpenCore-Install-Guide/extras/tahoe.html',
  },
  {
    id: 'root-patch',
    title: 'Apply root patches for the missing drivers',
    body: 'The macOS version you chose no longer ships some drivers this machine needs (graphics, Wi-Fi or audio). They have to be patched back in after installing.',
    steps: [
      'Finish the installation and the first boot without the affected device (expect no acceleration, Wi-Fi or audio until patched).',
      'Use OpenCore Legacy Patcher\'s post-install root patching for the affected component.',
      'Root patching changes SIP (csr-active-config) and SecureBootModel; it has to be applied again after every macOS update.',
    ],
    link: 'https://dortania.github.io/OpenCore-Legacy-Patcher/',
  },
  {
    id: 'nvidia-metal',
    title: 'Enable NVIDIA Metal after installation',
    body: 'Recovery and the first macOS desktop use the firmware display, without acceleration. The driver runs from the installed macOS and needs other OpenCore settings than the installer.',
    steps: [
      'Keep the USB installer unchanged as a fallback. Check your card and macOS version (15.5 or newer, or 26) in the driver documentation.',
      'Recommended: run the 1401 app from the driver’s releases page in macOS. It installs the driver and changes the OpenCore configuration itself.',
      'By hand: copy the EFI to the internal disk and install the driver with install.sh. Then, in the internal EFI, rename EFI/OC/config.plist to config-installer.plist and config-nvidia.plist to config.plist.',
      'Restart and check Metal under Graphics/Displays in System Information. If there is no picture, start from the USB drive.',
    ],
    link: 'https://github.com/nullmoth/nvidia-macos-driver',
  },
  {
    id: 'rembrandt',
    title: 'Set up Radeon 660M or 680M graphics',
    body: 'The installer uses the firmware display. The prepared RembrandtGPU entry is disabled until the matching framebuffer is installed.',
    steps: [
      'Keep the USB as a fallback. Select the integrated GPU for the internal panel in firmware.',
      'Export the graphics package. Follow README-INSTALL.md for RBAMDFramebuffer in /Library/Extensions and the auxiliary kernel collection.',
      'Enable RembrandtGPU after Lilu in your internal EFI. After restarting, check Metal, panel brightness and wake.',
    ],
    link: 'https://github.com/FranciumOS-org/Radeonized/releases/tag/v0.1.1',
  },
  {
    id: 'intel-xe',
    title: 'Set up the Intel Xe graphics driver',
    body: 'The Xe-LP driver and its graphics package must match the installed macOS build.',
    steps: [
      'Save a copy of the bootable EFI. Check the supported macOS point release and your panel connection in the driver instructions.',
      'Follow the WhateverXe setup for the installed system. After restarting, check Metal, the internal panel, brightness and external outputs.',
    ],
    link: 'https://github.com/b00t0x/WhateverXe',
  },
  {
    id: 'simple-mtk',
    title: 'Connect MediaTek Wi-Fi with SimpleMTK',
    body: 'This EFI uses SimpleMtkWlan for the MediaTek card on Ventura or Sonoma.',
    steps: [
      'Keep Ethernet connected. Follow the client’s Xcode build instructions to get SimpleMTK.',
      'Open the client in the installed macOS, scan for networks and select your network.',
    ],
    link: 'https://github.com/laobamac/SimpleMTKClient',
  },
  {
    id: 'intel-wifi',
    title: 'Intel Wi-Fi',
    body: 'Intel Wi-Fi uses the OpenIntelWireless kexts. With itlwm you join networks through the HeliPort app instead of the menu bar.',
    steps: [
      'Install the HeliPort app and add it to the login items.',
      'itlwm does not work in macOS Recovery; use Ethernet for the installation.',
      'On macOS 15 and 26 the native Wi-Fi menu (AirportItlwm) is not available without extra root patching.',
    ],
    link: 'https://openintelwireless.github.io/',
  },
  {
    id: 'iservices',
    title: 'iMessage, FaceTime and the App Store',
    body: 'The generated serial numbers are unique to this EFI. Keep the same EFI (or the "keep serial numbers" option) when you rebuild.',
    steps: [
      'Check the serial on Apple\'s coverage page: it should be reported as not valid.',
      'Make sure the built-in Ethernet port is en0 (System Settings → Network on macOS 13 and newer).',
      'Sign in to iCloud first, then to Messages and FaceTime.',
    ],
    link: 'https://dortania.github.io/OpenCore-Post-Install/universal/iservices.html',
  },
  {
    id: 'backup',
    title: 'Keep a working copy',
    body: 'Keep the USB drive (or the exported EFI) as a known-good fallback before you experiment with kexts or updates.',
    steps: [
      'Before changing kexts or updating OpenCore, copy the working EFI folder somewhere safe.',
      'Update OpenCore and kexts together; the config.plist must match the OpenCore version.',
    ],
  },
];

const PL: GuideStep[] = [
  {
    id: 'boot',
    title: 'Zainstaluj macOS z pendrive’a',
    body: 'Uruchom docelowy PC z pendrive’a i zainstaluj macOS. Pierwsze uruchomienie po każdym etapie instalacji trwa dłużej.',
    steps: [
      'Otwórz menu startowe firmware’u (często F8, F11 lub F12) i wybierz pendrive (wpis UEFI).',
      'W menu OpenCore wybierz wpis Recovery („macOS Base System” lub podobny).',
      'W Narzędziu dyskowym wybierz Widok → Pokaż wszystkie urządzenia i wymaż tylko dysk przeznaczony na macOS (APFS, mapa partycji GUID). Wszystko na tym dysku zostanie usunięte, więc użyj osobnego dysku, jeśli chcesz zachować Windows lub Linuksa.',
      'Uruchom „Zainstaluj ponownie macOS”. Instalator pobiera system z serwerów Apple, więc potrzebne jest działające połączenie, najlepiej przewodowe.',
      'Wybieraj w menu instalator macOS lub nazwę dysku, aż pojawi się pierwszy ekran konfiguracji macOS.',
      'Instalacja na tym samym dysku co Windows wymaga partycji EFI o wielkości co najmniej 200 MB jako pierwszej; Windows często tworzy tylko 100 MB. Osobny dysk rozwiązuje ten problem.',
    ],
    link: 'https://dortania.github.io/OpenCore-Install-Guide/installation/installation-process.html',
  },
  {
    id: 'boot-offline',
    title: "Zainstaluj macOS z pendrive’a bez internetu",
    body: "Uruchom docelowy PC z pendrive’a i włącz pełny instalator z Terminala. Sieć nie jest potrzebna.",
    steps: [
      "Otwórz menu startowe firmware’u (często F8, F11 lub F12) i wybierz pendrive (wpis UEFI).",
      "W menu OpenCore wybierz wpis Recovery („macOS Base System” lub podobny).",
      "W Narzędziu dyskowym wybierz Widok → Pokaż wszystkie urządzenia i wymaż tylko dysk przeznaczony na macOS (APFS, mapa partycji GUID). Wszystko na tym dysku zostanie usunięte, więc użyj osobnego dysku, jeśli chcesz zachować Windows lub Linuksa. Potem zamknij Narzędzie dyskowe.",
      "Otwórz Narzędzia → Terminal i wpisz: `bash /Volumes/HACKOS/install.sh`",
      "Jeśli pliku nie znaleziono, partycja pendrive’a nie jest zamontowana (normalne od macOS 14). Wpisz te dwie linie i powtórz polecenie powyżej: `mkdir /Volumes/HACKOS` oraz `for d in /dev/disk*s[23]; do mount_exfat $d /Volumes/HACKOS && break; done`",
      "Wpisz numer woluminu dla macOS. Skrypt rozpakuje instalator i go otworzy; nie zamykaj okna Terminala.",
      "Wybieraj w menu instalator macOS lub nazwę dysku, aż pojawi się pierwszy ekran konfiguracji macOS. Do tego czasu nie wyjmuj pendrive’a.",
    ],
    link: 'https://github.com/corpnewt/UnPlugged',
  },
  {
    id: 'boot-internal',
    title: "Zainstaluj macOS z dysku wewnętrznego",
    body: "Na dysku są teraz partycje EFI i RECOVERY. Reszta jest wolna i tam trafi macOS.",
    steps: [
      "Otwórz menu startowe firmware’u (często F8, F11 lub F12) i wybierz przygotowany dysk (wpis UEFI).",
      "W menu OpenCore wybierz wpis Recovery („macOS Base System” lub podobny).",
      "Otwórz Narzędzia → Terminal i znajdź dysk po pojemności i partycji o nazwie RECOVERY: `diskutil list`",
      "Utwórz partycję macOS w wolnym miejscu. Zamiast disk0s3 wpisz identyfikator partycji RECOVERY: `diskutil addPartition disk0s3 APFS macOS 0`",
      "Nie wymazuj całego dysku w Narzędziu dyskowym: zniknęłyby partycje EFI i RECOVERY, z których właśnie startujesz.",
      "Zamknij Terminal i uruchom „Zainstaluj ponownie macOS” na woluminie „macOS”. Instalator pobiera system z serwerów Apple, więc potrzebne jest działające połączenie, najlepiej przewodowe.",
      "Wybieraj w menu instalator macOS lub nazwę dysku, aż pojawi się pierwszy ekran konfiguracji macOS.",
    ],
    link: 'https://dortania.github.io/OpenCore-Install-Guide/installation/installation-process.html',
  },
  {
    id: 'boot-internal-offline',
    title: "Zainstaluj macOS z dysku wewnętrznego bez internetu",
    body: "Na dysku są teraz partycje EFI, RECOVERY i HACKOS (pełny instalator). Reszta jest wolna i tam trafi macOS. Sieć nie jest potrzebna.",
    steps: [
      "Otwórz menu startowe firmware’u (często F8, F11 lub F12) i wybierz przygotowany dysk (wpis UEFI).",
      "W menu OpenCore wybierz wpis Recovery („macOS Base System” lub podobny).",
      "Otwórz Narzędzia → Terminal i znajdź dysk po pojemności oraz partycjach RECOVERY i HACKOS: `diskutil list`",
      "Utwórz partycję macOS w wolnym miejscu. Zamiast disk0s4 wpisz identyfikator partycji HACKOS: `diskutil addPartition disk0s4 APFS macOS 0`",
      "Nie wymazuj całego dysku w Narzędziu dyskowym: zniknęłyby partycje, z których właśnie startujesz.",
      "Uruchom skrypt: `bash /Volumes/HACKOS/install.sh`",
      "Jeśli pliku nie znaleziono, najpierw zamontuj partycję (disk0s4 to znowu HACKOS), a potem powtórz polecenie powyżej: `mkdir /Volumes/HACKOS` oraz `mount_exfat /dev/disk0s4 /Volumes/HACKOS`",
      "Wpisz numer woluminu „macOS”. Skrypt rozpakuje instalator i go otworzy; nie zamykaj okna Terminala.",
      "Wybieraj w menu instalator macOS lub nazwę dysku, aż pojawi się pierwszy ekran konfiguracji macOS.",
    ],
    link: 'https://github.com/corpnewt/UnPlugged',
  },
  {
    id: 'boot-order',
    title: "Ustaw OpenCore jako pierwszy",
    body: "EFI jest już na dysku z macOS, więc nie trzeba nic kopiować.",
    steps: [
      "W BIOS-ie ustaw dysk z macOS jako pierwszy w kolejności rozruchu. Windows i Linux na innych dyskach nadal będą dostępne w menu OpenCore albo w menu startowym.",
      "Jeśli Windows ciągle ustawia swój program rozruchowy jako pierwszy, zmień w config.plist Misc → Boot → LauncherOption na Full.",
      "Zostaw partycję RECOVERY: uruchomisz z niej Recovery, gdy system nie wystartuje.",
    ],
    link: 'https://dortania.github.io/OpenCore-Post-Install/universal/oc2hdd.html',
  },
  {
    id: 'copy-efi',
    title: 'Skopiuj EFI na dysk wewnętrzny',
    body: 'Dopóki tego nie zrobisz, macOS uruchomi się tylko z podłączonym pendrive’em.',
    steps: [
      'W macOS uruchom w Terminalu „diskutil list” i znajdź partycję EFI dysku z macOS (na przykład disk0s1).',
      'Zamontuj ją poleceniem „sudo diskutil mount disk0s1”. Pendrive zapisany przez tę aplikację sam pojawi się w Finderze.',
      'Skopiuj cały folder EFI z pendrive’a (albo kopię wyeksportowaną z tej aplikacji) na wewnętrzną partycję EFI.',
      'Odłącz pendrive, uruchom komputer ponownie i sprawdź, czy OpenCore startuje z dysku wewnętrznego. Ustaw go w firmware jako pierwszy w kolejności.',
      'Jeśli Windows ciągle ustawia swój program rozruchowy jako pierwszy, zmień w config.plist Misc → Boot → LauncherOption na Full.',
    ],
    link: 'https://dortania.github.io/OpenCore-Post-Install/universal/oc2hdd.html',
  },
  {
    id: 'usb-map',
    title: 'Zmapuj porty USB',
    body: 'macOS obsługuje najwyżej 15 portów na kontroler USB. Dzięki mapie portów każdy z nich, także wewnętrzny port Bluetooth, działa stabilnie.',
    steps: [
      'W Windows, przed instalacją (najłatwiej): użyj „Mapuj porty” na stronie budowania EFI i zbuduj EFI ponownie, wtedy mapa od razu w nim będzie. Kolejne kroki dotyczą mapy zrobionej narzędziem USBToolBox.',
      'Skopiuj UTBMap.kext do EFI/OC/Kexts obok USBToolBox.kext, usuń UTBDefault.kext, jeśli tam jest, i zaktualizuj config.plist (OC Snapshot w ProperTree).',
      'Usuń USBInjectAll.kext, jeśli jest, i wyłącz XhciPortLimit.',
      'macOS 26 Tahoe: UTBMap.kext działa bez zmian z USBToolBox.kext 1.2.0 lub nowszym. Natywny USBMap.kext (bez USBToolBox) wymaga starych (port / UsbConnector) i nowych (usb-port-number / usb-port-type) kluczy.',
    ],
    link: 'https://github.com/USBToolBox/tool',
  },
  {
    id: 'tahoe-audio',
    title: 'Dźwięk z płyty głównej w macOS 26 Tahoe',
    body: 'macOS 26 nie zawiera już AppleHDA, więc głośniki i gniazdo słuchawek nie działają z samym AppleALC.',
    steps: [
      'Dźwięk HDMI/DisplayPort z karty AMD i urządzenia audio USB działają bez zmian.',
      'VoodooHDA może obsłużyć kodek na płycie (gorsza jakość niż AppleALC); wymaga częściowego wyłączenia SIP.',
      'AppleHDA można przywrócić łatką root, ale trzeba ją nakładać po każdej aktualizacji macOS.',
      'Jeśli zależy Ci na dźwięku z płyty, macOS 15 Sequoia nadal działa z AppleALC.',
    ],
    link: 'https://dortania.github.io/OpenCore-Install-Guide/extras/tahoe.html',
  },
  {
    id: 'root-patch',
    title: 'Nałóż łatki root dla brakujących sterowników',
    body: 'Wybrana wersja macOS nie zawiera już części sterowników potrzebnych temu komputerowi (grafika, Wi-Fi lub dźwięk). Trzeba je przywrócić po instalacji.',
    steps: [
      'Dokończ instalację i pierwsze uruchomienie bez tego urządzenia (do czasu nałożenia łatek może nie być akceleracji, Wi-Fi lub dźwięku).',
      'Użyj łatek root z OpenCore Legacy Patcher dla danego podzespołu.',
      'Łatki root zmieniają SIP (csr-active-config) i SecureBootModel; trzeba je nakładać po każdej aktualizacji macOS.',
    ],
    link: 'https://dortania.github.io/OpenCore-Legacy-Patcher/',
  },
  {
    id: 'nvidia-metal',
    title: 'Włącz NVIDIA Metal po instalacji',
    body: 'Recovery i pierwszy pulpit macOS działają na podstawowym obrazie z firmware’u, bez akceleracji. Sterownik działa z zainstalowanego systemu i wymaga innych ustawień OpenCore niż instalator.',
    steps: [
      'Zostaw instalator USB bez zmian jako zapas. Sprawdź w dokumentacji sterownika swoją kartę i wersję macOS (15.5 lub nowsza albo 26).',
      'Zalecany sposób: uruchom w macOS aplikację 1401 ze strony wydań sterownika. Instaluje sterownik i sama zmienia konfigurację OpenCore.',
      'Sposób ręczny: skopiuj EFI na dysk wewnętrzny, zainstaluj sterownik skryptem install.sh, a potem w wewnętrznym EFI zmień nazwę EFI/OC/config.plist na config-installer.plist, a config-nvidia.plist na config.plist.',
      'Uruchom komputer ponownie i sprawdź obsługę Metal w Informacjach o systemie → Grafika/Monitory. Jeśli nie ma obrazu, uruchom komputer z pendrive’a.',
    ],
    link: 'https://github.com/nullmoth/nvidia-macos-driver',
  },
  {
    id: 'rembrandt',
    title: 'Skonfiguruj grafikę Radeon 660M lub 680M',
    body: 'Instalator używa obrazu z firmware’u. Przygotowany wpis RembrandtGPU jest wyłączony, dopóki nie zainstalujesz pasującego framebuffera.',
    steps: [
      'Zostaw pendrive jako zapas. W firmware wybierz zintegrowaną grafikę dla ekranu wewnętrznego.',
      'Wyeksportuj pakiet graficzny. Zgodnie z README-INSTALL.md zainstaluj RBAMDFramebuffer w /Library/Extensions i odśwież pomocniczą kolekcję jądra.',
      'Włącz RembrandtGPU po Lilu w wewnętrznym EFI. Po ponownym uruchomieniu sprawdź Metal, jasność ekranu i wybudzanie.',
    ],
    link: 'https://github.com/FranciumOS-org/Radeonized/releases/tag/v0.1.1',
  },
  {
    id: 'intel-xe',
    title: 'Skonfiguruj sterownik grafiki Intel Xe',
    body: 'Sterownik Xe-LP i jego pakiet graficzny muszą pasować do zainstalowanej kompilacji macOS.',
    steps: [
      'Zapisz kopię działającego EFI. Sprawdź w dokumentacji sterownika obsługiwane wydanie macOS i sposób podłączenia ekranu.',
      'Wykonaj konfigurację WhateverXe dla zainstalowanego systemu. Po ponownym uruchomieniu sprawdź Metal, ekran wewnętrzny, jasność i wyjścia zewnętrzne.',
    ],
    link: 'https://github.com/b00t0x/WhateverXe',
  },
  {
    id: 'simple-mtk',
    title: 'Połącz Wi-Fi MediaTek przez SimpleMTK',
    body: 'To EFI używa SimpleMtkWlan dla karty MediaTek w Ventura lub Sonoma.',
    steps: [
      'Zostaw podłączony Ethernet. Zbuduj SimpleMTK w Xcode zgodnie z instrukcją projektu.',
      'Otwórz aplikację w zainstalowanym macOS, wyszukaj sieci i wybierz swoją.',
    ],
    link: 'https://github.com/laobamac/SimpleMTKClient',
  },
  {
    id: 'intel-wifi',
    title: 'Intel Wi-Fi',
    body: 'Intel Wi-Fi korzysta z kextów OpenIntelWireless. Z itlwm łączysz się z sieciami w aplikacji HeliPort, a nie z paska menu.',
    steps: [
      'Zainstaluj HeliPort i dodaj go do rzeczy otwieranych podczas logowania.',
      'itlwm nie działa w macOS Recovery; do instalacji użyj Ethernetu.',
      'W macOS 15 i 26 systemowe menu Wi-Fi (AirportItlwm) nie działa bez dodatkowych łatek root.',
    ],
    link: 'https://openintelwireless.github.io/',
  },
  {
    id: 'iservices',
    title: 'iMessage, FaceTime i App Store',
    body: 'Wygenerowane numery seryjne są unikalne dla tego EFI. Przy ponownej budowie używaj tego samego EFI albo opcji „Zachowaj numery seryjne”.',
    steps: [
      'Sprawdź numer seryjny na stronie gwarancji Apple: powinien zostać uznany za nieprawidłowy.',
      'Upewnij się, że wbudowany port Ethernet to en0 (Ustawienia systemowe → Sieć w macOS 13 i nowszych).',
      'Zaloguj się najpierw do iCloud, a potem do Wiadomości i FaceTime.',
    ],
    link: 'https://dortania.github.io/OpenCore-Post-Install/universal/iservices.html',
  },
  {
    id: 'backup',
    title: 'Zachowaj działającą kopię',
    body: 'Zostaw pendrive (lub wyeksportowane EFI) jako sprawdzony zapas, zanim zaczniesz eksperymentować z kextami lub aktualizacjami.',
    steps: [
      'Przed zmianą kextów lub aktualizacją OpenCore skopiuj działający folder EFI w bezpieczne miejsce.',
      'Aktualizuj OpenCore i kexty razem; config.plist musi pasować do wersji OpenCore.',
    ],
  },
];

const TR: GuideStep[] = [
  {
    id: 'boot',
    title: "macOS'u USB bellekten kurun",
    body: "Hedef bilgisayarı USB bellekten başlatıp macOS'u kurun. Her kurulum aşamasından sonraki ilk açılış biraz uzun sürer.",
    steps: [
      'Firmware açılış menüsünü açın (genellikle F8, F11 veya F12) ve USB belleği (UEFI girişi) seçin.',
      'OpenCore menüsünde kurtarma girişini seçin ("macOS Base System" veya benzeri).',
      'Disk İzlencesi\'nde Görüntü → Tüm Aygıtları Göster\'i seçin ve yalnızca macOS\'u kuracağınız diski silin (APFS, GUID bölüm şeması). O diskteki her şey silinir; Windows veya Linux\'u koruyacaksanız ayrı bir disk kullanın.',
      '"macOS\'u Yeniden Yükle"yi çalıştırın. Yükleyici macOS\'u Apple\'dan indirir, bu yüzden çalışan (tercihen kablolu) bir ağ bağlantısı gerekir.',
      'İlk macOS kurulum ekranı açılana kadar menüde macOS yükleyicisini / disk adını seçmeye devam edin.',
      "Windows ile aynı diske kurulum için ilk bölüm olarak en az 200 MB'lık bir EFI bölümü gerekir; Windows çoğu zaman yalnızca 100 MB oluşturur. Ayrı bir disk bu sorunu ortadan kaldırır.",
    ],
    link: 'https://dortania.github.io/OpenCore-Install-Guide/installation/installation-process.html',
  },
  {
    id: 'boot-offline',
    title: "macOS'u USB bellekten internetsiz kurun",
    body: "Hedef bilgisayarı USB bellekten başlatın ve tam yükleyiciyi Terminal'den açın. Ağ gerekmez.",
    steps: [
      "Firmware açılış menüsünü açın (genellikle F8, F11 veya F12) ve USB belleği (UEFI girişi) seçin.",
      "OpenCore menüsünde kurtarma girişini seçin (\"macOS Base System\" veya benzeri).",
      "Disk İzlencesi'nde Görüntü → Tüm Aygıtları Göster'i seçin ve yalnızca macOS'u kuracağınız diski silin (APFS, GUID bölüm şeması). O diskteki her şey silinir; Windows veya Linux'u koruyacaksanız ayrı bir disk kullanın. Ardından Disk İzlencesi'ni kapatın.",
      "İzlenceler → Terminal'i açın ve şunu yazın: `bash /Volumes/HACKOS/install.sh`",
      "Dosya bulunamazsa USB bölümü bağlı değildir (macOS 14'ten beri olağan). Şu iki satırı yazın, sonra yukarıdaki komutu yineleyin: `mkdir /Volumes/HACKOS` ve `for d in /dev/disk*s[23]; do mount_exfat $d /Volumes/HACKOS && break; done`",
      "macOS için birimin numarasını yazın. Betik yükleyiciyi açar; Terminal penceresini kapatmayın.",
      "İlk macOS kurulum ekranı açılana kadar menüde macOS yükleyicisini / disk adını seçmeye devam edin. O zamana kadar USB belleği çıkarmayın.",
    ],
    link: 'https://github.com/corpnewt/UnPlugged',
  },
  {
    id: 'boot-internal',
    title: "macOS’u dahili diskten yükleyin",
    body: "Diskte artık bir EFI ve bir RECOVERY bölümü var. Kalan alan boş ve macOS oraya kurulur.",
    steps: [
      "Firmware önyükleme menüsünü açın (genellikle F8, F11 veya F12) ve hazırladığınız diski seçin (UEFI girdisi).",
      "OpenCore menüsünde kurtarma girdisini seçin (“macOS Base System” veya benzeri).",
      "Yardımcı Programlar → Terminal’i açın ve diski boyutundan ve RECOVERY adlı bölümden bulun: `diskutil list`",
      "Boş alanda macOS bölümünü oluşturun. disk0s3 yerine RECOVERY bölümünün tanımlayıcısını yazın: `diskutil addPartition disk0s3 APFS macOS 0`",
      "Disk İzlencesi’nde diskin tamamını silmeyin: başlattığınız EFI ve RECOVERY bölümleri de silinir.",
      "Terminal’i kapatın ve “macOS” biriminde “macOS’u Yeniden Yükle”yi çalıştırın. Yükleyici macOS’u Apple’dan indirir; çalışan (tercihen kablolu) bir ağ bağlantısı gerekir.",
      "İlk macOS kurulum ekranı gelene kadar menüde macOS yükleyicisini / disk adını seçmeye devam edin.",
    ],
    link: 'https://dortania.github.io/OpenCore-Install-Guide/installation/installation-process.html',
  },
  {
    id: 'boot-internal-offline',
    title: "macOS’u dahili diskten internetsiz yükleyin",
    body: "Diskte artık EFI, RECOVERY ve HACKOS (tam yükleyici) bölümleri var. Kalan alan boş ve macOS oraya kurulur. Ağ gerekmez.",
    steps: [
      "Firmware önyükleme menüsünü açın (genellikle F8, F11 veya F12) ve hazırladığınız diski seçin (UEFI girdisi).",
      "OpenCore menüsünde kurtarma girdisini seçin (“macOS Base System” veya benzeri).",
      "Yardımcı Programlar → Terminal’i açın ve diski boyutundan ve RECOVERY ile HACKOS bölümlerinden bulun: `diskutil list`",
      "Boş alanda macOS bölümünü oluşturun. disk0s4 yerine HACKOS bölümünün tanımlayıcısını yazın: `diskutil addPartition disk0s4 APFS macOS 0`",
      "Disk İzlencesi’nde diskin tamamını silmeyin: başlattığınız bölümler de silinir.",
      "Betiği başlatın: `bash /Volumes/HACKOS/install.sh`",
      "Dosya bulunamazsa önce bölümü bağlayın (disk0s4 yine HACKOS’tur), sonra yukarıdaki komutu yineleyin: `mkdir /Volumes/HACKOS` ve `mount_exfat /dev/disk0s4 /Volumes/HACKOS`",
      "“macOS” biriminin numarasını yazın. Betik yükleyiciyi açar; Terminal penceresini kapatmayın.",
      "İlk macOS kurulum ekranı gelene kadar menüde macOS yükleyicisini / disk adını seçmeye devam edin.",
    ],
    link: 'https://github.com/corpnewt/UnPlugged',
  },
  {
    id: 'boot-order',
    title: "Önce OpenCore başlasın",
    body: "EFI zaten macOS diskinde, kopyalanacak bir şey yok.",
    steps: [
      "BIOS’ta macOS diskini önyükleme sırasında birinci yapın. Diğer disklerdeki Windows ve Linux, OpenCore menüsünde veya önyükleme menüsünde kalır.",
      "Windows önyükleme yöneticisini sürekli başa alıyorsa config.plist içinde Misc → Boot → LauncherOption değerini Full yapın.",
      "RECOVERY bölümünü saklayın: sistem başlamazsa macOS Kurtarma oradan başlar.",
    ],
    link: 'https://dortania.github.io/OpenCore-Post-Install/universal/oc2hdd.html',
  },
  {
    id: 'copy-efi',
    title: "EFI'yi dahili diske kopyalayın",
    body: "Bunu yapana kadar bilgisayar macOS'u yalnızca USB bellek takılıyken başlatabilir.",
    steps: [
      'macOS\'ta Terminal\'de "diskutil list" komutunu çalıştırın ve macOS diskinin EFI bölümünü bulun (örneğin disk0s1).',
      '"sudo diskutil mount disk0s1" ile bağlayın. Bu uygulamanın yazdığı USB bellek Finder\'da kendiliğinden görünür.',
      'EFI klasörünün tamamını USB bellekten (veya bu uygulamadan dışa aktardığınız kopyadan) dahili EFI bölümüne kopyalayın.',
      "USB belleği çıkarın, yeniden başlatın ve dahili diskin OpenCore'u açtığından emin olun. Firmware'de ilk açılış seçeneği yapın.",
      "Windows kendi önyükleme yöneticisini sürekli başa alıyorsa config.plist'te Misc → Boot → LauncherOption değerini Full yapın.",
    ],
    link: 'https://dortania.github.io/OpenCore-Post-Install/universal/oc2hdd.html',
  },
  {
    id: 'usb-map',
    title: 'USB portlarınızı eşleyin',
    body: "macOS, USB denetleyicisi başına en fazla 15 portu destekler. Port haritası, dahili Bluetooth portu dahil her portun düzgün çalışmasını sağlar.",
    steps: [
      "Windows'ta, kurulumdan önce (en kolayı): EFI oluşturma sayfasında “Portları eşle”yi kullanın ve EFI'yi yeniden oluşturun; harita artık içinde olur. Aşağıdaki adımlar USBToolBox aracıyla yapılan harita içindir.",
      "UTBMap.kext'i EFI/OC/Kexts içine USBToolBox.kext'in yanına kopyalayın, varsa UTBDefault.kext'i kaldırın ve config.plist'i güncelleyin (ProperTree OC Snapshot).",
      'Varsa USBInjectAll.kext\'i kaldırın ve XhciPortLimit ayarını kapatın.',
      "macOS 26 Tahoe: UTBMap.kext, USBToolBox.kext 1.2.0 veya daha yenisiyle olduğu gibi çalışır. Yerel bir USBMap.kext (USBToolBox olmadan) hem eski (port / UsbConnector) hem yeni (usb-port-number / usb-port-type) anahtarları içermelidir.",
    ],
    link: 'https://github.com/USBToolBox/tool',
  },
  {
    id: 'tahoe-audio',
    title: "macOS 26 Tahoe'da dahili ses",
    body: "macOS 26 artık AppleHDA içermiyor; bu yüzden hoparlörler ve kulaklık girişi yalnızca AppleALC ile çalışmaz.",
    steps: [
      'AMD ekran kartının HDMI/DisplayPort sesi ve USB ses aygıtları değişiklik gerektirmeden çalışır.',
      "VoodooHDA dahili codec'i sürebilir (AppleALC'den daha düşük kalite); SIP'in kısmen kapatılmasını gerektirir.",
      'AppleHDA bir root yamasıyla geri getirilebilir, ancak her macOS güncellemesinden sonra yeniden uygulanmalıdır.',
      "Dahili ses sizin için önemliyse macOS 15 Sequoia, AppleALC ile çalışmaya devam eder.",
    ],
    link: 'https://dortania.github.io/OpenCore-Install-Guide/extras/tahoe.html',
  },
  {
    id: 'root-patch',
    title: 'Eksik sürücüler için root yaması uygulayın',
    body: 'Seçtiğiniz macOS sürümü bu makinenin ihtiyaç duyduğu bazı sürücüleri (grafik, Wi-Fi veya ses) artık içermiyor. Bunların kurulumdan sonra yamayla geri eklenmesi gerekir.',
    steps: [
      'Kurulumu ve ilk açılışı ilgili cihaz olmadan tamamlayın (yamaya kadar hızlandırma, Wi-Fi veya ses olmayabilir).',
      "İlgili bileşen için OpenCore Legacy Patcher'ın kurulum sonrası root yamasını kullanın.",
      'Root yaması SIP (csr-active-config) ve SecureBootModel ayarlarını değiştirir; her macOS güncellemesinden sonra yeniden uygulanmalıdır.',
    ],
    link: 'https://dortania.github.io/OpenCore-Legacy-Patcher/',
  },
  {
    id: 'nvidia-metal',
    title: 'Kurulumdan sonra NVIDIA Metal sürücüsünü yükle',
    body: 'Recovery ve ilk macOS masaüstü, hızlandırma olmadan ürün yazılımının sağladığı görüntüyü kullanır. Sürücü kurulu macOS içinde çalışır ve yükleyiciden farklı OpenCore ayarları gerektirir.',
    steps: [
      'USB yükleyiciyi değiştirmeden yedek olarak saklayın. Kartınızı ve macOS sürümünü (15.5 veya üzeri ya da 26) sürücü belgelerinde kontrol edin.',
      'Önerilen: macOS içinde sürücünün yayın sayfasındaki 1401 uygulamasını çalıştırın. Sürücüyü kurar ve OpenCore yapılandırmasını kendisi değiştirir.',
      'Elle: EFI’yi dahili diske kopyalayın ve sürücüyü install.sh ile kurun. Ardından dahili EFI’de EFI/OC/config.plist dosyasını config-installer.plist, config-nvidia.plist dosyasını config.plist olarak yeniden adlandırın.',
      'Yeniden başlatın ve Sistem Bilgileri içinde Grafikler/Ekranlar bölümünden Metal desteğini kontrol edin. Görüntü yoksa USB bellekten başlatın.',
    ],
    link: 'https://github.com/nullmoth/nvidia-macos-driver',
  },
  {
    id: 'rembrandt',
    title: 'Radeon 660M veya 680M ekran sürücüsünü kurun',
    body: 'Kurulum ekranını UEFI sağlar. Hazırlanan RembrandtGPU girdisi, eşleşen framebuffer kurulana kadar kapalı kalır.',
    steps: [
      'USB belleği yedek olarak saklayın. BIOS’ta dahili ekranı entegre GPU’ya bağlayan modu seçin.',
      'Grafik paketini dışa aktarın. RBAMDFramebuffer bileşenini /Library/Extensions içine kurmak ve yardımcı çekirdek koleksiyonunu yenilemek için README-INSTALL.md adımlarını izleyin.',
      'Dahili EFI’de Lilu’dan sonra RembrandtGPU girdisini açın. Yeniden başlatınca Metal, ekran parlaklığı ve uykudan uyanmayı kontrol edin.',
    ],
    link: 'https://github.com/FranciumOS-org/Radeonized/releases/tag/v0.1.1',
  },
  {
    id: 'intel-xe',
    title: 'Intel Xe grafik sürücüsünü kur',
    body: 'Xe-LP sürücüsü ve grafik paketi, kurulu macOS derlemesiyle eşleşmelidir.',
    steps: [
      'Açılabilen EFI’nin bir kopyasını saklayın. Sürücü belgelerinde desteklenen macOS alt sürümünü ve panel bağlantısını kontrol edin.',
      'Kurulu sistem için WhateverXe adımlarını izleyin. Yeniden başlattıktan sonra Metal desteğini, dahili ekranı, parlaklık ayarını ve harici çıkışları kontrol edin.',
    ],
    link: 'https://github.com/b00t0x/WhateverXe',
  },
  {
    id: 'simple-mtk',
    title: 'MediaTek ile Wi-Fi ağına bağlanın',
    body: 'Bu EFI, Ventura ve Sonoma’da MediaTek kartı için SimpleMtkWlan sürücüsünü kullanır.',
    steps: [
      'Ethernet bağlıyken proje sayfasındaki Xcode talimatlarıyla SimpleMTK uygulamasını derleyin.',
      'Kurulu macOS’ta uygulamayı açın, ağları taratın ve kendi ağınızı seçin.',
    ],
    link: 'https://github.com/laobamac/SimpleMTKClient',
  },
  {
    id: 'intel-wifi',
    title: 'Intel Wi-Fi',
    body: 'Intel Wi-Fi, OpenIntelWireless kext\'lerini kullanır. itlwm ile ağlara menü çubuğu yerine HeliPort uygulamasından bağlanırsınız.',
    steps: [
      'HeliPort uygulamasını kurun ve giriş öğelerine ekleyin.',
      "itlwm, macOS Kurtarma'da çalışmaz; kurulum için Ethernet kullanın.",
      'macOS 15 ve 26\'da yerel Wi-Fi menüsü (AirportItlwm) ek root yaması olmadan kullanılamaz.',
    ],
    link: 'https://openintelwireless.github.io/',
  },
  {
    id: 'iservices',
    title: "iMessage, FaceTime ve App Store",
    body: 'Oluşturulan seri numaraları bu EFI\'ye özeldir. Yeniden derlerken aynı EFI\'yi (veya "seri numaralarını koru" seçeneğini) kullanın.',
    steps: [
      "Seri numarasını Apple'ın kapsam sorgulama sayfasında kontrol edin: geçersiz olarak görünmelidir.",
      'Dahili Ethernet portunun en0 olduğundan emin olun (macOS 13 ve sonrasında Sistem Ayarları → Ağ).',
      "Önce iCloud'a, ardından Mesajlar ve FaceTime'a giriş yapın.",
    ],
    link: 'https://dortania.github.io/OpenCore-Post-Install/universal/iservices.html',
  },
  {
    id: 'backup',
    title: 'Çalışan bir kopya saklayın',
    body: "Kext'ler veya güncellemelerle denemeler yapmadan önce USB belleği (veya dışa aktarılan EFI'yi) çalıştığı bilinen bir yedek olarak saklayın.",
    steps: [
      "Kext'leri değiştirmeden veya OpenCore'u güncellemeden önce çalışan EFI klasörünü güvenli bir yere kopyalayın.",
      "OpenCore'u ve kext'leri birlikte güncelleyin; config.plist, OpenCore sürümüyle uyumlu olmalıdır.",
    ],
  },
];

export const POST_INSTALL: Localized<GuideStep[]> = { en: EN, pl: PL, tr: TR };

/** Guide steps that apply to this build. */
export function guideFor(steps: readonly GuideStep[], ctx: GuideContext): GuideStep[] {
  return steps.filter((s) => {
    if (s.id === 'boot') return !ctx.offline && !ctx.internal;
    if (s.id === 'boot-offline') return ctx.offline === true && !ctx.internal;
    if (s.id === 'boot-internal') return ctx.internal === true && !ctx.offline;
    if (s.id === 'boot-internal-offline') return ctx.internal === true && ctx.offline === true;
    if (s.id === 'boot-order') return ctx.internal === true;
    // The EFI is on the internal disk already.
    if (s.id === 'copy-efi') return !ctx.internal;
    if (s.id === 'nvidia-metal') return ctx.externalGraphics === 'nvidia_metal';
    if (s.id === 'rembrandt') return ctx.externalGraphics === 'radeonized';
    if (s.id === 'intel-xe') return ctx.externalGraphics === 'whatever_xe';
    if (s.id === 'usb-map') return !ctx.hasUsbMap;
    if (s.id === 'root-patch') return ctx.needsRootPatch;
    if (s.id === 'tahoe-audio') return ctx.tahoe && ctx.analogAudio;
    if (s.id === 'simple-mtk') return ctx.simpleMtk;
    if (s.id === 'intel-wifi') return ctx.intelWifi;
    return true;
  });
}
