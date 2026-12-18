# Sputnik Bootmanager repository instructions

## Scope and status

- `PLAN.md` is a proposal. No GRUB theme, splash, boot hook or package is
  implemented here.
- Preserve existing user changes. Do not add a boot service, initramfs hook,
  artwork, product code or license as part of this preparation.

## Boot safety

- Keep GRUB/text fallback, older-kernel and recovery entries available.
- Never obscure, intercept or log a LUKS passphrase. Renderer failure must
  immediately restore the console and ask-password path.
- Do not replace the bootloader, disable Secure Boot, invent progress or
  introduce network dependencies in early boot.
- Treat DRM/VT handoff and shutdown paths as failure-critical; test only in
  disposable VMs until explicitly approved for real hardware.

## References and contribution

- GRUB/systemd and Orbit are external references. Orbit Kit is not an
  appropriate early-boot dependency.
- [Orbit](https://github.com/MadeByMoritz/orbit) and
  [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all)
  are read-only; the styleguide is private and must never receive changes,
  pushes or PRs without explicit prior permission.
- Do not use branding or fonts without verified rights; no license is chosen
  for this project.
- Keep status as planned/optional/implemented-and-tested. Check links,
  Markdown, `git diff --check` and absence of product code before review.
