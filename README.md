<p align="center"><img src="docs/sputnik.png" alt="Der PinkStarOS-Stern auf seiner Umlaufbahn, mit einem kleinen Sputnik" width="520"></p>

# Sputnik-Bootmanager

Das Bootthema von PinkStarOS: ein GRUB-Theme im Look von Orbit und ein
Bootsplash. Der PinkStarOS-Stern kreist mit seinem Sputnik über einem Menü aus
Graphit-Plastik, Pink gibt es nur als Akzent, gesetzt ist alles in den
Moritz-Schriften. Danach dreht sich der Stern in 3D, während das System
startet, und Sputnik fliegt um ihn herum.

![Sputnik 1.0.0 in GRUB, 1920 × 1080, Deutsch](docs/screenshots/1080p-de.png)

| | |
|---|---|
| ![Englisch](docs/screenshots/1080p-en.png) | ![Kontrast-Stil](docs/screenshots/1080p-de-contrast.png) |
| Englisch | Kontrast-Stil: schwarz-weiß, ohne Pink |
| ![Untermenü](docs/screenshots/1080p-de-submenu.png) | ![Konsole](docs/screenshots/1080p-de-console.png) |
| Ältere Kernel und Wiederherstellungsmodus im Untermenü | GRUB-Konsole (Taste C) im selben Rahmen |

Alle Bilder sind Screenshots aus echtem GRUB 2.14 in QEMU, erzeugt von
`tests/qemu_test.py`.

## Was drin ist

- **Vier Größen:** 720p, 1080p, 1440p und 2160p. Jede Größe ist in ihrer
  Auflösung gezeichnet, nichts wird hochskaliert. Der Installer nimmt die
  Größe, die zum angeschlossenen Bildschirm passt. Positionen sind relativ,
  das Theme funktioniert deshalb auch auf 16:10, 5:4 und 4:3.
- **Deutsch und Englisch.** Die Texte des Themes kommen aus `i18n/`, die
  Menüeinträge selbst übersetzt GRUB beziehungsweise `grub-mkconfig` wie gewohnt.
- **Kontrast-Stil:** schwarzer Grund, weiße Schrift, weiße Rahmen, Icons in
  Schwarz-Weiß, kein Pink.
- **Auswahl nicht nur über Farbe:** Der gewählte Eintrag hat einen Rahmen,
  ein glänzendes Feld und einen Akzentbalken links.
- **Countdown als Text:** „Automatischer Start in 5 s“. Es gibt keinen
  Ladebalken und keine Animation.
- **Icons nach Eintragsart:** Stern für PinkStarOS/Debian/Linux, Fenster für
  Windows, Zahnrad für UEFI-Einstellungen, Chip für den Speichertest,
  Einschaltknopf für Neustart und Ausschalten, Laufwerk für alles andere.
- **Konsole und Editor** (Tasten C und E) laufen im selben Graphit-Rahmen, in
  Moritz Code.
