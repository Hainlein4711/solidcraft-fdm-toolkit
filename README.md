# FDM Toolkit for SolidCraft

A plugin for [SolidCraft](https://solidcraft.io/) with design helpers for FDM 3D printing. All tools ship in one plugin and install from one URL.

## Install

In SolidCraft choose **Preferences › Plugins › Install from URL…** and enter:

```text
Hainlein4711/solidcraft-fdm-toolkit
```

SolidCraft downloads the zip from the latest release, shows the permissions the plugin asks for and installs it once you confirm. SolidCraft offers new versions by itself after that. The plugin asks for no folders, no command groups and no network access.

The plugin's own interface (form labels and hints) is currently in German. The labels are given below with their meaning.

## Tools

### Heat-set insert hole (`fdm-toolkit.heat-set-hole`, label „Gewindeeinsatz-Bohrung“)

Drills one hole for a brass heat-set insert at each picked point on a face. The hole goes straight into the face and is made with the built-in `solid.hole` command, so it shows up as an ordinary hole in the timeline.

| Field (label) | Meaning | Default |
|---|---|---|
| Positions („Positionen“) | points on faces, one hole each | – |
| Thread („Gewinde“) | M2, M3, M3.5, M4, M5, M6 or a custom size | M3 |
| Hole diameter („Bohrungsdurchmesser“) | 0 = the size's value, otherwise your own value | saved default, else the table |
| Insert length („Länge des Einsatzes“) | from the insert's data sheet | saved default, else 6 mm (placeholder) |
| Depth reserve („Tiefenreserve“) | extra depth for displaced material | saved default, else 1 mm |
| Lead-in chamfer („Einführfase“) | chamfer width at the rim, 90°, 0 = none | saved default, else 0.5 mm |
| Save as default for this size („Als Standard für diese Größe speichern“) | remembers the four dimensions for the chosen size | off |

### Your own dimensions

If you use other inserts, enter their dimensions once and tick **Save as default for this size**. From then on the form prefills your values for that size, and each field says whether its value is saved or comes from the table. The values apply per user across all designs and are kept in SolidCraft's user storage (`plugin-user-data/fdm-toolkit.json` in the settings folder).

**Reset saved dimensions** (`fdm-toolkit.reset-sizes`, label „Maße zurücksetzen“) deletes your values for one size or for all sizes; the table values apply again afterwards. When you remove the plugin, SolidCraft asks whether to delete the saved values as well.

Calls from scripts or MCP use the same saved values for fields they leave out.

Hole diameters (starting values):

| Thread | M2 | M3 | M3.5 | M4 | M5 | M6 |
|---|---|---|---|---|---|---|
| Ø mm | 3.2 | 4.0 | 4.8 | 5.6 | 6.4 | 8.0 |

Source: [Accu, Threaded insert hole size charts for 3D printing](https://accu-components.com/p/488-threaded-insert-hole-size-charts-for-3d-printing-pla-petg-resin), heat-set table (M3 to M6, tolerance −0/+0.1 mm); for M2 the same page gives 3.0 to 3.2 mm. Inserts from other makers differ. Check the values against your insert's data sheet and do a test print. The default length of 6 mm is a placeholder until you save your own length.

Known limit: editing the feature in the timeline opens the hole's form, not the plugin's.

## Build

Requirements: Rust (the version is in `crate/rust-toolchain.toml`, with the `wasm32-unknown-unknown` target), `wasm-tools` (`cargo install wasm-tools`) and `solidcraft-cli`.

```sh
./build.sh
```

The script runs the unit tests, builds the component, checks the package with `solidcraft-cli plugin check`, runs the cases in `fdm-toolkit/tests/` with `solidcraft-cli plugin test --require-cases` and packs `fdm-toolkit.zip` without the tests.

## Release

Releases are automatic: the workflow `.github/workflows/release.yml` builds and tests every pull request. After a merge to `main` it creates the tag `v<version>` and a release with `fdm-toolkit-<version>.zip` and `SHA256SUMS.txt` for each new version.

1. Raise `version` to the same value in `fdm-toolkit/plugin.json`, `crate/Cargo.toml` and `solidcraft-workshop.json`, and set the package asset there to `fdm-toolkit-<version>.zip` (the workflow checks this).
2. Optionally add release notes as `release-notes/v<version>.md`; otherwise GitHub generates them.
3. Run `./build.sh` locally (it also runs `solidcraft-cli plugin check` and `plugin test`, which the workflow does not), open a pull request, merge.

Exactly one zip per release, otherwise “Install from URL” refuses it.

## Discovery

`solidcraft-workshop.json` describes the plugin for the SolidCraft Workshop and plugin directories: name, summary, licence, category, tags, package asset and preview image. The image `images/heat-set-holes.png` is made from `images/heat-set-holes.json` with `solidcraft-cli snapshot images/heat-set-holes.json --out images/heat-set-holes.png --width 1280 --height 800 --no-axes`. The repository also needs the topic `solidcraft-plugin`.

## Layout

```text
fdm-toolkit/              the package (contents of the zip): plugin.json, fdm-toolkit.wasm, tests/
crate/                    Rust source of the component, wit/plugin.wit from SolidCraft
build.sh                  build, check, test, pack
images/                   preview image and the script that makes it
solidcraft-workshop.json  listing for the Workshop and plugin directories
```

`crate/wit/plugin.wit` comes from SolidCraft (`crates/craft-plugin/wit/plugin.wit`, WIT `craft:plugin@0.2.0`) and must match the target version.

## Licence

MIT OR Apache-2.0, at your option. See `LICENSE-MIT` and `LICENSE-APACHE`. The Workshop allows only one licence in `solidcraft-workshop.json` and checks it against the licence file GitHub detects, so it says `Apache-2.0` there. This plugin is not part of SolidCraft and not affiliated with its maintainers.
