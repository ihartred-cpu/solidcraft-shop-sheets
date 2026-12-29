# Building Shop Sheets

You need `cargo` with the `wasm32-unknown-unknown` target, `wasm-tools`, and SolidCraft 0.64 or later for `solidcraft-cli`. The build looks for `solidcraft-cli` in `SOLIDCRAFT_CLI`, then on your PATH, then in `C:\Program Files\SolidCraft\`.

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-tools
.\build.ps1          # cargo test, wasm build, plugin check, plugin test, dist\shop-sheets-0.12.1.zip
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
src/exploded.rs   exploded sheets: the pulled-apart picture, numbers and parts list
src/report.rs     the report engine: tables from the design, report definitions, running, CSV
src/reports.rs    the Reports entry: groups, sheets, CSV files
src/fmt.rs        lengths in fractional inches or mm, scales
examples/arch-d/  an example shop folder: 24 x 36 title block, logo, shop.json
examples/reports/ the report definitions and groups the plugin ships (built into it)
package/          plugin.json and the SolidCraft test cases, with the test kitchen
fixtures/         the test kitchen's app replies, for cargo test
icons/            64 x 64 SVG icons named by x-solidcraft-icon in plugin.json
tools/            make_titleblock.py
docs/             the guide, these notes, the assembly sheet rules and the pictures
wit/              SolidCraft plugin interface
```

The ribbon dropdown is `runtime.ribbon_groups` in `package/plugin.json`. A command you pin keeps its own button. Icons must use only absolute `M L C Q A Z` paths and SolidCraft's icon colours, or the app leaves them out without a message.
