# Sputnik Bootmanager project plan

## Status and vision

**Planning only. Implemented product features: none.** No GRUB theme, renderer,
initramfs hook, service, package or splash asset exists here. No product
license has been selected.

Sputnik is the PinkStarOS boot visual and fallback integration. Its goal is a
distinctive retro 3D five-point star, while retaining a normal, readable GRUB
menu and reliable text boot. It is not a bootloader and must not weaken Secure
Boot, block disk unlock, claim false progress or add a fragile boot dependency.

## Feature status

**Planned**

- GRUB theme with PinkStarOS logo/background, readable menu, recovery and older
  kernel entries, and UEFI settings only where actually available.
- Keyboard-operable text GRUB fallback for unsupported graphics, damaged
  assets, multiple resolutions and headless systems.
- Optional early-boot Rust renderer for a rotating beveled five-point star
  with restrained lighting/gradient, using a small static binary/assets.
  Software rendering or prepared assets are candidates; no renderer approach
  is chosen.
- Use DRM/KMS only where available, with framebuffer/TTY fallback. Do not
  require the desktop, OpenGL, Mesa or network during early boot.
- Integrate with initramfs/systemd only after lifecycle, VT/DRM ownership,
  status signaling and Secure Boot model are documented.
- Show genuine boot milestones only; never invent percentage progress.
  Support startup, shutdown/reboot, timeout and an Esc path to useful logs.
- Keep systemd ask-password/console integration intact. LUKS prompt must remain
  visible and interactive; missing prompt or any splash error immediately
  returns to text.
- Release DRM/VT cleanly to the greeter; prevent display deadlock and avoid
  material boot delay.
- Keep the Debian-signed boot chain. Assess initramfs/UKI signing and do not
  disable Secure Boot for branding.
- Optional post-login sounds may use the existing Orbit sound system; no
  forced boot sound.

**Optional, gated**

- The animated splash and post-login sounds. Neither may become the default
  until the plain text fallback and encrypted boot are accepted.
- Hardware-specific DRM paths only after approved testing on real devices.

**Already implemented**

- No Sputnik functionality exists in this repository. GRUB, initramfs,
  systemd and Orbit remain external components.

## Architecture and interfaces

| Component | Responsibility | Boundary |
|---|---|---|
| GRUB theme | Present menu, kernel/recovery choices and fallback | Must work without Rust splash or graphics |
| Splash renderer (candidate) | Draw visual and consume approved boot status | No network, secrets, arbitrary IPC or dependency on desktop stack |
| Boot integration | Start/stop renderer, handle VT/DRM ownership and timeout | Restore console on every error and always permit password prompt |
| Asset/package integration | Ship static assets and package hooks | Versioned provenance/licenses; install/upgrade/remove/restore normal GRUB |
| Recovery path | Select previous kernel, text boot and Sanctuary route | Remains available even if package/assets are broken |

The IPC/event format, renderer backend, Rust toolchain, asset format, service
unit and package hooks are all undecided. Progress must come from real boot
state, not a fabricated timer.

## Prerequisites and dependencies

- PinkStarOS Debian 13/amd64 rootfs, installed GRUB/initramfs and tested
  fallback boot.
- Agreed initramfs, systemd, VT/DRM handoff and Secure Boot/signing model.
- Visible LUKS ask-password behavior and recovery kernel before enabling any
  splash by default.
- Kosmos integration only after installer image includes tested package/assets.
- No Orbit Kit dependency is appropriate in early boot; Orbit is a read-only
  desktop reference.
- Review fonts, logos, artwork, renderer and static-link dependency licenses
  before distribution. No project license is selected.

## Security and reliability boundaries

- Never collect or log LUKS passphrases, recovery keys or other boot secrets.
- Do not replace Debian bootloader components or disable signature
  verification for appearance.
- Use a minimal early-boot attack surface: no network listener, user-controlled
  shell, downloaded asset or arbitrary command execution.
- Splash failure, crash, timeout, missing device, unsupported graphics or
  malformed asset must fall through to a usable console.
- Never hide recovery, prior kernel, firmware setup or real error status.
- Do not run physical-device boot tests without explicit authorization.

## Failure handling

Handle missing/damaged assets, renderer crash, unsupported KMS/framebuffer,
graphics initialization timeout, missing DRM device, VT handoff failure,
initramfs delay, no LUKS prompt, wrong passphrase, wrong display mode, failed
Secure Boot validation, boot timeout, missing kernel, reboot/shutdown failure
and package removal. Every failure must preserve or restore text boot, allow
password entry and leave a diagnosable log without secrets.

## Accessibility

GRUB menu and text fallback must support keyboard navigation and readable
contrast at supported resolutions. Do not convey boot status only through
animation or color. Avoid flashing/high-frequency effects; keep status text
legible. Ensure a no-animation route and Escape behavior. Screen readers are
not generally available before login, so early boot must use clear text and
audible cues are optional, not required.

## Inspiration and references

- [GRUB manual: graphical menu](https://www.gnu.org/software/grub/manual/grub/grub.html) — supported configuration and fallback reference.
- [systemd boot process](https://systemd.io/BOOT/) — boot sequencing concepts.
- [Orbit](https://github.com/MadeByMoritz/orbit) and [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only branding/integration references; styleguide is private.

## Delivery phases

1. **Boot safety design:** boot state diagram, secure-boot/signature decision,
   LUKS/ask-password path, text fallback and package recovery.
2. **Theme-only phase:** readable GRUB menu and fallback on QEMU UEFI/BIOS.
3. **Isolated splash prototype:** non-default, QEMU-only renderer and VT/DRM
   lifecycle with failure injection.
4. **Encrypted boot integration:** LUKS, timeout, text passphrase and rollback
   behavior across supported modes.
5. **Release gate:** package lifecycle, hardware matrix, reproducible assets,
   license/security review and default-enable decision.

No phase beyond documentation has started.

## Open decisions

- Whether a custom renderer is needed versus existing GRUB/systemd tooling.
- Renderer backend, pixel/asset format, binary size and measured boot-time
  budget.
- Exact GRUB theme and brand assets, fonts and their rights.
- Secure Boot signing approach for any initramfs/UKI changes.
- systemd/initramfs integration contract and progress source.
- Supported hardware/firmware and when (if ever) splash becomes default.
- Whether any post-login sound is in scope.

## Acceptance criteria

- [ ] QEMU UEFI and BIOS boot always reach a keyboard-operable GRUB/text route with a broken, absent or unsupported splash.
- [ ] A LUKS prompt is visible and accepts input; renderer failure, Esc, timeout and wrong passphrase never hide the recovery route.
- [ ] DRM/VT is handed back to the greeter/console after success, timeout and crash; no deadlock or unbounded boot delay.
- [ ] Reported milestones correspond to real events and no fake progress percentage appears.
- [ ] Secure Boot validation remains enabled and package installation does not replace signed Debian boot components unexpectedly.
- [ ] Tests cover missing assets, low resolution, headless, display handoff, shutdown/reboot, missing kernel and failed update.
- [ ] Install/upgrade/remove/purge restores a working normal GRUB/text boot.
- [ ] Intel/AMD/NVIDIA testing is documented only on explicitly approved hardware; unsupported combinations remain stated.
- [ ] Asset provenance/license inventory and reproducible package/build evidence pass before default enablement.
