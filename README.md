<p align="center"><img src="docs/sputnik.png" alt="Der PinkStarOS-Stern auf seiner Umlaufbahn, mit einem kleinen Sputnik" width="520"></p>

# Sputnik-Bootmanager

Das Bootthema von PinkStarOS: ein GRUB-Theme im Look von Orbit. Der
PinkStarOS-Stern kreist mit seinem Sputnik über einem Menü aus Graphit-Plastik,
Pink gibt es nur als Akzent, gesetzt ist alles in den Moritz-Schriften.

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

Sputnik zeigt nur, was GRUB im Menü hat. Wiederherstellungspunkte gehören
nicht ins Bootmenü: Die gibt es in [Sanctuary](https://github.com/MadeByMoritz/Sanctuary),
wenn man es öffnet.

## Installieren

### Paket (empfohlen)

Das Paket `pinkstaros-grub-theme` von der
[Release-Seite](../../releases/latest) installieren:

```bash
sudo apt install ./pinkstaros-grub-theme_1.0.0_all.deb
```

Es aktiviert das Theme sofort für den angeschlossenen Bildschirm und die
Systemsprache und ruft `update-grub` auf. Bei Updates bleiben die eigenen
Einstellungen erhalten. `apt remove` nimmt das Theme wieder heraus.

### Ohne Paket

Das Archiv `sputnik-bootmanager-1.0.0.tar.gz` von der Release-Seite enthält
alles fertig gebaut:

```bash
tar xf sputnik-bootmanager-1.0.0.tar.gz && cd sputnik-bootmanager-1.0.0 && sudo ./sputnik-grub-theme install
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
| `--lang` | `de`, `en` | Systemsprache aus `/etc/default/locale` |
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
| `/usr/share/sputnik-bootmanager/` | alle Varianten (nur beim Paket) |
| `/usr/sbin/sputnik-grub-theme` | der Installer (nur beim Paket) |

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
packaging/build-deb.sh && packaging/build-tarball.sh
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
| Echte Hardware, NVIDIA/Intel/AMD, Secure Boot | implementiert, Abnahme auf echter Hardware **offen** |
| Rust-Bootsplash, LUKS-Prompt, Secure-Boot-Signaturmodell | **geplant**, siehe [Spezifikation](docs/specification.md) |

Die vollständige Spezifikation liegt in
[`docs/specification.md`](docs/specification.md).

## Lizenz

Code, Bilder und Schriften stehen unter der Moritz Open License 1.0, siehe
[LICENSE](LICENSE). Die Schriften stammen aus
[MadeByMoritz/fonts](https://github.com/MadeByMoritz/fonts), die Farbwerte aus
[MadeByMoritz/orbit](https://github.com/MadeByMoritz/orbit).
