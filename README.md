# FDM Toolkit for SolidCraft

![FDM Toolkit overview](images/workshop-card.png)

A free, open-source plugin for [SolidCraft](https://solidcraft.io/) with 20+ parametric design helpers for FDM 3D printing — from heat-set inserts, bosses and captive nut pockets to print orientation, Preflight checks, tolerance calibration, hinges and snap-fits.

**Requires SolidCraft 0.70.0 or newer.** If the install fails, update SolidCraft first.

Tools that change an existing part work on it as it is when you run them: if you change the part later, run the tool again (SolidCraft does not re-run plugin tools when earlier features change).

## Install

1. **SolidCraft Workshop (recommended):** Open **[FDM Toolkit on SolidCraft Workshop](https://workshop.solidcraft.io/plugin/hainlein/fdm-toolkit)** and click **Open in SolidCraft**.
2. **Or Install from URL:** In SolidCraft choose **Preferences › Plugins › Install from URL…** and enter:
   ```text
   Hainlein4711/solidcraft-fdm-toolkit
   ```

SolidCraft downloads the zip from the latest release, shows the permissions the plugin asks for and installs it once you confirm. SolidCraft offers new versions automatically after that. The plugin asks for no folders, no command groups and no network access.

## Tools at a Glance

In SolidCraft's Model tab every category below is one ribbon button with a drop-down; **Preflight** has its own button.

| Ribbon group | Tools |
|---|---|
| **FDM Fasteners** | `heat-set-hole` (M2–M8 + optional screw bore, or on a new standoff boss), `nut-pocket` (DIN 934 hex & DIN 562 square + optional sacrificial bridge, or a slot from the side), `teardrop-hole` (45° support-free horizontal hole), `counterbore-bridge` (DIN 912 counterbore with 1-layer sacrificial membrane) |
| **Preflight** (own button) | `preflight` (docked panel: build volume, overhang, filament, gaps, and **Fix selected** for the picked body) |
| **FDM Print Prep** | `orient-for-print`, `arrange`, `split-for-printer`, `printable-edges` (rounds that face down, or elephant foot), `print-notes` |
| **FDM Fit** | `tolerance-test`, `tolerance-save`, `apply-clearance`, `fit-pocket` |
| **FDM Mechanisms** | `pip-hinge` (print-in-place or living hinge), `snap-fit`, `flexure` |
| **FDM Functional** | `lightweight-pattern`, `knurl`, `cable-channel`, `hose-barb`, `part-label` (sunk, raised, or a flush colour inlay for two filaments, with system font picker) |
| **FDM Settings** | `printer-profile` (profiles, reset of saved insert holes, plugin language), `edit-last` (reopen the last feature dialog with its previous values) |

### Tools that moved in 0.30.0

Related tools now share one dialog, which shows only the fields of the variant you choose. Existing designs are not affected: they hold ordinary SolidCraft features and no link to the plugin. A script, an agent or a ribbon pin that used a former name needs the new call; all other parameters keep their names unless listed.

| Former name | New call |
|---|---|
| `insert-boss` | `heat-set-hole` with `"mount": "boss"` |
| `nut-slot` | `nut-pocket` with `"insertion": "side"`; `angle` is now `slide_direction`, `screw_depth` is `slot_screw_depth` |
| `elephant-foot` | `printable-edges` with `"edges": "first-layer"` |
| `living-hinge` | `pip-hinge` with `"type": "living"` |
| `reset-sizes` | `printer-profile` with `"action": "reset-holes"` |
| `language` | `printer-profile` with `"action": "language"` |

Calls to the tools that stayed work as before.

> **Companion Plugin:** Need **magnet pockets**, **keyhole slots**, **zip-tie anchors**, **RPi/Arduino/fan/NEMA/VESA mount patterns**, **sliding dovetails**, **bearing seats & D-shafts**, or **electronics panel cutouts** (`USB-C`, `XT60`, `KCD1`, `OLED`, ...)? Check out **[FDM Mounts & Hardware](https://github.com/Hainlein4711/solidcraft-fdm-mounts)**!

## Tools

### Heat-set insert or boss (`fdm-toolkit.heat-set-hole`)

Drills one hole for a brass heat-set insert at each picked point on a face. The hole goes straight into the face and is made with the built-in `solid.hole` command, so it shows up as an ordinary hole in the timeline. With **Insert goes into** set to a new boss, each insert gets its own standoff (see [below](#on-a-new-boss)).

| Field | Meaning | Default |
|---|---|---|
| Positions | points on faces, one hole each | – |
| Thread | M2, M2.5, M3, M3.5, M4, M5, M6, M8 or a custom size | M3 |
| Hole diameter | 0 = the size's value, otherwise your own value | saved default, else the table |
| Insert length | from the insert's data sheet | saved default, else 6 mm (placeholder) |
| Depth reserve | extra depth for displaced material | saved default, else 1 mm |
| Lead-in chamfer | chamfer width at the rim, 90°, 0 = none | saved default, else 0.5 mm |
| Screw bore depth | optional concentric screw clearance bore deeper than the insert hole (0 = insert hole only) | 0 mm |
| Save as default for this size | remembers the four dimensions for the chosen size | off |

### Your own dimensions

If you use other inserts, enter their dimensions once and tick **Save as default for this size**. From then on the form prefills your values for that size, and each field says whether its value is saved or comes from the table. The values belong to the active [printer profile](#printer-profiles-fdm-toolkitprinter-profile), apply across all designs and are kept in SolidCraft's user storage (`plugin-user-data/fdm-toolkit.json` in the settings folder).

The action **Reset saved insert holes** in the **Printer profile & settings** dialog deletes a profile's values for one size or for all sizes; the table values apply again afterwards. When you remove the plugin, SolidCraft asks whether to delete the saved values as well.

Calls from scripts or MCP use the same saved values for fields they leave out.

Hole diameters (starting values):

| Thread | M2 | M2.5 | M3 | M3.5 | M4 | M5 | M6 | M8 |
|---|---|---|---|---|---|---|---|---|
| Ø mm | 3.2 | 3.5 | 4.0 | 4.8 | 5.6 | 6.4 | 8.0 | 10.0 |

Source: [Accu, Threaded insert hole size charts for 3D printing](https://accu-components.com/p/488-threaded-insert-hole-size-charts-for-3d-printing-pla-petg-resin), heat-set table (M3 to M6, tolerance −0/+0.1 mm); for M2 the same page gives 3.0 to 3.2 mm. Inserts from other makers differ. Check the values against your insert's data sheet and do a test print. The default length of 6 mm is a placeholder until you save your own length.

Known limit: editing the feature in the timeline opens the hole's form, not the plugin's.

#### On a new boss

![Heat-set insert boss](images/insert-boss.png)

With **Insert goes into** set to **A new boss on the face** (`"mount": "boss"`), the tool adds a cylindrical standoff boss with a 45° base reinforcement flare on each picked flat face and drills the matching heat-set insert hole into the top of the boss. It uses the same saved dimensions.

| Field | Meaning | Default |
|---|---|---|
| Positions | points on flat faces, one boss each | – |
| Thread | M2, M2.5, M3, M3.5, M4, M5, M6, M8 or custom | M3 |
| Wall thickness | radial wall around the insert hole (≥ 0.8 mm) | 2 mm |
| Boss height | protrusion above the face (0 = insert length + reserve + 1 mm) | 0 (auto) |
| Base flare | 45° reinforcement flare at the boss base (0 = straight cylinder) | 1 mm |
| Hole diameter / Insert length / Depth reserve / Lead-in chamfer | same saved defaults or table values as without a boss | from size |

### Captive nut pocket (`fdm-toolkit.nut-pocket`)

![Captive nut pocket](images/nut-pocket.png)

Cuts a hexagonal (**DIN 934**) or square (**DIN 562**) nut pocket into flat faces at the picked points, using your saved tolerance clearance (or 0.2 mm fallback). Optionally adds a concentric screw clearance bore and a **sacrificial print-bridge layer** (e.g. `0.2` mm) between the pocket floor and the deeper screw bore so downward-facing pockets print cleanly without supports and can be drilled through after printing.

| Field | Meaning | Default |
|---|---|---|
| Positions | points on flat faces, one nut pocket each | – |
| Thread | M2, M2.5, M3, M4, M5, M6, M8 or custom | M3 |
| Nut type | `hex` (DIN 934) or `square` (DIN 562) | hex |
| Across flats | width across flats before clearance (0 = table value) | 0 (table) |
| Nut height | nut thickness (0 = table value) | 0 (table) |
| Extra depth | extra recess depth so the nut sits flush | 0.4 mm |
| Fit clearance | radial clearance per side (0 = saved tolerance clearance or 0.2 mm) | 0 (auto) |
| Rotation | rotation of the nut in the face plane | 0° |
| Screw bore depth | optional concentric screw clearance bore from the face (0 = pocket only) | 0 mm |
| Sacrificial bridge | solid bridge thickness between pocket and deeper screw bore (0 = none) | 0 mm |

#### From the side (slot)

![Side nut slot](images/nut-slot.png)

With **Nut goes in** set to **From the side (slot)** (`"insertion": "side"`), the tool cuts a side-insertion slot for a **DIN 934 hex nut** (with 120° V-seat) or **DIN 562 square nut** parallel to the picked screw-entry face, exiting the side wall along **Slide direction** (`slide_direction`). Uses your saved tolerance clearance (or 0.2 mm fallback) and optionally adds the concentric screw clearance bore and sacrificial print-bridge layer(s).

| Field | Meaning | Default |
|---|---|---|
| Positions | points on flat screw-entry faces, one side slot each | – |
| Thread | M2, M2.5, M3, M4, M5, M6, M8 or custom | M3 |
| Nut type | `hex` (DIN 934) or `square` (DIN 562) | hex |
| Slot offset | distance from the picked face to the start of the nut slot | 4 mm |
| Slot length | distance from the screw axis along slide direction to exit the side wall | 15 mm |
| Slide direction | slide-in angle in the picked face's plane (0° = +X on top face) | 0° |
| Screw bore depth (`slot_screw_depth`) | concentric screw clearance bore depth from the picked face (0 = slot only) | 12 mm |
| Across flats / Nut height | 0 = table value, otherwise your own value | 0 (table) |
| Fit clearance | clearance per side (0 = saved tolerance clearance or 0.2 mm) | 0 (auto) |
| Sacrificial bridge | solid layer between screw bore and nut slot for support-free printing (0 = none) | 0 mm |

### Teardrop hole (`fdm-toolkit.teardrop-hole`)

![Teardrop hole](images/teardrop-hole.png)

Cuts a 45° pointed teardrop horizontal hole (`M2`–`M8` or custom diameter) so side-facing bolt holes print cleanly without support material or top-arch sagging.

### Counterbore bridge (`fdm-toolkit.counterbore-bridge`)

![Counterbore with sacrificial bridge](images/counterbore-bridge.png)

Cuts a DIN 912 socket-head counterbore (`M2`–`M8` or custom) with a 1-layer sacrificial print-bridge membrane between the counterbore floor and the deeper through-bore, allowing clean overhang bridging without supports.

### Print orientation (`fdm-toolkit.orient-for-print`)

Finds the flat face each picked body should rest on so that it prints with the least overhang, and marks that face as the body's print face. Send to Slicer and STL or 3MF exports with "lay on print faces" then lay the body on it. The design itself only moves when **Rotate body** is on.

For each group of coplanar flat faces that touches the build plate, the tool asks SolidCraft's exact overhang check (`inspect.overhang.report`) how much area overhangs with that face down. It ranks the faces by least overhang; within 1 mm² it prefers the larger contact area, then the lower height. It runs as a job with progress and can be cancelled.

| Field | Meaning | Default |
|---|---|---|
| Bodies | the bodies to orient, each on its own | – |
| Overhang angle | surfaces steeper than this from vertical count as overhang | 45° |
| Faces to check | how many flat faces to try, largest first | 24 |
| Set as print face | marks the best face as the print face | on |
| Rotate body | turns the body in the design so the best face lies on the XY plane, facing down (adds a Move step) | off |

The reply lists the best face and up to four alternatives with overhang area, contact area and height, and the Messages panel shows a one-line summary per body. Curved faces are never used as the resting face, and supports, bridging and print time are not considered.

### Preflight panel (`fdm-toolkit.preflight`)

**Preflight** opens a docked panel with one row per body (and a total row):

| Column | Meaning |
|---|---|
| Status | OK, Needs supports, Too big, Not closed, or after **Check gaps**: Overlaps another body, Touches another body, Gap below clearance |
| Suggested fix | what **Fix selected** does for the body: Split for printer, Find best orientation, Chamfer rounds facing down, or – when there is nothing it can fix |
| Orientation | the body's print face, or as modelled (+Z) |
| Size, Build volume | bounding box against the printer's build volume; with a print face other than the bottom only the height is checked |
| Overhang | overhanging area along the build direction, from SolidCraft's exact overhang check (45°) |
| Nearest body | after **Check gaps**: the nearest other body and the gap to it, or the body it overlaps |
| Volume, Filament g, Filament m, Cost | from the body's volume, the filament diameter and density, the material share and the price per kg |

**Check gaps** measures the exact gap from each body to its nearest other body (SolidCraft's clearance check). Bodies that overlap or touch print as one piece. A gap smaller than the clearance saved with the tolerance calibration may fuse, which matters for print-in-place parts and for parts placed side by side; without a saved clearance only overlapping and touching bodies are flagged. The panel's **Clearance** line shows which value is used. Check gaps is a separate button because SolidCraft lets only editing entries call its clearance check; it changes nothing in the design.

When the design changes, the panel's **Checked** line says so; **Refresh** measures again. Measuring on every change is not done because a listener only gets a small budget, which complex designs exceed.

**Fix selected** runs the suggested fix for the row you picked in the table, then measures again (one undo step):

- **Too big** → the body is split for the printer, as **Split for printer** does with its defaults.
- **Needs supports**, printed as modelled → the body is turned onto its best face, as **Print orientation** does (it sets the print face and does not move the body).
- **Needs supports** with a print face already set → its rounded edges that face down become 45° chamfers, as **Printable edges** does.
- Gaps, overlaps and open bodies are not fixed automatically: moving bodies apart would break a print-in-place part, and an open body needs modelling. The button then says why it did nothing.

The table stays up to date after a fix: it shows the numbers measured on the result, and the **Checked** line says *up to date* without a press of **Refresh**. SolidCraft reports the fix's own change to the panel afterwards, and the panel recognises it by the design's revision. Any other change, undo and redo included, reads *design changed: press Refresh*.

Scripts and agents call it as `fdm-toolkit.preflight-fix` with `{"body": "<name>"}`; every Preflight reply also carries each body's `fix` (`split`, `orient`, `printable-edges` or `none`). Since 0.26.0 the panel's **Refresh** runs `fdm-toolkit.preflight`; the former `fdm-toolkit.preflight-refresh` is gone, so scripts that called it call `fdm-toolkit.preflight` instead.

The filament figures are estimates from the solid volume, not a slicer result.

### Printer profiles (`fdm-toolkit.printer-profile`)

A printer profile holds everything that depends on the printer and material, under a name such as "Mk4 PLA":

- the build volume (X, Y, Z), filament diameter, density, price per kg and the material share (100 % = solid; lower it to approximate infill). Defaults: 220 × 220 × 250 mm, 1.75 mm, 1.24 g/cm³ (PLA), 20 per kg, 100 %;
- the clearance and the insert holes saved with **Save test result**;
- the insert dimensions saved with **Save as default for this size**.

One profile is active, and every tool uses it: Preflight, Split for printer, Arrange, Print notes, the clearances and the insert holes. The Preflight panel names it.

- **Switch**: open **Printer profile & settings**, choose it under Profile and press the button. The dialog shows the chosen profile's values, which you can change in the same step.
- **Add**: enter a name in "Save as new profile". The new profile starts without a clearance and without insert holes of its own, because both are measured per printer and material.
- **Delete**: choose the profile and set Action to Delete. The last profile stays.
- **Reset saved insert holes**: forgets the chosen profile's own insert dimensions for one size or all.

Scripts and agents pass `{"profile": "<name>"}` to switch, `{"new_name": "<name>", "bed_x": 180}` to add, `{"profile": "<name>", "action": "delete"}` to delete and `{"action": "reset-holes", "size": "M3"}` to reset. Without `profile` the call changes the active one. Profiles are saved per user, up to 30.

**Coming from 0.27.1 or older:** each name you saved a clearance under becomes a profile with the printer you had set. Insert dimensions saved before apply in every profile until you change or reset them there. The old settings stay stored unchanged.

#### Plugin language

Messages, dialog hints, notes and the values in the Preflight panel come in English (default) or German. SolidCraft does not tell plugins which language it shows, so you choose it once with the action **Set plugin language** (`{"action": "language", "language": "de"}`); it is saved per user. Dialog titles, field labels and panel column headings come from `plugin.json` and stay English, because the plugin API has no way to translate them. Replies that scripts read keep English values for status, fit and orientation.

The texts live in one table, `crate/src/i18n.rs`, with the English text as the key. To add a language, add its table there and its choice to the `language` field of `printer-profile` in `plugin.json`.

### Print notes (`fdm-toolkit.print-notes`)

Writes what the Preflight check finds as plain sentences, one paragraph per body, ready to paste into a model's description or a print log: how to place it (its print face, or as modelled), whether it needs supports, whether it fits the printer profile, its size and the filament and cost estimate; with several bodies also the total. Pick bodies, or none for every body. The text is in the reply (`text`) and in the plugin log; it follows the plugin language.

Example: `Hose barb: Print as modelled, bottom down. No supports needed. Size: 16.2 × 14.0 × 38.4 mm. Filament: about 2.1 g (0.71 m), cost about 0.04.`

### Tolerance calibration (`fdm-toolkit.tolerance-test`, `tolerance-save`, `apply-clearance`)

Every printer and material prints holes a little small and pins a little large. These three tools measure that once and apply it to your designs.

1. **Tolerance test** makes a test piece, placed 10 mm beside the bodies already in the design: a plate with one hole per clearance and a loose pin of the nominal diameter (default 8 mm, holes 8.1 to 8.5 mm). Hole 1 has one dot next to it, hole 2 two dots, and so on. Print plate and pin with your usual settings.
2. Try the pin in each hole. Note the clearance of the first hole the pin slides into without force. **Save test result** stores it in a printer profile such as "Mk4 PLA"; a new name makes a new profile. "Use from now on" makes that profile the active one.
3. **Apply clearance** takes faces that touch another part. Hole walls grow and pin or tab faces shrink, each by half the clearance (SolidCraft's Offset face, so the change stays in the timeline). Pick faces on both parts and choose "Both parts" to give each side a quarter. A clearance typed in the dialog wins over the saved one.

Clearance here is the difference in diameter between hole and pin. A fit that slides is not a press fit: for press fits use a smaller value than the test gives. The companion plugin [FDM Mounts & Hardware](https://github.com/Hainlein4711/solidcraft-fdm-mounts) asks for its clearance per side, so enter half of the value saved here (SolidCraft keeps each plugin's settings apart, so it cannot read this one).

![Tolerance test piece](images/tolerance-test.png)

#### Insert test: find the hole that holds a heat-set insert

How well an insert holds depends on printer and material, so data sheet values are only a start. Set **Test for** to Heat-set insert:

1. Choose the insert size and enter the insert's length. The plate gets 2 to 8 blind holes, 0.1 mm apart by default, with the size's saved or table value in the middle (hole 1 has one dot). Each hole has the depth and chamfer that Heat-set insert uses. A first hole diameter of your own replaces the automatic one.
2. Print the plate with your usual settings and press an insert into each hole.
3. In **Save test result**, choose Heat-set insert and the hole the insert sat in best. The list shows the holes of your last plate with their diameters; without a plate, enter size and diameter.

The diameter goes into the printer profile together with the insert length. **Heat-set insert or boss** prefills it, with and without a boss, from then on while that profile is active. Scripts call `fdm-toolkit.tolerance-test` with `{"test": "insert", "size": "M3"}` and `fdm-toolkit.tolerance-save` with `{"save": "insert", "hole": "3"}`.

### Fit pocket (`fdm-toolkit.fit-pocket`)

Cuts a part (a servo, a battery holder, a phone dummy…) out of a holder so the printed part fits: place the part where the pocket goes, pick holder and part. The cut uses SolidCraft's Combine › Cut with the part grown by the **clearance**: 0 takes your saved clearance from the tolerance test, else 0.3 mm. Options:

- **Keep part** (on): the part body stays; hide it or leave it out of the export.
- **Round edges**: rounds the pocket's edges by the clearance, so the gap is the same everywhere.
- **Opening**: opens the pocket upwards (+Z) over the part's footprint grown by the clearance, from **Opening from** above the part's bottom (0: half its height), so a part with a wider top, like a servo's mounting flange, drops in.

A part enclosed on every side gets a note: split the holder or turn on Opening.

### Split for printer (`fdm-toolkit.split-for-printer`)

Cuts bodies that are too big for your printer into equal pieces that fit the build volume of the printer profile (see Preflight). Pieces are meant to be printed as modelled, +Z up. The footprint keeps a margin (default 5 mm) on each side of the build plate, and the pieces may be turned 90° on the plate when that needs fewer cuts; the reply says so. "Split the height too" also cuts bodies taller than the build height.

Each cut gets dowel holes so the pieces line up when glued: holes for pieces of filament (filament diameter plus your saved clearance from Save test result, or 0.3 mm), for printed pins, or none. A hole is drilled across the cut before splitting, so each piece gets one half (default 8 mm deep, shorter for short pieces). Positions come from SolidCraft's exact point check: only where a ring a wall's width around the hole is inside the material, up to two per face between two pieces and as far apart as possible, with a wall left beyond each end of the hole, and away from the other cuts. Open bodies (not closed solids) are split without dowels. The reply lists the pieces, their sizes and how many dowels to cut or print.

The pieces are ordinary bodies after a Split Body feature in the timeline; undo takes the whole split back.

### Hinge (`fdm-toolkit.pip-hinge`)

**Type** chooses between a print-in-place hinge with a pin (default) and a living hinge.

#### Print-in-place hinge

Builds a hinge that prints in one piece and moves straight off the plate: two leaves (bodies `Hinge leaf A` and `Hinge leaf B`) with interleaved knuckles around a pin, placed 10 mm beside the existing bodies. The knuckles alternate A, B, A, … (an odd count, so leaf A holds the pin at both ends); the pin belongs to leaf A, and leaf B's knuckles are bored larger by the clearance. Every gap between the two leaves equals the clearance: the one you type, else the one saved with the tolerance test, else 0.3 mm. After building, the tool measures the gap with SolidCraft's clearance check and reports it.

Print it as built, knuckles resting on the plate, without supports, then bend it once to break it loose. Defaults: 30 mm long, 5 knuckles, 8 mm knuckle diameter, 3.5 mm pin, 15 mm leaves, 3 mm thick.

#### Living hinge

With `"type": "living"` the tool cuts a groove straight across a flat plate, through the point picked on its top face and along X or Y, so that a thin web is left at the bottom and the plate folds there. The groove's floor is round, so the web has no sharp corner to tear from, and the web is exactly as thick as set (default 0.5 mm above the body's lowest point; the plate's bottom should be flat under the groove). Print it flat with the groove up: the web then lies on the plate with its lines along the fold. PP and PETG bend many times; PLA cracks after a few bends.

### Part label & colour inlay (`fdm-toolkit.part-label`)

Sinks a line of text into a flat face, raises it, or fills it flush with the face in a second colour, centred on the point you pick, so printed parts can be told apart. Empty text uses the body's name. The text reads from outside the part on any flat face, the bottom included: on faces that point up or down it runs along X, on other faces it runs level with the text's top pointing up. Defaults: 5 mm letters, 0.4 mm deep, sunk. It is SolidCraft's own sketch text and, for sunk and raised text, its Emboss feature, so both can be edited in the timeline.

#### Colour inlay

With **Style** set to the flush colour inlay (`"relief": "inlay"`), the shape becomes a body of its own, named after the part ("Sign inlay"), that sits exactly in a matching pocket of the part, without a gap or an overlap. All letters or areas together are one body, so in the slicer you assign the second filament once.

- **Text**: as above. **Areas of a sketch** (`"shape": "sketch"`): pick closed areas of a sketch you have drawn or imported, such as a logo, and any point on the face it goes into. The sketch lies on that face or parallel to it. **Whole sketch** takes every closed area once you have picked one; an area inside another is left out and the next one in is filled again, as in the letter O.
- What reaches past the edge of the part or over a hole is left off. An inlay deeper than the part is thick goes right through.
- The colour is how the body looks in SolidCraft; a 3MF carries it too.
- **For printing**, export both bodies together. SolidCraft writes them as two objects in one 3MF; in the slicer, join them into one object with two parts before you arrange the plate, so they stay in place, and give each part its filament. A face printed on the plate gives the cleanest inlay.

![Colour inlay](images/colour-inlay.png)

### Knurl (`fdm-toolkit.knurl`)

Gives a round outer face, such as a knob's side, a grip over its whole length. Bores are refused. The result is exact geometry and stays editable in the timeline. Two patterns:

- **Straight grooves** (default): one groove is cut and SolidCraft's circular pattern copies it around. The number of grooves is the circumference over the pitch, rounded so they go round evenly (default pitch 1.5 mm, depth 0.6 mm; depth at most 0.45 times the pitch). They print cleanly with the axis upright.
- **Diamonds** (`style: "diamond"`): the face is moved in by the depth, and raised diamonds with flat tops are set on it, up to the original diameter, so the part never gets thicker. Their edges lean about 30° from the axis, so with the axis upright they print without support. Only whole diamonds are made, stretched slightly along the axis to fill the face. The default pitch is 3 mm and the smallest 2 mm; the gap between diamonds is 0.3 times the pitch. The face must be round all the way: with a cross hole, a flat or a slot in it, nothing is changed. At most 600 diamonds; a knob of 20 mm diameter and height gets 147 and takes a few seconds. The dialog's preview shows only the first two columns, to stay quick.

![Diamond knurl](images/knurl-diamond.png)

### Arrange on plate (`fdm-toolkit.arrange`)

Sets the picked bodies down on Z = 0 and lays them out side by side within the printer profile's bed, starting at its corner (0, 0), in rows along X, deepest first, `spacing` apart (default 5 mm). Bodies are laid out by their bounding boxes as they stand, so turn them first with Print orientation's "Rotate body". What does not fit starts a further plate 20 mm to the right; a body bigger than the bed gets a plate of its own and is named in the reply. Each body is moved with SolidCraft's Move feature.

### Lightweight pattern (`fdm-toolkit.lightweight-pattern`)

Cuts a grid of cells into a flat face to save filament and print time: hexagons (default), diamonds, circles or Voronoi cells. Pick a point on the face's material. The cells are SolidCraft's own Cell Grid feature, so the pattern stays editable in the timeline. What the tool adds for FDM:

- The sketch is made on the face and its outline projected; holes in the face are kept clear, with the same rim as the outer edge (`rim`, default 3 mm). Only whole cells are cut.
- The web between cells is `lines` extrusion lines of `line_width` (default 2 × 0.45 mm), so the slicer fills it without gaps.
- On walls (faces that are not level as printed, judged from the body's print face) the grid turns so that no cell has a flat top: hexagons stand on a point, diamonds have 45° sides. Circles larger than 6 mm and Voronoi cells on a wall get a note.
- By default the cells go through the wall at the picked point, as deep as the wall is thick there (probed along the normal, to 0.1 mm), not through the whole body, so the far side of a box stays closed. `depth` above 0 cuts pockets of that depth instead.
- The reply gives the material removed in mm³, per cent of the body and grams (density from the printer profile).

SolidCraft's Cell Grid cuts at most 1000 cells per feature; the tool estimates the count from the face's area first and names the smallest cell size that fits.

### Snap-fit pair (`fdm-toolkit.snap-fit`)

A cantilever snap arm on one part and the matching window in the other. Pick the face the arm stands on (for example a lid's underside; the arm points out of it) and the face of the other part's wall that the catch hooks into (the face towards the arm, at right angles to the first). The arm is SolidCraft's own Snap Fit feature; the tool places it `clearance` in front of the wall and cuts the window through the wall where the catch sits, `clearance` larger on every side, so the catch's ledge holds on the window's edge. The clearance is the one typed, else the one saved with the tolerance test, else 0.3 mm. Both faces must lie along the X, Y or Z axis.

The reply gives the strain at the arm's root when the catch is pushed in, ε = 1.5 · t · y / L² (thickness, catch depth, arm length), and warns above the allowed strain (default 2 %, a cautious value for PLA; check your filament's data sheet), naming the shortest arm within it. It also warns when the arm stands upright as printed: it then bends across its layers and breaks easily.

### Flexure (`fdm-toolkit.flexure`)

Springs and guides that bend instead of sliding, made as a new body beside the design, laid out flat so the blades bend within their layers:

- **Meander spring** (`serpentine`): `folds` blades along Y, `blade` thick and `gap` apart, joined at alternate ends between two pads; pull the pads apart along X.
- **Parallel-blade guide** (`parallel`): a fixed and a moving pad joined by two blades at the outer edges; the moving pad moves along X and stays parallel, without play.

The reply estimates the stiffness, the travel at the allowed strain (default 2 %) and the force there. Each blade is taken as a beam whose ends cannot turn: stiffness E·h·t³/L³ and root strain 3·t·δ/L², the spring's blades in series, the guide's two in parallel. E is the `modulus` field (default 2300 MPa, a rough value for PLA); a printed part's real stiffness depends on the filament and the print, so check it on a print.

### Cable channel (`fdm-toolkit.cable-channel`)

A U-shaped cable channel along X, made as a new body beside the design, its floor on the bed: inside `inner_width` × `inner_height`, walls `wall` and floor `base` thick. Options:

- **Lid**: a separate body beside the channel, printed plate down, with two lips that press between the walls, `fit` clear of each wall (default 0.1 mm). Print a short piece first to check the fit.
- **Exits**: slots `exit_width` wide through both walls, from the top down to the floor, every `exit_pitch`, centred along the channel, for cables leaving sideways.
- **Screw holes**: through the floor on its centre line every `hole_pitch` (3.4 mm suits M3).

A channel longer than the printer profile's bed gets a note to split it with Split for printer.

### Hose barb (`fdm-toolkit.hose-barb`)

A barbed hose connector, made as a new body beside the design, standing upright as it prints. Give the hose's inside diameter; with a **second end diameter** it becomes a reducer (the larger end goes down). Each end has `barbs` ramps that stand out by `grip` (automatic: a tenth of the diameter, at least 0.5 mm) and widen away from the tip, so the hose slides on and holds. A bore runs through, `wall` thinner than the smaller shaft.

It prints without supports: the lower end's ramps rise at 45° or steeper and their steps face up, the upper end's steps are 45° cones instead of flat ledges, and the optional **hex grip** in the middle (size across flats automatic or your spanner size) has a 45° chamfer underneath. Set enough walls in your slicer that the barbs print solid, or it can leak.

### Printable edges (`fdm-toolkit.printable-edges`)

A rounded edge that faces down, along the bottom of a part or under a ledge, prints as an overhang that sags or needs support. By default this tool turns each such round into a 45° chamfer of the same size, which prints cleanly. It reads SolidCraft's overhang report along the body's build direction (its print face, or +Z), takes the rounds steeper than 45° that are a cylinder between two flat faces, deletes them with Delete Face so the two faces meet again, and chamfers that edge with SolidCraft's own Chamfer feature. Both features stay in the timeline.

Left as they are, and listed in the reply: rounds that run smoothly into other rounds (for example rounded vertical edges meeting the bottom round in ball corners; change the fillet in the timeline instead), ball corners and other curved faces, inside rounds, and rounds whose chamfer would itself overhang.

#### Elephant foot

The first layer is pressed onto the plate and comes out wider than drawn: outlines grow and holes shrink at the bottom, so parts that fit elsewhere bind there. With **Chamfer** set to **First layer (elephant foot)** (`"edges": "first-layer"`), the tool puts a small 45° chamfer (default 0.4 mm) on every edge of the face a body is printed on, holes included. That face is the body's print face, or else every face pointing straight down at the body's lowest point. Edges are found by name from SolidCraft's exact model, and the chamfer is SolidCraft's own Chamfer feature, so it can be edited or removed in the timeline. A body with no flat face at its lowest point is left alone. If one edge cannot take the chamfer, for example because it is too short for the size, nothing is changed and SolidCraft's reason is shown: try a smaller size.

## In SolidCraft

![FDM Toolkit in SolidCraft](images/in-app.png)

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

`solidcraft-workshop.json` describes the plugin for the SolidCraft Workshop and plugin directories: name, summary, licence, category, tags, package asset and preview image. The images `images/heat-set-holes.png` and `images/tolerance-test.png` are made from the `.json` script of the same name with `solidcraft-cli snapshot images/<name>.json --out images/<name>.png --width 1280 --height 800 --no-axes`. The other images show the result of a test case: `solidcraft-cli plugin test fdm-toolkit --out out` keeps each case's design, and `solidcraft-cli snapshot --in out/<case>.sc --out images/<name>.png --width 1280 --height 800 --view iso --quality fine --no-axes` draws it. The cases are `printable-edges-rounded-block` (printable-edges), `pip-hinge-on-empty-design` (print-in-place-hinge), `part-label-body-name-raised` (part-label), `colour-inlay-key-tag` (colour-inlay), `living-hinge-across-block` (living-hinge), `knurl-knob` (knurl), `knurl-knob-diamonds` (knurl-diamond), `split-plate-in-four` (split-for-printer) `lightweight-pattern-wall-hexagons` (lightweight-pattern), `flexure-meander-spring` (flexure), `cable-channel-exits-and-holes` (cable-channel), `hose-barb-coupler-with-hex` (hose-barb), `fit-pocket-round-without-part` (fit-pocket) and `snap-fit-lid-to-tray` (snap-fit, drawn with `--section y=15 --camera {"target":[25,15,11],"yaw":2.4,"pitch":0.35,"distance":75}` instead of `--view iso`). The repository also needs the topic `solidcraft-plugin`.

## Layout

```text
fdm-toolkit/              the package (contents of the zip): plugin.json, fdm-toolkit.wasm, tests/
crate/                    Rust source of the component, wit/plugin.wit from SolidCraft
build.sh                  build, check, test, pack
images/                   preview images and the scripts that make them
solidcraft-workshop.json  listing for the Workshop and plugin directories
```

`crate/wit/plugin.wit` comes from SolidCraft (`crates/craft-plugin/wit/plugin.wit`, WIT `craft:plugin@0.2.0`) and must match the target version.

## Works well with

- **[FDM Mounts & Hardware](https://workshop.solidcraft.io/plugin/hainlein/fdm-mounts)** — Add magnet pockets, keyhole slots, panel cutouts, and PCB snap clips.
- **[Enclosures](https://workshop.solidcraft.io/plugin/hainlein/enclosures)** — Generate parametric electronics cases ready for heat-set inserts and preflight checks.
- **[Rack Maker](https://workshop.solidcraft.io/plugin/hainlein/rack-maker)** — Create 10-inch and 19-inch homelab rack panels and trays sized for your printer bed.
- **[Wall Mounts](https://workshop.solidcraft.io/plugin/hainlein/wall-mounts)** — Attach SKÅDIS, openGrid, HSW, and French cleat mounts to any flat face.
- **[Project Bundle Exporter](https://workshop.solidcraft.io/plugin/hainlein/project-bundle-export)** — Export all bodies as STL and OBJ with a parts list, filament weight and cost.
- **[Workshop Jigs](https://workshop.solidcraft.io/plugin/hainlein/workshop-jigs)** — Make a drilling template from the holes of your part.
- **[Fan & Airflow](https://github.com/Hainlein4711/solidcraft-fan-airflow)** — Guards, filter frames and duct adapters for 40 to 140 mm fans.

## More plugins by hainlein

All free and open source:

- **Electronics:** [Enclosures](https://workshop.solidcraft.io/plugin/hainlein/enclosures), [Reference Parts](https://workshop.solidcraft.io/plugin/hainlein/reference-parts), [KiCad PCB Importer](https://workshop.solidcraft.io/plugin/hainlein/kicad-import), [OLED Mockup](https://workshop.solidcraft.io/plugin/hainlein/oled-mockup), [Rack Maker](https://workshop.solidcraft.io/plugin/hainlein/rack-maker), [Smart Home Mounts](https://workshop.solidcraft.io/plugin/hainlein/smarthome-mounts), [Fan & Airflow](https://github.com/Hainlein4711/solidcraft-fan-airflow)
- **Workshop:** [Brackets](https://workshop.solidcraft.io/plugin/hainlein/brackets), [Extrusion Kit](https://workshop.solidcraft.io/plugin/hainlein/extrusion-kit), [Wall Mounts](https://workshop.solidcraft.io/plugin/hainlein/wall-mounts), [Tool Inserts](https://workshop.solidcraft.io/plugin/hainlein/tool-inserts), [Workshop Jigs](https://workshop.solidcraft.io/plugin/hainlein/workshop-jigs), [Joinery](https://workshop.solidcraft.io/plugin/hainlein/joinery), [Vac Adapter](https://workshop.solidcraft.io/plugin/hainlein/vac-adapter), [Cable Chain](https://workshop.solidcraft.io/plugin/hainlein/cable-chain)
- **3D printing:** [FDM Mounts & Hardware](https://workshop.solidcraft.io/plugin/hainlein/fdm-mounts), [Project Bundle Exporter](https://workshop.solidcraft.io/plugin/hainlein/project-bundle-export), [OpenSCAD Subset Importer](https://workshop.solidcraft.io/plugin/hainlein/openscad-import), [ArcWeave](https://workshop.solidcraft.io/plugin/hainlein/arcweave), [ArcWeave Exporter](https://workshop.solidcraft.io/plugin/hainlein/arcweave-export)
- **Hobby:** [Board Game Inserts](https://workshop.solidcraft.io/plugin/hainlein/boardgame-inserts), [Keyboard Plates](https://workshop.solidcraft.io/plugin/hainlein/keyboard-plates), [KLE Keyboard Plate Importer](https://workshop.solidcraft.io/plugin/hainlein/kle-import), [Camera Rig](https://workshop.solidcraft.io/plugin/hainlein/camera-rig), [Astro Mounts](https://workshop.solidcraft.io/plugin/hainlein/astro-mounts), [FPV Parts](https://workshop.solidcraft.io/plugin/hainlein/fpv-parts), [Model Rocketry](https://workshop.solidcraft.io/plugin/hainlein/rocketry), [Sim Rig](https://workshop.solidcraft.io/plugin/hainlein/sim-rig), [Bike & Vanlife](https://workshop.solidcraft.io/plugin/hainlein/bike-vanlife), [Hydro & Aqua](https://workshop.solidcraft.io/plugin/hainlein/hydro-aqua)

## Feedback & Tool Requests

Found a bug, missing a metric/FDM helper, or printed something with FDM Toolkit? Leave a comment on the [SolidCraft Workshop page](https://workshop.solidcraft.io/plugin/hainlein/fdm-toolkit) or open an issue on [GitHub](https://github.com/Hainlein4711/solidcraft-fdm-toolkit/issues). Every comment is read and answered.

## Support

[![Ko-fi](https://img.shields.io/badge/Ko--fi-support-FF5E5B.svg?logo=ko-fi&logoColor=white)](https://ko-fi.com/hainlein) [![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00.svg?logo=buy-me-a-coffee&logoColor=black)](https://www.buymeacoffee.com/spookyger0)

FDM Toolkit is free and open-source (`MIT OR Apache-2.0`). If it saves you time or helps with your 3D printing projects, you can optionally support its development on [Ko-fi](https://ko-fi.com/hainlein) or [Buy Me a Coffee](https://www.buymeacoffee.com/spookyger0).

## Licence

MIT OR Apache-2.0, at your option. See `LICENSE-MIT` and `LICENSE-APACHE`. The Workshop allows only one licence in `solidcraft-workshop.json` and checks it against the licence file GitHub detects, so it says `Apache-2.0` there. This plugin is not part of SolidCraft and not affiliated with its maintainers.
