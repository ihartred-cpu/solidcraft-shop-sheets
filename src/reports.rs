//! The Reports entry: Cabinet Vision's Report Center as one dialog. Pick a report group (Board
//! Stock, Panel Stock, Hardware, Frame, Drawer, Door, Assembly) and every report in it is
//! printed: a report with `pdf` or `drawing` in its outputs becomes sheets of the open drawing
//! (letter portrait by default, no title block, to print or save as PDF from the drawing), and
//! one with `csv` is written to the shop folder's `exports/` (CV's Export to Optimizer).
//!
//! The groups and reports the plugin ships are in `examples/reports/`. A shop changes a group's
//! list, or adds a group, in `shop.json`'s `reports.groups`; a tag that is not the plugin's is
//! read from the shop folder's `reports/<TAG>.json`, so a shop's own report (a door vendor's
//! order form) is a copy of one of these with its own tag, columns and sort.
//!
//! A sheet whose name is already in the drawing is left alone, as the assembly sheets are: to
//! print a report again after the design changed, delete its sheets first.

use crate::assembly::{hang, CHAR, LINE, MIN_CAP};
use crate::report::{self, Data, Output, Report};
use crate::shop::Shop;
use crate::Run;
use serde_json::{json, Value};

/// The groups the plugin ships, in the dialog's order.
pub const GROUPS: &str = include_str!("../examples/reports/groups.json");

/// Host calls a run may spend in all (SolidCraft's limit is 256), leaving room to read the
/// design and the drawing.
const BUDGET: usize = 240;

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub reports: Vec<String>,
}

