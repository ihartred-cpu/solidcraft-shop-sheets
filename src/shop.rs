//! The shop's settings: `shop.json` in the folder the user granted as `shop` at install. It says
//! which title block to use, where on the sheet the plugin puts what it adds, and the words the
//! plan and the schedule use. Every key is optional; a missing one takes the default below
//! (a 24 x 36 in sheet laid out like `examples/arch-d`).

use serde_json::Value;

/// The folder grant the plugin reads `shop.json` and the template's files through.
pub const GRANT: &str = "shop";
pub const FILE: &str = "shop.json";

/// A party block: a client or contractor panel in the title strip.
#[derive(Debug, Clone, PartialEq)]
pub struct Party {
    /// What it is, as the New sheet dialog names it: "Client", "Contractor".
    pub label: String,
    /// Its insertion point on the sheet, mm from the lower-left corner.
    pub at: [f64; 2],
    /// Degrees counter-clockwise; 90 reads bottom to top, as on a title strip.
    pub angle: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shop {
    /// The shop folder's own path, when `shop.json` gives it; else the plugin asks SolidCraft
    /// which folder the user granted (`plugin.grants`).
    pub folder: Option<String>,
    pub titleblock: String,
    pub template: String,
    pub logo: Option<(String, [f64; 4])>,
    pub sheet_number_at: [f64; 2],
    pub sheet_number_cap: f64,
    pub sheet_number: String,
    pub title_at: Option<[f64; 2]>,
    pub title_cap: f64,
    pub parties: Vec<Party>,
    /// Text heights of a party block's three lines (name, street, city), and their baselines'
    /// offsets from its insertion point.
    pub party_caps: [f64; 3],
    pub party_lines: [f64; 3],
    pub first_sheet: String,
    /// "in" (fractional to `fraction`) or "mm".
    pub units: String,
    pub fraction: u32,
    pub plan_scale: String,
    pub plan_at: [f64; 2],
    pub schedule_at: [f64; 2],
    pub schedule_cap: f64,
    pub label_cap: f64,
    pub codes: Codes,
    /// Whether Job info writes what is typed in capitals, as shop drawings are lettered.
    pub uppercase: bool,
    /// Where an assembly sheet puts its parts (see `assembly::Regions`): null for the default.
    pub assembly: Value,
    /// The Reports entry's settings: `panel_materials`, `board_materials`, `groups` (a group's
    /// name and its report tags, in place of or beside the plugin's) and `csv_folder`.
    pub reports: Value,
    /// The elevations' sheet name and their scale (the largest they start from).
    pub elevation_sheet: String,
    pub elevation_scale: String,
    /// The sections' sheet name and their scale (the largest they start from).
    pub section_sheet: String,
    pub section_scale: String,
    /// The smallest a section may be drawn (S-003: 1-1/2" = 1'-0"); past it, more sheets.
    pub section_smallest: String,
    /// The ceiling's height above the floor, as a form takes it (`96`, `8'-0"`), for the
    /// elevations' ceiling call-out; empty for none.
    pub ceiling: String,
}

/// The words for each kind of cabinet, as the plan and schedule write them.
#[derive(Debug, Clone, PartialEq)]
pub struct Codes {
    pub base: String,
    pub tall: String,
    pub upper: String,
    /// `{n}` is the number of drawers.
    pub drawers: String,
    pub door_drawer: String,
    pub corner_l: String,
    pub corner_d: String,
    /// A cabinet this tall (inches) or taller is a tall one.
    pub tall_from_in: f64,
}

impl Default for Codes {
    fn default() -> Self {
        Codes {
            base: "BASE".into(),
            tall: "TALL".into(),
            upper: "UPPER".into(),
            drawers: "DWR STACK {n}".into(),
            door_drawer: "DR / DWR".into(),
            corner_l: "CORNER L".into(),
            corner_d: "CORNER D".into(),
            tall_from_in: 60.0,
        }
    }
}

fn pt(v: &Value) -> Option<[f64; 2]> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

fn rect(v: &Value) -> Option<[f64; 4]> {
    let n = |i: usize| v.get(i)?.as_f64();
    Some([n(0)?, n(1)?, n(2)?, n(3)?])
}

fn text(v: &Value, key: &str, default: &str) -> String {
    v[key].as_str().unwrap_or(default).to_string()
}

fn num(v: &Value, key: &str, default: f64) -> f64 {
    v[key].as_f64().unwrap_or(default)
}

impl Shop {
    /// Reads `shop.json`'s text. Errors name the key that is wrong.
    pub fn parse(json: &str) -> Result<Shop, String> {
        let v: Value =
            serde_json::from_str(json).map_err(|e| format!("{FILE} is not valid JSON: {e}"))?;
        if !v.is_object() {
            return Err(format!("{FILE} must hold one JSON object"));
        }
        let logo = match &v["logo"] {
            Value::Null => None,
            l => {
                let file = l["file"].as_str().ok_or("logo.file: the logo's file name")?;
                let r = rect(&l["rect_mm"]).ok_or("logo.rect_mm: [x0, y0, x1, y1] in mm")?;
                Some((file.to_string(), r))
            }
        };
        let mut parties = Vec::new();
        for (i, p) in v["parties"].as_array().into_iter().flatten().enumerate() {
            parties.push(Party {
                label: p["label"].as_str().ok_or(format!("parties[{i}].label"))?.into(),
                at: pt(&p["at_mm"]).ok_or(format!("parties[{i}].at_mm: [x, y] in mm"))?,
                angle: num(p, "angle", 90.0),
            });
        }
        let caps = &v["party_text"]["caps_mm"];
        let lines = &v["party_text"]["lines_mm"];
        let three = |a: &Value, d: [f64; 3]| {
            [0, 1, 2].map(|i| a.get(i).and_then(Value::as_f64).unwrap_or(d[i]))
        };
        let c = &v["codes"];
        let d = Codes::default();
        let codes = Codes {
            base: text(c, "base", &d.base),
            tall: text(c, "tall", &d.tall),
            upper: text(c, "upper", &d.upper),
            drawers: text(c, "drawers", &d.drawers),
            door_drawer: text(c, "door_drawer", &d.door_drawer),
            corner_l: text(c, "corner_l", &d.corner_l),
            corner_d: text(c, "corner_d", &d.corner_d),
            tall_from_in: num(c, "tall_from_in", d.tall_from_in),
        };
        let units = text(&v, "units", "in");
        if units != "in" && units != "mm" {
            return Err("units: \"in\" or \"mm\"".into());
        }
        let plan = &v["plan"];
        Ok(Shop {
            folder: v["folder"].as_str().map(String::from),
            titleblock: text(&v, "titleblock", "titleblock.svg"),
            template: text(&v, "template", "shop-sheets.scdwgt"),
            logo,
            sheet_number_at: pt(&v["sheet_number"]["at_mm"]).unwrap_or([875.19, 21.17]),
            sheet_number_cap: num(&v["sheet_number"], "cap_mm", 9.0),
            sheet_number: text(&v["sheet_number"], "text", "1.0"),
            title_at: match &v["title"] {
                Value::Null => Some([436.44, 13.93]),
                t => pt(&t["at_mm"]),
            },
            title_cap: num(&v["title"], "cap_mm", 7.0),
            parties,
            party_caps: three(caps, [6.5, 4.5, 4.5]),
            party_lines: three(lines, [10.0, 0.0, -9.0]),
            first_sheet: text(&v, "first_sheet", "1.0 PLAN"),
            fraction: v["fraction"].as_u64().unwrap_or(16) as u32,
            units,
            plan_scale: text(plan, "scale", "1:12"),
            plan_at: pt(&plan["at_mm"]).unwrap_or([300.0, 380.0]),
            schedule_at: pt(&plan["schedule_at_mm"]).unwrap_or([560.0, 470.0]),
            schedule_cap: num(plan, "schedule_cap_mm", 4.0),
            label_cap: num(plan, "label_cap_mm", 6.0),
            codes,
            uppercase: v["uppercase"].as_bool().unwrap_or(true),
            assembly: v["assembly"].clone(),
            reports: v["reports"].clone(),
            elevation_sheet: text(&v["elevations"], "sheet", "2.0 ELEVATIONS"),
            elevation_scale: text(&v["elevations"], "scale", "1:16"),
            section_sheet: text(&v["sections"], "sheet", "3.0 SECTIONS"),
            section_scale: text(&v["sections"], "scale", "1:8"),
            section_smallest: text(&v["sections"], "smallest", "1:8"),
            ceiling: text(&v["elevations"], "ceiling", ""),
        })
    }

