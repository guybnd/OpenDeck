# Vendored: opendeck-akp03

fork: device support for Guy's FHOOU deck (Mirabox N3EN, VID 6603 / PID 1003), bundled as a builtin plugin so it works with zero setup.

- Source: https://github.com/4ndv/opendeck-akp03
- Tag: `v0.11.0`, commit `10d183451807cc172fdf394bdd34f41a33fb52d3`
- Licence: GPL-3.0 (`LICENSE`), same as OpenDeck. Main dep `mirajazz` 0.16.2 is MPL-2.0 (GPL-compatible), pulled from crates.io and pinned by the vendored `Cargo.lock` with checksums.
- Changes from upstream: removed `.github/`; added this file and `build.ts` (fork build glue). 0.11.1–0.11.3 (fork): HID reads run on a long-lived thread of their own and an error-dropped deck is reconnected (`src/device.rs`, see the comments there: Windows cancelled reads started on tokio workers that `block_in_place` later retired); key images are queued and written by a per-device task (`src/image_queue.rs`, small `// fork` edits in `main.rs`/`device.rs`) (no writes for the screenless bottom row) instead of inside the `setImage` handler, which held openaction's outbound lock and made key presses and knob turns wait behind USB image writes. Everything else is byte-for-byte the tagged tree (`git archive v0.11.0`); keep these edits when updating.

## Updating

```powershell
git clone https://github.com/4ndv/opendeck-akp03 $env:TEMP\akp03; cd $env:TEMP\akp03; git checkout vX.Y.Z
```

Review the diff against this folder, copy the tree over (keep `build.ts` and `VENDORED.md`, drop `.github/`), update the tag and commit above, then run `scripts\fork\dev.ps1 -Test`. The builtin only replaces an installed copy when its `manifest.json` version is newer.
