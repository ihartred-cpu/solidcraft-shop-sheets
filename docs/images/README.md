Pictures for the main README. Each is a PNG at 1600 px wide or less.

| File | What it shows |
|---|---|
| `ribbon.png` | The Shop sheets dropdown open on the ribbon |
| `plan-sheet.png` | The whole 1.0 PLAN sheet: plan, schedule and the example title block after Job info |
| `elevations.png` | The 2.0 ELEVATIONS sheet, cropped to its drawing |
| `sections.png` | The 3.0 SECTIONS sheet, cropped to its drawing |
| `assembly-sheet.png` | Cabinet 4's assembly sheet, the whole letter page |
| `toe-kick-sheet.png` | The TK1 toe kick sheet, the whole letter page |
| `exploded-base.png`, `exploded-drawers.png` | Two exploded sheets, the whole letter page, from a demo kitchen; the unfilled job and area placeholder is painted out |
| `report.png` | The DB01 drawer cut list, cropped to its table |
| `kitchen-model.png` | The test kitchen in SolidCraft, iso view |

Apart from the exploded sheets, all of them come from `package/tests/kitchen.sc` and the example title block in `package/tests/shop`. Run Job info (job 1001, area KITCHEN, SAMPLE CLIENT and SAMPLE BUILDER), Plan + schedule, Elevations, Sections, Assembly sheets (All), and Reports (Panel Stock, then Drawer) on one copy, then export each sheet with `drawing.export`: `format: png`, `colour: black_white`, 100 dpi for the 24 x 36 sheets and 150 dpi for the letter ones. The model is a `screenshot` model render, iso, with no grid or axes.

This repository is public: use the test kitchen and sample names only. No client or job names, addresses, or file paths that name a job.
