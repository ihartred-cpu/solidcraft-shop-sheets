# Shop Sheets

A [SolidCraft](https://solidcraft.io) plugin that turns cabinets built with the [Woodwork](https://github.com/TomasDJo/solidcraft-woodwork) plugin into shop drawings on your own title block: a numbered plan with a cabinet schedule, wall elevations, cabinet sections, an assembly sheet for each cabinet, and Cabinet Vision-style reports (cut lists, door and drawer lists, hardware, optimizer CSVs).

| Plugin | Zip | What it adds |
|---|---|---|
| **Shop Sheets** (`shop-sheets`) | `dist/shop-sheets-0.9.0.zip` | Commands: **Start drawing**, **Job info**, **Plan + schedule**, **Elevations**, **Sections**, **Assembly sheets**, **Exploded sheets**, **Reports**, **Export PDF**, **Release check**, under **Plugins › Shop Sheets** and in one **Shop sheets** dropdown on the ribbon |

You start each drawing from your own template, and Shop Sheets fills it in. It reads the cabinets as Woodwork builds them (their names, sizes, parts, materials and hardware bodies), so nothing has to be entered twice. Sizes are in inches with fractions to 1/16, as a US cabinet shop draws, or in mm.

![The Shop sheets dropdown on the ribbon](docs/images/ribbon.png)

## What it does

1. **Job info.** Fills in the open drawing's job number and area (which the title block and the title along the bottom read), the client and contractor blocks, and the sheet number.
2. **Plan + schedule.** A top view of the cabinets, numbered wall by wall (uppers in brackets) and named (TALL, BASE, DWR STACK 3, CORNER L...), each run dimensioned with chain and overall dimensions, and a cabinet schedule beside it: number, name, W x H x D, doors, drawers and shelves.

   ![The plan sheet: plan, cabinet schedule and the example title block](docs/images/plan-sheet.png)

3. **Elevations.** A front view of each wall, bases and uppers together, on a sheet of its own (`1.1 ELEVATIONS`): plan numbers on the fronts, widths as chains and overalls (the overall and any opening flagged VERIFY), heights up the side with the toe kick on its own, the ceiling and the gap to it when you give its height, and the wall's tag, name and scale under it. Each wall is keyed on the plan: a tag with its number over its sheet, and an arrow looking at it.

   ![Wall elevations](docs/images/elevations.png)

4. **Sections.** Cabinet sections on a sheet of their own (`1.2 SECTIONS`): key elevations along the top with lettered section lines, and below them each section (A-A, B-B...) with the boards it cuts hatched. Each section is keyed on the plan too, its letter over its sheet, the arrow the way it looks.

   ![Cabinet sections with their key elevations](docs/images/sections.png)

5. **Assembly sheets.** A letter-size sheet for each different assembly, for the people who build it: the views with overall dimensions, the parts list with materials and sizes, the hardware counted from the model, and notes. Matching cabinets share a sheet, and each base run's toe kick gets one of its own.

   <img src="docs/images/assembly-sheet.png" alt="A base cabinet's assembly sheet" width="420"> <img src="docs/images/toe-kick-sheet.png" alt="A toe kick's assembly sheet" width="420">

6. **Exploded sheets.** A portrait sheet for each different cabinet: a shaded picture of it pulled apart with a numbered bubble on each part, the assembled cabinet to its right, and the parts list with materials and sizes under them.

   <img src="docs/images/exploded-base.png" alt="A base cabinet's exploded sheet" width="420"> <img src="docs/images/exploded-drawers.png" alt="A drawer stack's exploded sheet" width="420">

7. **Export PDF and Release check.** The printed sheets as one PDF named as the shop names them (`1421A_Kitchen.pdf`, or `Butler_Set.pdf` for the whole job), and the shop drawing standard's release checklist run over the drawing: what passes, what fails and why, what a person must look at, and what Shop Sheets doesn't draw yet. Both go in the shop folder (`exports/`, `checks/`).

8. **Reports.**  Pick a group and every report in it goes on letter sheets at the end of the drawing; the optimizer exports are written as CSV files.

   ![The drawer cut list](docs/images/report.png)

The pictures above, apart from the exploded sheets, are all drawn from this test kitchen, `package/tests/kitchen.sc`, on the example title block in `examples/arch-d`:

<img src="docs/images/kitchen-model.png" alt="The test kitchen in SolidCraft" width="420">

## Install and set up

1. Build the zip (below) or take it from the releases, and install it with **Preferences › Plugins › Install plugin…**.
2. When SolidCraft asks for the plugin's **shop** folder, pick a folder for your shop's own files. The plugin reads its settings and reports from there and writes the report CSVs to its `exports/` folder; it touches nothing else.
3. Copy `examples/arch-d/` into that folder to start. It is a 24 x 36 in (Arch D) sheet with a title strip down the right edge. To use your own sheet, replace `titleblock.svg` and `logo.png` and set the positions in `shop.json` to match.
4. Run **Start drawing**. It makes a drawing from `shop-sheets.scdwgt` in the shop folder, or, when there is none, builds the template from `titleblock.svg` first, and places the logo. Needs SolidCraft with plugin file access for drawing commands (the `grant:<name>/<path>` change merged 2026-12-21, commit d0cf447); on an older build, make the template by hand: import the title block SVG (**Import Drawing Template**), add the client and contractor blocks as a symbol with prompts Name, Street and City where `shop.json`'s `parties` say, a note for the sheet number at `sheet_number.at_mm`, the title note made of `properties.project` and `properties.description`, then **Save as Drawing Template**.

   `tools/make_titleblock.py` shows how to turn a title block into an SVG with single-stroke lettering. SolidCraft's importer skips turned text and ignores alignment.

Then for each job:

1. Model the kitchen with Woodwork.
2. Run **Start drawing** (or start a drawing from your template by hand, and place your logo).
3. Run **Job info**, then **Plan + schedule**, **Elevations** and **Sections**.
4. For assembly sheets, start another drawing, select the cabinets (or choose All in the form), and run **Assembly sheets**.
5. Run **Reports** for each report group you need.


## Build

You need `cargo` with the `wasm32-unknown-unknown` target, `wasm-tools`, and SolidCraft 0.64 or later for `solidcraft-cli`. The build looks for `solidcraft-cli` in `SOLIDCRAFT_CLI`, then on your PATH, then in `C:\Program Files\SolidCraft\`.

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-tools
.\build.ps1          # cargo test, wasm build, plugin check, plugin test, dist\shop-sheets-0.9.0.zip
.\build.ps1 -NoTest  # the same without the SolidCraft test cases
```

`cargo test` runs on its own without SolidCraft, because every module is plain Rust over the app's JSON commands. `solidcraft-cli plugin test` then runs each case in `package/tests` on the real host, on the test kitchen. The zip is written entry by entry, because Windows PowerShell's `Compress-Archive` puts backslashes in the paths and SolidCraft refuses the zip.

## Layout

```
src/lib.rs        entries, the shop folder's files, wasm guest (target wasm32 only)
src/shop.rs       shop.json: positions, units, cabinet codes, per-command settings
src/sheet.rs      Job info, sheet numbers by area, file names, finding or opening the drawing
src/keys.rs       view keys: the tag and arrow symbols, placing them on the plan
src/release.rs    Export PDF and the release check
src/plan.rs       reading the Woodwork cabinets into runs and walls; the plan and schedule
src/elevations.rs wall elevations
src/sections.rs   cabinet sections and their key elevations
src/assembly.rs   assembly and toe kick sheets: grouping, views, parts lists, hardware
src/report.rs     the report engine: tables from the design, report definitions, running, CSV
src/reports.rs    the Reports entry: groups, sheets, CSV files
src/fmt.rs        lengths in fractional inches or mm, scales
examples/arch-d/  an example shop folder: 24 x 36 title block, logo, shop.json
examples/reports/ the report definitions and groups the plugin ships (built into it)
package/          plugin.json and the SolidCraft test cases, with the test kitchen
fixtures/         the test kitchen's app replies, for cargo test
icons/            64 x 64 SVG icons named by x-solidcraft-icon in plugin.json
tools/            make_titleblock.py
docs/             the assembly sheet rules and the README's pictures
wit/              SolidCraft plugin interface
```

The ribbon dropdown is `runtime.ribbon_groups` in `package/plugin.json`. A command you pin keeps its own button. Icons must use only absolute `M L C Q A Z` paths and SolidCraft's icon colours, or the app leaves them out without a message.

## Commands and inputs

**Job info** (`job-info`)
- `job` (**Job No.**), required, and `area` (Kitchen, Master bath...): the drawing's properties, which the title block and the title read.
- `letter` (**Area letter**): A, B, C..., one per room in the order the job's areas are drawn. Empty takes it from a job typed as `1421-A`. The Job No. field then reads `1421-A`.
- `sheet_number`, default `1.0`: the plan's number, X.0. It renames the first sheet (`1.0 PLAN`), and the sheets drawn after it follow on: X.1, X.2...
- `client_name`, `client_street`, `client_city`, and the same for `contractor_`: the party blocks.

Written in capitals unless `shop.json` says `"uppercase": false`.

**Plan + schedule** (`plan`)
- `scale`, default empty (the shop's, 1" = 1'-0"): written as `1:12`.
- `dimensions` (**Run dimensions**), default true.
- `schedule` (**Cabinet schedule**), default true.

It draws on the open drawing, or on the design's last drawing if none is open. Runs are cabinets that face the same way with their backs within 150 mm of each other, named for the wall they stand against, with the plan's back wall at the top. A corner cabinet joins the run of the cabinet it was placed against, and the next run's dimensions start at the corner's far side. An upper without a wall mount is an upper by its height. An opening between cabinets (a range, a dishwasher) is a width of its own.

**Elevations** (`elevations`)
- `scale`, default empty (the shop's, 3/4" = 1'-0"): the largest to draw at. A smaller one is taken if the walls don't fit.
- `dimensions`, default true.
- `verify` (**Flag VERIFY**), default true: each run's overall width reads `138 VERIFY`, and each opening between cabinets gets `OPENING VERIFY` under it.
- `ceiling` (**Ceiling height**), default empty (`elevations.ceiling` in shop.json, else none): `96` or `8'-0"`. Written at the view's right as `CEILING 96 A.F.F. VERIFY` and the gap above the tallest cabinet, as notes: the model has no ceiling to dimension to.

The sheet is numbered on from the plan, and each wall is keyed on the plan (when the plan is drawn first). A run that starts at a corner cabinet shows the corner too, so its first width reads from the corner's far side, as on the plan.

**Sections** (`sections`)
- `cabinets`, default `each kind`: one section of each different cabinet (same name, size and contents share one). `selected` cuts the cabinets selected in the model (Ctrl for several), `all` cuts every one.
- `scale`, default empty (the shop's, 1-1/2" = 1'-0"): the largest to draw at.

Each cut stands a little in from the cabinet's left end, so it passes through a door rather than the gap between a pair, and looks to the right. A cut through a base also cuts the upper hung above it. Corner cabinets get no section. Sections are never drawn smaller than `sections.smallest`; past that they go on more sheets (`1.3 SECTIONS`, ...), each with the key elevations of its own walls.

**Export PDF** (`export-pdf`)
- `set`, default `area`: `1421A_Kitchen.pdf` from Job info's job, letter and area; `whole job` names it for the client's last name, `Butler_Set.pdf` (one drawing holding every area). Every sheet not left out of printing goes in. Written to the shop folder's `exports/`.

**Release check** (`release-check`)

Runs SHOP-STD section 04 over the open drawing and answers each item PASS, FAIL (with why), CHECK (for a person: the approval line, cut sheets) or TODO (Shop Sheets doesn't draw it yet: the finish schedule, door marks, appliance call-outs). It reads the job fields, every numbered sheet's number, the view keys, each chain against its overall, the toe kick and ceiling, the VERIFY flags, blank sheets, the revision rows and SolidCraft's own drawing check. The list is the reply, and a copy goes to the shop folder's `checks/1421A_Kitchen_release_check.md`.

**Exploded sheets** (`exploded`)

- **Cabinets:** `selected` (default) or `all`. One sheet for each different assembly, named for its plan numbers (`3 SB36 EXPLODED`). Letter portrait; `NOT TO SCALE`, drawn to fill the page.
- **To its right,** the assembled cabinet, a live view that follows the model.
- **The exploded picture is a snapshot.** Woodwork's panels are bodies of one component, which SolidCraft can't shade or balloon when exploded, so the run copies the cabinet, pulls the copy apart, takes its picture and deletes the copy (a copy left in the design would be counted in Woodwork's cut list). After changing a cabinet, delete its exploded sheet and run again.
- It writes `_exploded.png` in the shop folder on the way; it is scratch and can be deleted.
- A run draws as many sheets as fit in the host's command limit and names the rest; run it again for them.
- The toe kick stays with its cabinet here, and hardware other than what the parts list names is not listed.

**Assembly sheets** (`assembly`)
- `cabinets`, default `selected`: the cabinets selected in the model, or `all`.

Laid out to the rules in [docs/assembly-sheet-rules.md](docs/assembly-sheet-rules.md):
- **One sheet per assembly.** Cabinets with the same name, size, contents, parts, materials and hardware share a sheet. Its mark is their plan numbers (`1, 4, 6`) and QTY is how many there are in the job, even when only one is selected.
- **Toe kicks.** Each base run's plinth or kick boards are an assembly of their own, `TK1`, `TK2`, with an axo and a top view of the kick alone. A cabinet's sheet leaves its kick out and points to the TK sheet.
- **Top to bottom:** the header (mark and description; job, size, `QTY 3    ASSEMBLY SHEET 2 OF 9`, wall and scale), the views (an axo with width, depth and height, and the front), the parts list, the hardware, and notes.
- **Parts list:** item, qty, part, material (thickness and the model's material name, `3/4 MAHOGANY`), size. Case parts come first, drawer boxes next, fronts last. A part with no material says so.
- **Text** is never smaller than 3/32 in. A full sheet gets smaller views, not smaller text.

Sheets are letter portrait with no title block; `assembly.paper: "drawing"` keeps the drawing's own paper instead. The first sheet is used if nothing is on it yet.

**Reports** (`reports`)
- `group` (**Report group**), default `Panel Stock`: one of the groups below.
- `report` (**Only this report**), default empty: a report's tag (`PS01`) to print it alone, or the name of a group your `shop.json` adds.
- `cabinets`, default `all`: `selected` narrows every report to the cabinets selected in the model.

| Group | Reports |
|---|---|
| Board Stock | BS01 board stock cut list, BS02 molding report |
| Panel Stock | DC01 door cut list, OPT1 export to optimizer (CSV only), PS01 panel stock cut list |
| Hardware | HW01 hardware, MS01 material summary |
| Frame | OPT2 export to optimizer (CSV only), FF01 face frame cut list |
| Drawer | DB01 drawer cut list, DL01 drawer list, RO01 rollout list |
| Door | DF01 doors and drawer fronts, DR01 door list |
| Assembly | AS01 assembly list, CL01 cut list by thickness |

Each report goes on sheets of its own after the drawing's last sheet: letter portrait by default, no title block, turned landscape when the table is too wide, and onto more sheets when it is too long (`PS01 PANEL STOCK CUT LIST - BIRCH PLYWOOD (1 OF 2)`). Print them, or save them as PDF, from the drawing. A report with a CSV output is also written to `exports/<job> <tag> <title>.csv` in the shop folder; the optimizer exports give sizes as decimals.

- **Board or panel stock** goes by each part's material: a name with ply, MDF, melamine, particle, TFL, LPL, HPL, laminate, hardboard or veneer core in it is panel stock, any other named material is board stock (solid wood), and a part with no material is panel stock.
- **Face frames** are the parts of Woodwork's face frame option (`Face frame stile L`, `Face frame rail 1`) and any part named Stile or Mullion; **moldings** are parts named Crown, Molding, Scribe, Shoe, Cove or Light Rail.
- **Alike parts are counted together,** with the cabinets each comes from as `3 (2), 4`. A drawer box's parts drop the drawer's number, so every drawer's sides are DRAWER SIDE.

Every report is a JSON definition: a table, columns, sort, grouping, filter, a page per value of a field, paper, and outputs. The plugin's are in `examples/reports/`. To make your own (a door or drawer vendor's order form), copy one into your shop folder as `reports/<TAG>.json` with a tag of its own, change it, and list it in a group in `shop.json`.

## shop.json

Positions are in mm from the sheet's lower-left corner. Each key is optional.

| Key | Default | What it does |
|---|---|---|
| `titleblock` | `titleblock.svg` | Your title block's file. |
| `units`, `fraction` | `in`, `16` | `in` writes fractions to 1/`fraction`; `mm` writes whole mm. |
| `uppercase` | `true` | Job info writes what you type in capitals. |
| `first_sheet` | `1.0 PLAN` | The first sheet's name. |
| `logo` | none | `{"file", "rect_mm": [x0, y0, x1, y1]}`. |
| `sheet_number` | `{"at_mm": [875.19, 21.17], "cap_mm": 9, "text": "1.0"}` | Where the sheet number goes, and the number a new drawing starts with. |
| `title` | `{"at_mm": [436.44, 13.93], "cap_mm": 7}` | Where the title goes ("JOB NO AREA", centred). `null` for no title. |
| `parties` | none | `[{"label": "Client", "at_mm", "angle": 90}, ...]`: the name, street and city blocks. |
| `plan` | `{"scale": "1:12", "at_mm": [300, 380], "schedule_at_mm": [560, 470]}` | The plan's scale and place, and the schedule's place. |
| `codes` | see `examples/arch-d/shop.json` | The words for base, tall, upper, drawer stack, door/drawer and corner cabinets, and the height (in inches) from which a cabinet is tall. |
| `elevations` | `{"sheet": "ELEVATIONS", "scale": "1:16", "ceiling": ""}` | The sheet's words (its number follows the plan's: a number written here is ignored), the largest scale, and the ceiling height. |
| `sections` | `{"sheet": "SECTIONS", "scale": "1:8", "smallest": "1:8"}` | The sheet's words, the largest scale, and the smallest before more sheets. |
| `assembly` | `{"paper": "letter", "margin_mm": 12, "cap_mm": 2.5, "header_cap_mm": 7}` | `letter` or `drawing` paper, the margin (at least 0.4 in), the text height (at least 3/32 in) and the mark's height. |
| `reports` | none | `panel_materials` and `board_materials` (words that make a material panel or board stock, checked first), `groups` (`[{"name", "reports": [tags]}]`: one named as a plugin group replaces its list, a new one is added), `csv_folder` (`exports`) and `cap_mm` (2.5). |

```json
"reports": {
  "panel_materials": ["Maple Veneer"],
  "board_materials": ["Poplar"],
  "groups": [
    {"name": "Door", "reports": ["DF01", "DR01", "VND1"]},
    {"name": "Vendor orders", "reports": ["VND1"]}
  ]
}
```

## Notes on behaviour

- **Running a command again** leaves a sheet that is already in the drawing alone, and adds only what is missing. To redraw after the model changed, delete the sheet first.
- **Previews:** Job info's and Plan's forms preview with the example settings, because SolidCraft gives a preview no access to your shop folder. The real run uses yours. The commands that make sheets have no preview.
- **Title blocks:** a new sheet takes the title block of the sheet before it when it is a SolidCraft title block. One imported as lines (an SVG) stays on the first sheet only.
- **Part sizes** are each part's box, so a shaped part shows its overall size.
- **Host limits:** one run may send 256 app commands. Assembly sheets and Reports stop before that and say which sheets were left out; run them again for the rest.
- **File access:** the plugin reads only its shop folder and writes only the report CSVs into it. SolidCraft asks for write access when you update from 0.5.

## Open items

- **Cut sizes, grain and banding** come once Woodwork can give its cut list as rows. Until then sizes are the parts' boxes and nothing knows grain.
- **Assembly sheets:** a side section on the sheet (use **Sections**), label and CNC sheet numbers (those live in Layflat Nest), and tick marks on dimensions (needs a newer SolidCraft).
- **Reports:** face frames and moldings are found by part name. The test kitchen has neither, so the Board Stock and Frame groups have only been tested on sample data. The optimizer CSV is a plain table; match it to your optimizer's import before you rely on it.
- **Shop drawing standard (SHOP-STD rev A):** not drawn yet: the finish schedule (WD/INT/DB/PL codes), door swing and drawer marks, appliance call-outs, and island sheets (X.3). Ceiling and soffit gaps are notes, not dimensions, until the model has a ceiling.
- **Start drawing** needs the newer SolidCraft; the party block and sheet-number note still come from your template.

## Licence

MIT, see `LICENSE`. The icons in `icons/` are original to this repository and under the same licence.
