# Changelog

## Unveröffentlicht

- QEMU-Tests booten zusätzlich mit UEFI (OVMF); CI installiert dafür
  `grub-efi-amd64-bin` und `ovmf`.
- Testmenü ohne den erfundenen Eintrag „Sanctuary Recovery“ (Sanctuary
  startet von einem eigenen Medium); Umlaut-Eintrag als eigener Testfall.

## 1.0.0 – 2026-12-21

Erste Version: das GRUB-Theme von PinkStarOS.

- PinkStarOS-Stern auf einer Umlaufbahn mit Sputnik, Menü aus Graphit-Plastik,
  Auswahl als Glasfeld mit pinkem Rand und Akzentbalken, Farben aus Orbit.
- Moritz Pulse, Moritz Beat und Moritz Code als GRUB-Schriften, mit allen
  deutschen Umlauten und ß.
- Größen 720p, 1080p, 1440p und 2160p, Texte auf Deutsch und Englisch,
  Kontrast-Stil in Schwarz-Weiß.
- Countdown „Automatischer Start in … s“ als Text, ohne Ladebalken.
- Icons für PinkStarOS/Linux, Windows, UEFI-Einstellungen, Speichertest,
  Neustart/Ausschalten und andere Systeme.
- Konsole und Editor im selben Rahmen.
- `sputnik-grub-theme` zum Installieren, Umstellen und Entfernen; prüft alle
  Dateien, tauscht atomar und stellt bei Fehlern den vorigen Stand wieder her.
  `--root` für Image-Builds.
- Debian-Paket `pinkstaros-grub-theme`.
- Reproduzierbarer Offline-Build mit Manifest und Prüfsummen, statische
  Prüfung, Installer-Tests und QEMU-Tests in echtem GRUB.