- **Sanctuary Recovery** bekommt einen Rettungsring als Icon. Den Eintrag
  selbst legt [Sanctuary](https://github.com/MadeByMoritz/Sanctuary) ab 1.3 an:
  Es startet seine Offline-Recovery direkt von der Platte, ohne USB-Stick.

Sputnik zeigt nur, was GRUB im Menü hat. Wiederherstellungspunkte gehören
nicht ins Bootmenü: Die gibt es in Sanctuary, wenn man es öffnet.

## Bootsplash

<p align="center"><img src="docs/splash/stern.gif" alt="Der PinkStarOS-Stern dreht sich in 3D, Sputnik kreist um ihn" width="460"></p>

![Bootsplash, 1920 × 1080](docs/splash/boot.png)

Nach GRUB übernimmt `sputnik-splash` den Bildschirm: der PinkStarOS-Stern als
facettierter 3D-Stern in Pink, der sich langsam dreht (eine Umdrehung in
12 s), dazu Sputnik auf seiner schrägen Umlaufbahn wie im Logo, mal vor, mal
hinter dem Stern. Darunter „PinkStarOS“ und unten „Esc  Startmeldungen
anzeigen“. Beim Herunterfahren steht dort „Wird ausgeschaltet …“ bzw. „Wird
neu gestartet …“. Kein Ladebalken, keine erfundenen Fortschrittsangaben.

| | |
|---|---|
| ![Sputnik hinter dem Stern](docs/splash/boot-turn.png) | ![Kontrast-Stil](docs/splash/contrast.png) |
| Der Stern dreht sich, Sputnik fliegt dahinter vorbei | Kontrast-Stil: schwarz-weiß |

- **Ein kleines statisches Programm** in Rust (unter 1 MB, ohne
  Abhängigkeiten, Schriften eingebaut). Kein Plymouth, keine Desktop- oder
  Orbit-Bibliotheken im initramfs. Gezeichnet wird in Software über DRM/KMS
  (Dumb-Buffer, alle angeschlossenen Bildschirme) oder das Framebuffer-Gerät,
  mit höchstens 30 Bildern pro Sekunde; neu gezeichnet wird nur der Bereich um
  den Stern. Lädt der Grafiktreiber erst während des Starts, wechselt der
  Splash vom Firmware-Framebuffer zu KMS, ohne in fremden Speicher zu malen.
- In VMs mit Bochs-Grafik (QEMU-Standard, VirtualBox VBoxVGA) erscheint der
  Splash erst, wenn `bochs-drm` geladen ist: GRUBs eingebauter Bochs-Treiber
  zeigt zuletzt seine zweite Bildseite an, der Firmware-Framebuffer malt in
  die erste. Auf echter Hardware nutzt GRUB die Firmware-Grafik (GOP).
- **Eigenes VT (63) im Grafikmodus.** Startmeldungen bleiben auf ihrer
  Textkonsole. Esc oder ein VT-Wechsel zeigt sie sofort.
- **Verschlüsselte Platte:** Ist das Root-Dateisystem verschlüsselt, startet
  der Splash erst nach dem Entsperren, die Passwortabfrage bleibt die normale
  Textabfrage. Spätere Passwortabfragen von systemd beenden den Splash sofort.
- **Sanctuary:** Steht eine Wiederherstellung an, endet der Splash, bevor sie
  beginnt; sie soll man sehen.
- **Immer zurück zum Text:** `sputnik-splash --quit` beendet ihn und schaltet
  die Konsole in jedem Fall in den Textmodus zurück. Er endet vor dem Login
  auf tty1, vor dem Orbit-Greeter (VT 7) und jedem Display-Manager, in der
  Rettungs- und Notfall-Shell, nach 120 s Boot oder 300 s Herunterfahren, und
  wenn das Programm abstürzt.
- **Läuft nur mit `splash`** auf der Kernel-Kommandozeile (das Paket setzt es
  für die normalen Einträge, nicht für den Wiederherstellungsmodus), nie mit
  `nosplash` oder `sputnik.splash=0`, nie im Single-User-Modus und nie, wenn
  Plymouth installiert ist.
- **Sprache und Stil** wie im GRUB-Theme: Die Sprache folgt dem System
  (siehe unten), Englisch, wenn es keine nennt. `update-grub` schreibt sie als
  `sputnik.lang=` auf die Kernel-Kommandozeile, ein neues initramfs braucht es
  dafür nicht. Von Hand mit `sputnik.lang=de|en` und
  `sputnik.style=default|contrast` auf der Kernel-Kommandozeile umstellbar.

```bash
sudo apt install ./sputnik-splash_1.2.0_amd64.deb
```

Das Paket baut das initramfs neu und ruft `update-grub` auf. `apt remove`
nimmt beides wieder heraus. Ausprobieren ohne Neustart, als root an einer
Textkonsole (Esc beendet):

```bash
sudo sputnik-splash --preview 10
```

Als Bild, ohne Bildschirm:

```bash
sputnik-splash --render vorschau.png --size 1920x1080 --time 3
```

Bei Problemen mit der Anzeige: `SPUTNIK_DEBUG=1` zeigt Gerät, Modus und
Format, `SPUTNIK_DISPLAY=fbdev` nimmt das Framebuffer-Gerät statt KMS.

## Installieren

### Paket (empfohlen)

Das Paket `sputnik-grub` von der
[Release-Seite](../../releases/latest) installieren:

```bash
sudo apt install ./sputnik-grub_1.2.0_all.deb
```

Es aktiviert das Theme sofort für den angeschlossenen Bildschirm und die
Systemsprache und ruft `update-grub` auf.

**Sprache:** Bootmenü und Splash sprechen die Sprache des Systems, so wie
Orbit sie unter *Einstellungen → Sprache und Region* setzt (`LC_ALL`,
`LC_MESSAGES`, `LANG` in `/etc/default/locale`). Deutsch bei `de…`, sonst
Englisch, auch wenn gar keine Sprache gesetzt ist. Ändert sich die
Systemsprache, baut `sputnik-grub-locale.path` das Bootmenü neu; ab dem
nächsten Start stimmt es. Mit `--lang de` oder `--lang en` lässt sich eine
Sprache fest einstellen, `--lang auto` folgt wieder dem System. Bei Updates bleiben die eigenen
Einstellungen erhalten. `apt remove` nimmt das Theme wieder heraus.

### Ohne Paket

Das Archiv `sputnik-bootmanager-1.2.0.tar.gz` von der Release-Seite enthält
das GRUB-Theme fertig gebaut:

```bash
tar xf sputnik-bootmanager-1.2.0.tar.gz && cd sputnik-bootmanager-1.2.0 && sudo ./sputnik-grub-theme install
```

Aus einem Git-Checkout vorher einmal `python3 tools/build.py` ausführen
(braucht nur Python 3.11 und `grub-mkfont` aus `grub-common`).

### Einstellungen

```bash
sudo sputnik-grub-theme install --variant 1440p --lang en --style contrast
```

| Option | Werte | Standard |
|---|---|---|
| `--variant` | `720p`, `1080p`, `1440p`, `2160p` | passend zum Bildschirm, sonst `1080p` |
| `--lang` | `auto`, `de`, `en` | `auto`: folgt dem System, sonst Englisch |
| `--style` | `default`, `contrast` | `default` |
| `--gfxmode` | `BREITExHÖHE` | Auflösung des Bildschirms |
| `--root DIR` | Zielsystem für Image-Builds und Chroots | `/` |
| `--no-update` | `update-grub` nicht aufrufen | |
| `--dry-run` | nur anzeigen, was passieren würde | |

Nicht angegebene Einstellungen behalten bei einer Neuinstallation ihren
bisherigen Wert. `sputnik-grub-theme status` zeigt, was installiert ist,
`sudo sputnik-grub-theme uninstall` entfernt alles wieder.

### Für das PinkStarOS-Image

Im Image-Build (zum Beispiel als live-build-Hook) ohne laufendes GRUB im
Chroot:

```bash
sputnik-grub-theme install --root /pfad/zum/chroot --no-update --variant 1080p --lang de
```

## Was am System passiert

| Datei | Zweck |
|---|---|
| `/boot/grub/themes/sputnik/` | das Theme: Bilder, `.pf2`-Schriften, `theme-de.txt`, `theme-en.txt`, `SHA256SUMS`, Lizenz |
| `/etc/default/grub.d/sputnik.cfg` | setzt `GRUB_THEME`, `GRUB_GFXMODE` und `GRUB_TERMINAL_OUTPUT=gfxterm` |
| `/usr/lib/systemd/system/sputnik-grub-locale.{path,service}` | baut das Bootmenü neu, wenn sich die Systemsprache ändert (nur beim Paket) |
| `/usr/share/sputnik-bootmanager/` | alle Varianten (nur beim Paket) |
| `/usr/sbin/sputnik-grub-theme` | der Installer (nur beim Paket) |
| `/usr/sbin/sputnik-splash` | der Bootsplash (Paket `sputnik-splash`) |
| `/usr/share/initramfs-tools/{hooks,scripts}/…/sputnik-splash` | Splash im initramfs |
| `/usr/lib/systemd/system/sputnik-splash*.service` | Splash beim Start und Herunterfahren, Ende vor dem Login |
| `/etc/default/grub.d/sputnik-splash.cfg` | setzt `splash` für die normalen Einträge |

`/etc/default/grub` wird nie angefasst. Das Theme liegt unter `/boot`, damit
GRUB es auch bei verschlüsseltem oder LVM-Root lesen kann. Es enthält nur
Bilder, Schriften und Textdateien, keinen Code: Secure Boot mit Debians
signiertem GRUB bleibt unberührt.

**Sicher im Fehlerfall:**

- `sputnik.cfg` setzt das Theme nur, solange die Theme-Datei existiert. Fehlt
  sie, zeigt GRUB sein normales Textmenü.
- Kann GRUB den Grafikmodus nicht setzen, bleibt es beim Textmenü.
- Der Installer prüft jede Datei per SHA-256, legt alles erst neben dem Ziel ab
  und tauscht dann um. Schlägt `update-grub` fehl, stellt er den vorigen Stand
  wieder her.
- Alle Eingaben werden gegen feste Listen geprüft; nichts davon landet
  ungeprüft in einer Shell oder in der GRUB-Konfiguration.
- `GRUB_TERMINAL=console` in `/etc/default/grub` gewinnt: Dann bleibt GRUB
  beim Textmenü, und der Installer weist darauf hin.

## Bedienung im Bootmenü

| Taste | Wirkung |
|---|---|
| ↑ ↓, Bild ↑ ↓, Pos1, Ende | Eintrag wählen |
| Enter | gewählten Eintrag starten |
| E | Einträge vor dem Start bearbeiten |
| C | GRUB-Konsole |
| Esc | zurück aus Untermenü, Editor oder Konsole |

Jeder Tastendruck hält den Countdown an.

## Bauen und prüfen

```bash
python3 tools/build.py
```

```bash
python3 tools/check.py
```

```bash
sh tests/installer_test.sh
```

```bash
python3 tests/qemu_test.py
```

```bash
sh tests/initramfs_test.sh
```

```bash
cd splash && cargo test && cargo clippy -- -D warnings
```

```bash
python3 tests/vm_test.py
```

```bash
packaging/build-deb.sh && packaging/build-splash-deb.sh && packaging/build-tarball.sh
```

- `tools/build.py` zeichnet alle Bilder selbst (eigener kleiner Rasterizer in
  reinem Python, keine Abhängigkeiten), baut die Schriften mit `grub-mkfont`
  und schreibt `dist/sputnik/` mit `manifest.toml` (Quell-Commit, Werkzeug-
  versionen, Herkunft von Farben und Schriften) und `SHA256SUMS`. Der Build
  läuft offline und ist reproduzierbar.
- `tools/check.py` prüft jedes Theme so, wie GRUB es liest: alle Dateien
  vorhanden, Box-Teile passen zusammen, jede Schrift hat genau den Namen aus
  `theme.txt` und alle nötigen Zeichen (ä ö ü ß Ä Ö Ü), Kontrast nach WCAG,
  Übersetzungen vollständig, Prüfsummen stimmen.
- `tests/installer_test.sh` installiert, wechselt, verweigert falsche Eingaben
  und beschädigte Dateien und deinstalliert, alles in Wegwerf-Systembäumen.
- `tests/qemu_test.py` bootet jede Größe, beide Sprachen, den Kontrast-Stil,
  Untermenü, Scrollen, Konsole, Editor, Umlaute und den Fallback ohne Theme in
  echtem GRUB unter QEMU, mit BIOS (SeaBIOS) und UEFI (OVMF), und prüft die
  Screenshots. Braucht `grub-pc-bin`, `grub-efi-amd64-bin`, `ovmf`, `xorriso`,
  `mtools` und `qemu-system-x86`.
- `tests/initramfs_test.sh` prüft die initramfs-Skripte des Splash: kein
  Start vor dem Entsperren einer verschlüsselten Platte, Ende vor einer
  Sanctuary-Wiederherstellung, Übergabe ans laufende System.
- `splash/` hat Unit-Tests für Zeichnen, Schrift, Texte, Kommandozeile und
  Zustandsdatei. Der Splash baut mit Rust 1.100.1 für
  `x86_64-unknown-linux-musl` (statisch).
- `tests/vm_test.py` installiert die Pakete in einem echten Debian 13
  (offizielles Cloud-Image, UEFI) unter QEMU, startet neu und prüft per
  Screenshot GRUB-Theme, Splash, Esc, Übergabe an den Login und den Splash
  beim Herunterfahren. Braucht das Image `debian-13-nocloud-amd64.qcow2`
  (Pfad in `SPUTNIK_DEBIAN_IMAGE`), `mke2fs` und OVMF.

## Herkunft und Orbit

Sputnik hängt zur Laufzeit an nichts: GRUB bekommt fertige PNGs und
`.pf2`-Schriften. Orbit und die Moritz-Fonts sind Quellen beim Bauen:

- **Farben** aus Orbit (`docs/COLORS.md`, `crates/orbit-kit/src/theme.rs`) in
  [`tokens/colors.toml`](tokens/colors.toml), mit Quell-Commit und Hashes.
- **Stern, Plastik und Auswahl** nach Orbit Kit nachgezeichnet:
  `Painter::star`, `Theme::plastic`, `Theme::row_selection`.
- **Schriften** Moritz Pulse (Titel), Moritz Beat (Menü) und Moritz Code
  (Hinweise, Konsole) aus [MadeByMoritz/fonts](https://github.com/MadeByMoritz/fonts)
  1.3, in [`fonts/`](fonts/) mit Hash und Lizenz. Fehlt eine Lizenz- oder
  Hashangabe, bricht der Build ab.

Ändert sich eine Farbe in Orbit, ändert sich das Bootthema erst mit dem
nächsten geprüften Sputnik-Release.

## Stand

| Bereich | Stand |
|---|---|
| GRUB-Theme mit Menü, Untermenü (ältere Kernel, Wiederherstellungsmodus), Konsole, Editor | **verifiziert** (QEMU, GRUB 2.14, BIOS und UEFI) |
| Größen 720p bis 2160p, 16:9, 16:10, 5:4 | **verifiziert** (QEMU) |
| Deutsch und Englisch, Umlaute und ß | **verifiziert** (QEMU, `tools/check.py`) |
| Kontrast-Stil | **verifiziert** (QEMU, kein Pink im Bild) |
| Fallback auf das GRUB-Textmenü | **verifiziert** (QEMU) |
| Installer, Debian-Paket, Rollback | **verifiziert** (`tests/installer_test.sh`) |
| UEFI | **verifiziert** (QEMU mit OVMF, ohne Secure Boot) |
| Bootsplash: 3D-Stern, Sputnik, DE/EN, Kontrast, Vorschau | **verifiziert** (Unit-Tests, `--render`) |
| Bootsplash im echten Debian 13: initramfs, Übergabe, Login, Esc | **verifiziert** (`tests/vm_test.py`, QEMU/UEFI, bochs-drm) |
| Splash beim Neustarten | **verifiziert** (Debian 13 unter QEMU/UEFI) |
| Splash beim Ausschalten | implementiert, gleiche Unit wie beim Neustarten; eigener Test **offen** |
| Update von 1.1.0 (`pinkstaros-*`) auf `sputnik-grub`/`sputnik-splash` | **verifiziert** (Debian 13 unter QEMU) |
| Splash-Start nie vor dem Entsperren einer LUKS-Platte | **verifiziert** (`tests/initramfs_test.sh`); Boot mit echtem LUKS-Root **offen** |
| Icon für „Sanctuary Recovery“, Eintrag startet die Recovery | **verifiziert** (QEMU; `tests/vm_test.py` mit Sanctuary 1.3) |
| Echte Hardware, NVIDIA/Intel/AMD, Secure Boot | implementiert, Abnahme auf echter Hardware **offen** |

Die vollständige Spezifikation liegt in
[`docs/specification.md`](docs/specification.md).

## Lizenz

Code, Bilder und Schriften stehen unter der Moritz Open License 1.0, siehe
[LICENSE](LICENSE). Die Schriften stammen aus
[MadeByMoritz/fonts](https://github.com/MadeByMoritz/fonts), die Farbwerte aus
[MadeByMoritz/orbit](https://github.com/MadeByMoritz/orbit).