    /// A file in the shop folder `folder` (its absolute path), as a drawing command takes it:
    /// SolidCraft's drawing commands read plain paths, not `grant:` names.
    pub fn file(folder: &str, name: &str) -> String {
        let sep = if folder.contains('\\') { '\\' } else { '/' };
        format!("{}{sep}{name}", folder.trim_end_matches(['\\', '/']))
    }

    /// The template file the title block's SVG is imported to, before the plugin adds its own
    /// parts and saves it as `template`.
    pub fn imported(&self) -> String {
        let stem = self.template.rsplit_once('.').map_or(&*self.template, |(s, _)| s);
        format!("{stem}-titleblock.scdwg")
    }
}

/// A party block's three placeholder answers, as the template holds them.
pub fn placeholders(label: &str) -> [(String, String); 3] {
    [
        ("Name".into(), format!("{} NAME", label.to_uppercase())),
        ("Street".into(), "STREET".into()),
        ("City".into(), "CITY, STATE ZIP".into()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_fill_an_empty_file() {
        let s = Shop::parse("{}").unwrap();
        assert_eq!(s.imported(), "shop-sheets-titleblock.scdwg");
        assert_eq!(Shop::file("C:\\shop\\", "logo.png"), "C:\\shop\\logo.png");
        assert_eq!(Shop::file("/tmp/shop", "logo.png"), "/tmp/shop/logo.png");
        assert_eq!(s.units, "in");
        assert_eq!(s.codes.drawers, "DWR STACK {n}");
        assert!(s.logo.is_none() && s.parties.is_empty());
    }

    #[test]
    fn reads_the_example() {
        let s = Shop::parse(include_str!("../examples/arch-d/shop.json")).unwrap();
        assert_eq!(s.parties.len(), 2);
        assert_eq!(s.parties[0].label, "Client");
        assert!(s.logo.is_some());
    }

    #[test]
    fn names_a_broken_key() {
        let e = Shop::parse(r#"{"parties": [{"label": "Client"}]}"#).unwrap_err();
        assert!(e.contains("parties[0].at_mm"), "{e}");
        assert!(Shop::parse(r#"{"units": "ft"}"#).is_err());
    }
}
