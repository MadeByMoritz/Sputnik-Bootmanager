# Changelog

## 1.2.0 – 2026-12-21

Sprache und ein ruhiger Splash.

- **Bootmenü und Splash folgen der Systemsprache.** Bisher wurde die Sprache
  einmal bei der Installation festgelegt und blieb dann so. Jetzt gilt bei
  jedem `update-grub` die Sprache des Systems, wie Orbit sie unter
  *Einstellungen → Sprache und Region* setzt (`LC_ALL`, `LC_MESSAGES`, `LANG`
  aus `/etc/default/locale`, sonst `/etc/locale.conf`): Deutsch bei `de…`,
  sonst Englisch. Ist keine Sprache gesetzt, ist alles Englisch. Die
  Sprache des Aufrufers (`sudo` im deutschen Terminal) zählt nicht mehr.
- Neu im Paket `sputnik-grub`: `sputnik-grub-locale.path` beobachtet die
  Systemsprache und ruft `sputnik-grub-theme refresh` auf. Das baut das
  Bootmenü nur neu, wenn es oder der Splash noch die andere Sprache zeigen;
  `update-grub` läuft dabei in der Systemsprache, damit auch GRUBs eigene
  Einträge passen.
- `sputnik-grub-theme --lang auto|de|en`: `auto` (Standard) folgt dem
  System, `de` und `en` stellen fest ein. Beim Update von 1.1 wird eine
  Sprache, die zur Systemsprache passt, zu `auto`; eine abweichende war
  gewählt und bleibt. `status` zeigt `auto (system: de)`.
- Der Splash bekommt seine Sprache von `update-grub` als `sputnik.lang=` auf
  der Kernel-Kommandozeile; ein Sprachwechsel braucht kein neues initramfs.
- **Der Stern springt nicht mehr zurück.** Der Splash im laufenden System
  startete seine Animation bei der Übergabe aus dem initramfs neu, der Stern
  drehte sich dadurch zurück auf die Startposition. Jetzt steht die Startzeit
  in `/run/sputnik/splash.state`, und die Animation läuft durchgehend weiter.
  Auch beim Wechsel vom Firmware-Framebuffer zum Grafiktreiber (i915, amdgpu
  …) erscheint nicht mehr kurz das erste Bild, sondern das aktuelle.
- Das Zeitlimit von 120 s gilt jetzt für den ganzen Start, nicht je Prozess.

## 1.1.1 – 2026-12-21

- Neue Paketnamen: `sputnik-grub` (vorher `pinkstaros-grub-theme`) und
  `sputnik-splash` (vorher `pinkstaros-splash`). Die neuen Pakete ersetzen
  die alten beim Update (`Replaces`/`Breaks`/`Provides`); die Theme-Auswahl
  (Größe, Sprache, Stil) wird dabei neu erkannt.
- Splash beim Herunterfahren und Neustarten erscheint jetzt wirklich: Die
  Unit `sputnik-splash-shutdown@.service` läuft in `system.slice`. Der
  automatische Slice der Template-Unit kollidiert mit `shutdown.target`, und
  systemd hat den Start deshalb stillschweigend verworfen.
- Der Installer trug `sputnik-version: 1.0.0` in `sputnik.cfg` ein; jetzt
  stimmt die Nummer wieder, und die Paket-Builds brechen bei Abweichung ab.
- `sputnik-splash` schreibt ins Journal, warum es von selbst endet (Esc,
  Zeitlimit, Passwortabfrage, anstehende Wiederherstellung, Konsolenwechsel).
- CI: `dpkg-deb --info` einzeln pro Paket; der Theme-Test in der CI lief
  bereits durch (19/19).

## 1.1.0 – 2026-12-21

Bootsplash und Sanctuary im Startmenü.

- Neues Paket `pinkstaros-splash`: Bootsplash mit dem PinkStarOS-Stern als
  facettiertem 3D-Stern, der sich langsam dreht, und Sputnik auf seiner
  schrägen Umlaufbahn wie im Logo. Darunter „PinkStarOS“ und „Esc
  Startmeldungen anzeigen“; beim Herunterfahren „Wird ausgeschaltet …“ bzw.
  „Wird neu gestartet …“. Kein Ladebalken.
- `sputnik-splash`: ein statisches Rust-Programm ohne Abhängigkeiten
  (Moritz-Schriften eingebaut), DRM/KMS mit Framebuffer-Fallback, eigenes
  VT 63, höchstens 30 Bilder pro Sekunde, Deutsch/Englisch und Kontrast-Stil
  wie das GRUB-Theme.
- Im initramfs ab `init-top`, im laufenden System als systemd-Dienst;
  Übergabe ohne Flackern, Ende vor tty1-Login, Orbit-Greeter und
  Display-Manager, eigener Splash beim Herunterfahren und Neustarten.
- Sicher: Bei verschlüsseltem Root erst nach dem Entsperren, spätere
  Passwortabfragen und anstehende Sanctuary-Wiederherstellungen beenden ihn,
  Esc zeigt die Startmeldungen, Rettungs- und Notfall-Shell bekommen die
  Textkonsole, Textmodus kommt nach Absturz und Zeitlimit zurück. Nie mit
  Plymouth, `nosplash`, `sputnik.splash=0` oder im Wiederherstellungsmodus.
- `sputnik-splash --preview SEKUNDEN` zeigt den Splash sofort, zum
  Ausprobieren; `SPUTNIK_DEBUG` und `SPUTNIK_DISPLAY=fbdev` für Fehlersuche.
- Wechsel vom Firmware-Framebuffer (efifb, simpledrm) zu KMS, sobald der
  Grafiktreiber lädt; nie Zeichnen in einen abgelösten Framebuffer.
- GRUB stellt den Grafikmodus jetzt mit 32 Bit Farbtiefe ein
  (`1280x800x32,1280x800,auto`). Vorher konnten GRUBs eigene Treiber 24 Bit
  wählen, während der Kernel 32 Bit annahm; Konsole und Splash auf efifb
  waren dann verzerrt.
- GRUB-Theme: Rettungsring-Icon für „Sanctuary Recovery“ (Klassen
  `sanctuary`, `recovery`, `rescue`). Den Eintrag legt Sanctuary 1.3 an; er
  startet die Offline-Recovery direkt von der Platte.
- QEMU-Tests booten zusätzlich mit UEFI (OVMF); CI installiert dafür
  `grub-efi-amd64-bin` und `ovmf`. Umlaut-Eintrag als eigener Testfall.
- Neuer End-to-End-Test `tests/vm_test.py` in echtem Debian 13 (Cloud-Image,
  UEFI), Tests für die initramfs-Skripte, Unit-Tests des Splash in der CI.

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
