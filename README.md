# Shop Sheets

A [SolidCraft](https://solidcraft.io) plugin that turns [Woodwork](https://github.com/TomasDJo/solidcraft-woodwork) cabinets into shop drawings on your own title block.

<img src="docs/images/ribbon.png" alt="The Shop sheets dropdown on the ribbon" width="230">

| Plan + schedule | Elevations |
|---|---|
| ![Plan and cabinet schedule](docs/images/plan-sheet.png) | ![Wall elevations](docs/images/elevations.png) |

| Sections | Reports |
|---|---|
| ![Cabinet sections](docs/images/sections.png) | ![Drawer cut list](docs/images/report.png) |

| Assembly sheets | Exploded sheets |
|---|---|
| <img src="docs/images/assembly-sheet.png" alt="Assembly sheet" width="400"> | <img src="docs/images/exploded-base.png" alt="Exploded sheet" width="400"> |

It also fills in **Job info**, exports the set as one **PDF** and runs a **Release check**.

The **HW01** hardware report and its CSV count the Woodwork hardware and the parts you buy: everything [SolidParts](https://github.com/defencore/solidparts-plugin) inserted, and anything with Rincomatic in its name (change the words in `shop.json`).

## Install

1. Take the zip from the releases and install it with **Preferences › Plugins › Install plugin…**.
2. Pick a folder for the plugin's **shop** files when SolidCraft asks.
3. Copy `examples/arch-d/` into that folder.
4. Run **Start drawing**, then **Job info** and the sheets you need.

## More

- [Guide](https://github.com/ihartred-cpu/solidcraft-shop-sheets/blob/main/docs/guide.md): setup, each command and its inputs, `shop.json`, open items
- [Building](https://github.com/ihartred-cpu/solidcraft-shop-sheets/blob/main/docs/building.md): build and test it yourself
- [Assembly sheet rules](https://github.com/ihartred-cpu/solidcraft-shop-sheets/blob/main/docs/assembly-sheet-rules.md)

## Licence

MIT, see `LICENSE`. The icons in `icons/` are original to this repository and under the same licence.