fn parse_groups(v: &Value) -> Result<Vec<Group>, String> {
    let list = v.as_array().ok_or("a list of {\"name\", \"reports\": [tags]}")?;
    let mut out = Vec::new();
    for (i, g) in list.iter().enumerate() {
        let name = g["name"].as_str().filter(|n| !n.trim().is_empty()).ok_or(format!("[{i}].name: the group's name"))?;
        let reports: Vec<String> = (g["reports"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .map(|t| t.trim().to_uppercase())
            .collect();
        out.push(Group { name: name.trim().to_string(), reports });
    }
    Ok(out)
}

/// The plugin's groups, with the shop's (`reports.groups`) in place of those of the same name
/// and after them when new.
pub fn groups(shop: &Shop) -> Result<Vec<Group>, String> {
    let mut out = parse_groups(&serde_json::from_str(GROUPS).map_err(|e| e.to_string())?)?;
    if !shop.reports["groups"].is_null() {
        let own = parse_groups(&shop.reports["groups"]).map_err(|e| format!("shop.json reports.groups{e}"))?;
        for g in own {
            match out.iter_mut().find(|o| o.name.eq_ignore_ascii_case(&g.name)) {
                Some(o) => o.reports = g.reports,
                None => out.push(g),
            }
        }
    }
    Ok(out)
}

/// Paper, portrait, mm, and how a sheet command names it.
pub fn paper(name: &str) -> ([f64; 2], Value) {
    match name {
        "legal" => ([215.9, 355.6], json!({"custom": {"sides_mm": [215.9, 355.6]}})),
        "11x17" => ([279.4, 431.8], json!({"custom": {"sides_mm": [279.4, 431.8]}})),
        "24x36" => ([609.6, 914.4], json!({"custom": {"sides_mm": [609.6, 914.4]}})),
        _ => ([215.9, 279.4], json!({"standard": "letter"})),
    }
}

/// One sheet of a report, laid out: its name, paper and the notes on it (each without its
/// sheet, which `print` adds once the sheet is made).
#[derive(Debug, Clone, PartialEq)]
pub struct SheetPlan {
    pub name: String,
    pub size: Value,
    pub landscape: bool,
    pub notes: Vec<Value>,
}

/// A report's sheets: a header (the report's title and the job; its group, the page's value and
/// the page number), then its table as columns of text, as many rows as fit, on as many sheets
/// as it takes. Columns are as wide as their widest entry over the whole report, so they line
/// up from sheet to sheet; a report too wide for portrait turns landscape.
pub fn layout(r: &Report, out: &Output, group: &str, shop: &Shop) -> Vec<SheetPlan> {
    let cap = shop.reports["cap_mm"].as_f64().unwrap_or(2.5).max(MIN_CAP);
    let (title_cap, m, gap) = ((cap * 1.8).max(MIN_CAP), 12.0, cap * 2.0);
    let pitch = LINE * cap;
    let mut widths: Vec<usize> = out.headings.iter().map(|h| h.chars().count()).collect();
    for (_, rows) in &out.pages {
        for row in rows {
            for (w, c) in widths.iter_mut().zip(row) {
                *w = (*w).max(c.chars().count());
            }
        }
    }
    let table_w: f64 = widths.iter().map(|w| *w as f64 * cap * CHAR).sum::<f64>() + gap * (widths.len().max(1) - 1) as f64;
    let (portrait, size) = paper(&r.paper);
    let landscape = table_w > portrait[0] - 2.0 * m;
    let [w, h] = if landscape { [portrait[1], portrait[0]] } else { portrait };
    let top = h - m;
    let header = title_cap * LINE + cap * LINE + 4.0;
    let per_sheet = (((top - header - m) / pitch).floor() as usize).saturating_sub(1).max(1);
    let title = r.title.to_uppercase();
    let mut plans = Vec::new();
    for (page, rows) in &out.pages {
        let chunks: Vec<&[Vec<String>]> = rows.chunks(per_sheet).collect();
        for (k, chunk) in chunks.iter().enumerate() {
            let mut name = format!("{} {}", r.tag, title);
            if !page.is_empty() {
                name = format!("{name} - {}", page.to_uppercase());
            }
            if chunks.len() > 1 {
                name = format!("{name} ({} OF {})", k + 1, chunks.len());
            }
            let note = |at: [f64; 2], cap: f64, align: &str, content: Value| {
                json!({"at": [(at[0] * 100.0).round() / 100.0, (at[1] * 100.0).round() / 100.0],
                    "align": align, "cap_mm": cap, "content": content})
            };
            let mut notes = vec![
                note(hang([m, top], 1, title_cap), title_cap, "left", json!(format!("{} {}", r.tag, title))),
                note(hang([w - m, top], 1, cap), cap, "right", json!([{"field": {"source": "drawing", "key": "properties.project"}},
                    {"text": "  "}, {"field": {"source": "drawing", "key": "properties.description"}}])),
            ];
            let second = top - title_cap * LINE;
            let mut left = group.to_uppercase();
            if let (Some(by), false) = (&r.page_by, page.is_empty()) {
                left = format!("{left} - {}: {}", by.trim_end_matches("_name").replace('_', " ").to_uppercase(), page.to_uppercase());
            }
            notes.push(note(hang([m, second], 1, cap), cap, "left", json!(left)));
            if chunks.len() > 1 {
                notes.push(note(hang([w - m, second], 1, cap), cap, "right", json!(format!("PAGE {} OF {}", k + 1, chunks.len()))));
            }
            let table_top = top - header;
            let mut x = m;
            for (i, wide) in widths.iter().enumerate() {
                let mut col = vec![out.headings[i].clone()];
                col.extend(chunk.iter().map(|row| row.get(i).cloned().unwrap_or_default()));
                // a column with nothing in it still holds its place
                let text = col.iter().map(|s| if s.is_empty() { " ".to_string() } else { s.clone() }).collect::<Vec<_>>().join("\n");
                notes.push(note(hang([x, table_top], col.len(), cap), cap, "left", json!(text)));
                x += *wide as f64 * cap * CHAR + gap;
            }
            plans.push(SheetPlan { name, size: size.clone(), landscape, notes });
        }
    }
    plans
}

/// A file name from a job number and a report: nothing a folder name can't hold.
fn file_name(job: &str, r: &Report) -> String {
    let raw = match job.trim().is_empty() {
        true => format!("{} {}", r.tag, r.title),
        false => format!("{} {} {}", job.trim(), r.tag, r.title),
    };
    raw.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect::<String>() + ".csv"
}

/// The Reports entry: prints every report of the group chosen (or the one report named).
pub fn reports(params: &Value, shop: &Shop, run: &mut Run) -> Result<Value, String> {
    let all = groups(shop)?;
    let group_name = params["group"].as_str().unwrap_or("Panel Stock");
    let typed = params["report"].as_str().unwrap_or("").trim();
    // the text field takes a report's tag, or a group's name (a shop's own group, which the
    // dialog's list can't hold)
    let (group_name, only) = match all.iter().find(|g| !typed.is_empty() && g.name.eq_ignore_ascii_case(typed)) {
        Some(g) => (g.name.as_str(), String::new()),
        None => (group_name, typed.to_uppercase()),
    };
    let group = (all.iter())
        .find(|g| g.name.eq_ignore_ascii_case(group_name))
        .ok_or(format!("no report group `{group_name}`: {}", all.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", ")))?;
    let tags: Vec<String> = match only.is_empty() {
        true => group.reports.clone(),
        false => vec![only],
    };
    if tags.is_empty() {
        return Err(format!("the {} group has no reports in it", group.name));
    }
    // the definitions: the plugin's, then the shop's own from reports/<TAG>.json
    let system = report::system();
    let mut defs: Vec<Report> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for tag in &tags {
        if let Some(r) = system.iter().find(|r| r.tag == *tag) {
            defs.push(r.clone());
            continue;
        }
        let path = format!("reports/{tag}.json");
        match run("_read_shop", json!({"path": path})) {
            Ok(text) => defs.push(Report::parse(text.as_str().unwrap_or_default()).map_err(|e| format!("{path}: {e}"))?),
            Err(e) => problems.push(format!("{tag}: not one of the plugin's reports, and {path} could not be read from your shop folder ({e})")),
        }
    }
    let which = params["cabinets"].as_str().unwrap_or("all");
    let selection = match which {
        "selected" => run("selection.get", json!({"detail": false}))?,
        _ => Value::Null,
    };
    // a design of bought parts alone (no Woodwork cabinets) still has a hardware list
    let hardware = defs.iter().any(|r| r.table == "hardware");
    let (l, no_cabinets) = match crate::plan::read(run) {
        Ok(l) => (l, None),
        Err(e) if hardware && e.starts_with("no Woodwork cabinets") => (crate::plan::layout(Vec::new(), None), Some(e)),
        Err(e) => return Err(e),
    };
    let bought = match hardware {
        true => Some(crate::bought::read(&l, shop, run)?),
        false => None,
    };
    if let (Some(e), true) = (no_cabinets, bought.as_ref().is_none_or(|b| b.counts.is_empty())) {
        return Err(e);
    }
    let picked: Option<Vec<i64>> = match which {
        "selected" => Some(crate::assembly::chosen(&l, "selected", &selection)?.iter().map(|&i| l.numbers[i] as i64).collect()),
        _ => None,
    };
    let drawing = crate::sheet::open_drawing(run)?;
    let mut data = Data::build(&l, shop, &drawing["properties"], &l.hardware_bodies);
    if let Some(b) = &bought {
        crate::bought::add(&mut data, &l, &b.counts, picked.is_some());
        if b.unread > 0 {
            problems.push(format!("{} components were not checked for SolidParts parts (too many for one run): the hardware list may be short", b.unread));
        }
    }
    let job = drawing["properties"]["project"].as_str().unwrap_or_default().to_string();
    let sheets = drawing["sheets"].as_array().cloned().unwrap_or_default();
    let exists = |name: &str| sheets.iter().any(|s| s["name"] == name);
    // reports always go on sheets of their own, after the last: a template's first sheet holds
    // its title block's notes even with no view on it
    let folder = shop.reports["csv_folder"].as_str().unwrap_or("exports").trim_end_matches(['/', '\\']).to_string();
    let mut calls = 12 + l.cabinets.len() * 2 + defs.len() + bought.as_ref().map_or(0, |b| b.reads + 1);
    let mut done = Vec::new();
    let mut skipped = Vec::new();
    let mut left_out = Vec::new();
    for r in &defs {
        let out = report::run(r, &data, shop, picked.as_deref());
        let rows: usize = out.pages.iter().map(|(_, p)| p.len()).sum();
        let mut entry = json!({"tag": r.tag, "title": r.title, "rows": rows});
        if rows == 0 {
            entry["note"] = json!("nothing in the design for this report");
            done.push(entry);
            continue;
        }
        if r.outputs.iter().any(|o| o == "csv") {
            let path = format!("{folder}/{}", file_name(&job, r));
            let text = report::csv(&out, r.page_by.as_deref());
            calls += 1;
            match run("_write_shop", json!({"path": path, "text": text})) {
                Ok(_) => entry["csv"] = json!(path),
                Err(e) => problems.push(format!("{}: the CSV could not be written to {path} ({e}): the shop folder needs write access", r.tag)),
            }
        }
        if r.outputs.iter().any(|o| o == "pdf" || o == "drawing") {
            let mut made = Vec::new();
            for plan in layout(r, &out, &group.name, shop) {
                if exists(&plan.name) {
                    skipped.push(plan.name);
                    continue;
                }
                if calls + 1 + plan.notes.len() > BUDGET {
                    left_out.push(plan.name);
                    continue;
                }
                let args = json!({"name": plan.name, "size": plan.size, "title_block": null,
                    "orientation": if plan.landscape { "landscape" } else { "portrait" }});
                let added = run("drawing.sheet.add", args)?;
                let sheet = added["sheet"].as_str().ok_or("drawing.sheet.add gave no sheet id")?.to_string();
                for mut n in plan.notes.clone() {
                    n["anchor"] = json!({"sheet": sheet});
                    run("drawing.note.add", n)?;
                }
                calls += 1 + plan.notes.len();
                made.push(plan.name);
            }
            entry["sheets"] = json!(made);
        }
        done.push(entry);
    }
    let mut reply = json!({"group": group.name, "reports": done, "already_there": skipped});
    if !left_out.is_empty() {
        reply["left_out"] = json!(left_out);
        reply["note"] = json!("one run makes a limited number of sheets: run it again for the rest");
    }
    if !problems.is_empty() {
        reply["problems"] = json!(problems);
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn every_group_names_real_reports() {
        let shop = Shop::parse("{}").unwrap();
        let g = groups(&shop).unwrap();
        let names: Vec<&str> = g.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Board Stock", "Panel Stock", "Hardware", "Frame", "Drawer", "Door", "Assembly"]);
        let system: Vec<String> = report::system().into_iter().map(|r| r.tag).collect();
        for g in &g {
            for t in &g.reports {
                assert!(system.contains(t), "{} lists {t}", g.name);
            }
        }
        // a shop changes a group's list and adds its own
        let shop = Shop::parse(r#"{"reports": {"groups": [{"name": "door", "reports": ["DF01", "cal1"]},
            {"name": "Vendor orders", "reports": ["CAL1"]}]}}"#).unwrap();
        let g = groups(&shop).unwrap();
        assert_eq!(g[5].reports, ["DF01", "CAL1"]);
        assert_eq!(g.last().unwrap().name, "Vendor orders");
        assert!(groups(&Shop::parse(r#"{"reports": {"groups": [{"reports": []}]}}"#).unwrap()).is_err());
    }

    #[test]
    fn sorts_board_from_panel_stock() {
        let shop = Shop::parse("{}").unwrap();
        assert_eq!(report::stock("3/4 Prefinished Maple Plywood", &shop), "panel");
        assert_eq!(report::stock("White Melamine", &shop), "panel");
        assert_eq!(report::stock("", &shop), "panel");
        assert_eq!(report::stock("Hard Maple", &shop), "board");
        let shop = Shop::parse(r#"{"reports": {"panel_materials": ["Maple Veneer"], "board_materials": ["Poplar ply"]}}"#).unwrap();
        assert_eq!(report::stock("Maple Veneer", &shop), "panel");
        assert_eq!(report::stock("Poplar Ply", &shop), "board");
        assert_eq!(report::kind("Stile L"), "frames");
        // Woodwork's face frame option names its parts this way
        for p in ["Face frame stile L", "Face frame rail 1", "Face frame mullion 2"] {
            assert_eq!(report::kind(p), "frames", "{p}");
        }
        assert_eq!(report::cut_name("Base", "Base Face frame rail 2", "Face frame rail 2"), "FACE FRAME RAIL");
        assert_eq!(report::stock("Hard Maple", &shop), "board");
        assert_eq!(report::kind("Rail front"), "case");
        assert_eq!(report::kind("Crown"), "moldings");
    }

    #[test]
    fn lays_a_long_list_over_sheets() {
        let shop = Shop::parse("{}").unwrap();
        let r = Report::parse(r#"{"tag": "PS01", "title": "Panel stock cut list", "table": "parts", "page_by": "material_name",
            "columns": ["qty", "length", "width", "name"]}"#).unwrap();
        let rows: Vec<Vec<String>> = (0..120).map(|i| vec!["2".into(), format!("{i}"), "23-5/8".into(), "SIDE".into()]).collect();
        let out = Output { headings: vec!["QTY".into(), "LENGTH".into(), "WIDTH".into(), "PART".into()],
            pages: vec![("3/4 Maple Ply".into(), rows), ("1/4 Ply".into(), vec![vec!["1".into(), "30".into(), "20".into(), "BACK".into()]])] };
        let plans = layout(&r, &out, "Panel Stock", &shop);
        assert_eq!(plans.len(), 4, "{:?}", plans.iter().map(|p| &p.name).collect::<Vec<_>>());
        assert_eq!(plans[0].name, "PS01 PANEL STOCK CUT LIST - 3/4 MAPLE PLY (1 OF 3)");
        assert_eq!(plans[3].name, "PS01 PANEL STOCK CUT LIST - 1/4 PLY");
        assert!(!plans[0].landscape);
        for p in &plans {
            for n in &p.notes {
                let [x, y] = [n["at"][0].as_f64().unwrap(), n["at"][1].as_f64().unwrap()];
                assert!(x >= 12.0 && x <= 215.9 - 12.0 && y > 12.0 && y < 279.4 - 12.0, "{n}");
            }
        }
        // the first sheet's table: the heading and as many rows as fit
        let lines = plans[0].notes.last().unwrap()["content"].as_str().unwrap().lines().count();
        assert!(lines > 40, "{lines}");
        // a wide report turns landscape
        let wide = Output { headings: vec!["X".repeat(90)], pages: vec![(String::new(), vec![vec!["a".into()]])] };
        assert!(layout(&r, &wide, "G", &shop)[0].landscape);
    }

    #[test]
    fn prints_a_group() {
        let comps: Value = serde_json::from_str(include_str!("../fixtures/components.json")).unwrap();
        let measure: Value = serde_json::from_str(include_str!("../fixtures/measure.json")).unwrap();
        let md: BTreeMap<String, Value> = serde_json::from_str(include_str!("../fixtures/metadata.json")).unwrap();
        let mut seen: Vec<(String, Value)> = Vec::new();
        let mut added = 0;
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            seen.push((cmd.to_string(), args.clone()));
            Ok(match cmd {
                "component.list" => comps.clone(),
                "inspect.measure" => measure.clone(),
                "component.metadata" => md.get(args["component"].as_str().unwrap()).cloned().unwrap_or(json!({})),
                "drawing.list" => json!({"drawings": [{"id": "d", "open": true}]}),
                "drawing.inspect" => json!({"id": "d", "properties": {"project": "1001", "description": "KITCHEN"},
                    "sheets": [{"id": "s1", "name": "Sheet 1", "size_mm": [431.8, 279.4], "views": []}]}),
                "drawing.sheet.add" => { added += 1; json!({"sheet": format!("n{added}")}) }
                "_write_shop" => return Err("no write access".into()),
                _ => json!({}),
            })
        };
        let shop = Shop::parse("{}").unwrap();
        let out = reports(&json!({"group": "Drawer"}), &shop, &mut run).unwrap();
        // a group that is not there says which are
        assert!(reports(&json!({"group": "Nope"}), &shop, &mut run).unwrap_err().contains("Board Stock"));
        // a shop's own group is typed in by name; one report by its tag
        let own = Shop::parse(r#"{"reports": {"groups": [{"name": "Vendor orders", "reports": ["DR01", "HW01"]}]}}"#).unwrap();
        let v = reports(&json!({"group": "Door", "report": "vendor orders"}), &own, &mut run).unwrap();
        assert_eq!(v["group"], "Vendor orders");
        assert_eq!(v["reports"].as_array().unwrap().len(), 2);
        let one = reports(&json!({"group": "Door", "report": "dl01"}), &own, &mut run).unwrap();
        assert_eq!(one["reports"][0]["tag"], "DL01");
        assert_eq!(out["group"], "Drawer");
        let tags: Vec<&str> = out["reports"].as_array().unwrap().iter().map(|r| r["tag"].as_str().unwrap()).collect();
        assert_eq!(tags, ["DB01", "DL01", "RO01"]);
        // the test kitchen has drawers and no rollouts
        assert!(out["reports"][1]["rows"].as_u64().unwrap() >= 1, "{out}");
        assert_eq!(out["reports"][2]["rows"], 0);
        // every report gets sheets of its own; a CSV that can't be written is a problem, not a failure
        assert_eq!(seen.iter().filter(|(c, _)| c == "drawing.sheet.set").count(), 0);
        assert!(out["problems"][0].as_str().unwrap().contains("exports/1001 DB01 Drawer cut list.csv"), "{out}");
        let notes: Vec<&str> = seen.iter().filter(|(c, _)| c == "drawing.note.add").filter_map(|(_, a)| a["content"].as_str()).collect();
        assert!(notes.iter().any(|n| n.starts_with("QTY\n")), "{notes:?}");
        assert!(notes.contains(&"DL01 DRAWER LIST"), "{notes:?}");
        assert!(seen.iter().all(|(c, a)| c != "drawing.note.add" || a["anchor"]["sheet"].is_string()));
        assert!(seen.len() < 256);
    }
}
