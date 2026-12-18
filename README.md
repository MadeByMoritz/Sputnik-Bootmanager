# Sputnik Bootmanager

Sputnik is the planned PinkStarOS GRUB theme and early-boot splash. It is not
a bootloader replacement. A plain, usable boot menu and text-mode recovery
path take priority over animation.

**Status: planning only.** This repository currently contains documentation
preparation; no GRUB theme, splash program, initramfs integration or package is
implemented. No product license has been selected.

- [Project plan, boot safety and acceptance criteria](PLAN.md)
- [Repository-specific working instructions](AGENTS.md)
- [Orbit desktop](https://github.com/MadeByMoritz/orbit) — read-only reference
- [Orbit Kit source](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — read-only; not a boot-time dependency
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only; currently private

The proposed visual is a retro 3D five-point star. It must never obscure a
LUKS passphrase prompt or prevent the user from switching to the normal text
boot path.
