//! Axo sheets: a colour isometric view, filling a sheet of its own, for each wall run of
//! cabinets; for a design with no Woodwork cabinets, for each major assembly. Views of the
//! model itself, shaded in its materials' colours, so they follow it.

use crate::elevations::{right_of, round, walls, Wall};
use crate::plan::{self, union, Box3, Layout};
use crate::shop::Shop;
use crate::{assembly, general, Run};
use serde_json::{json, Value};

/// The scale a view is measured at, before it is drawn to fill the sheet.
const TRIAL: f64 = 10.0;
/// Anything this close to a run (mm, in plan) is drawn with it: a counter, a filler, a kick.
/// What is farther from every run goes with the nearest.
const TOUCHING: f64 = 100.0;
/// Room under the picture for its name, mm.
const TITLE: f64 = 22.0;

/// One sheet's picture: its name, the way it is looked at and what it leaves out.
#[derive(Debug)]
pub struct Picture {
    pub name: String,
    pub view: &'static str,
    /// Arguments that pick what is drawn: `source`, `hide`, `hide_bodies`.
    pub shows: Value,
}

/// Looking at a face that looks `front` (on the plan), from its right or its left.
fn iso(front: [f64; 2], left: bool) -> &'static str {
    let r = right_of(front);
    let s = if left { -1.0 } else { 1.0 };
    match (front[0] + s * r[0] > 0.0, front[1] + s * r[1] > 0.0) {
        (true, false) => "iso_front_right",
        (false, false) => "iso_front_left",
        (true, true) => "iso_back_right",
        (false, true) => "iso_back_left",
    }
}

/// The gap between two boxes on the plan, mm.
fn gap(a: &Box3, b: &Box3) -> f64 {
    let d = [0, 1].map(|i| (a[0][i] - b[1][i]).max(b[0][i] - a[1][i]).max(0.0));
    d[0].hypot(d[1])
}

/// Which walls a thing that is no cabinet is drawn with: every one it touches, else the nearest.
fn belongs(thing: &Box3, walls: &[Vec<Box3>]) -> Vec<usize> {
    let far: Vec<f64> = (walls.iter()).map(|w| w.iter().map(|c| gap(thing, c)).fold(f64::MAX, f64::min)).collect();
    let near = far.iter().copied().fold(f64::MAX, f64::min);
    (0..walls.len()).filter(|&i| far[i] <= TOUCHING.max(near)).collect()
}

/// Which end to look from, unless asked: the left when a corner cabinet ends the run on the
/// right, where its return would stand in front of the run.
fn from_left(l: &Layout, w: &Wall) -> bool {
    let r = right_of(w.front);
    let along = |c: &plan::Cabinet| {
        union(c.bodies.iter().map(|b| b.1))
            .map(|b| plan::dot([(b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0], r))
    };
    let all: Vec<(bool, f64)> = (l.cabinets.iter())
        .filter(|c| w.occurrences.contains(&c.occurrence))
        .filter_map(|c| Some((c.entry == "corner", along(c)?)))
        .collect();
    let lo = all.iter().map(|a| a.1).fold(f64::MAX, f64::min);
    let hi = all.iter().map(|a| a.1).fold(f64::MIN, f64::max);
    let ends = |x: f64| all.iter().any(|a| a.0 && (a.1 - x).abs() < 1.0);
    ends(hi) && !ends(lo)
}

/// A picture for each wall run: its cabinets, and whatever else stands with them.
pub fn runs(l: &Layout, ws: &[Wall], model: &general::Model, left: Option<bool>) -> Vec<Picture> {
    let boxes: Vec<Vec<Box3>> = (ws.iter())
        .map(|w| {
            (l.cabinets.iter())
                .filter(|c| w.occurrences.contains(&c.occurrence))
                .filter_map(|c| union(c.bodies.iter().map(|b| b.1)))
                .collect()
        })
        .collect();
    let mut hide: Vec<Vec<Value>> = vec![Vec::new(); ws.len()];
    let mut hide_bodies: Vec<Vec<Value>> = vec![Vec::new(); ws.len()];
    // the hardware definitions are never part of the picture
    if let Some(h) = l.hardware {
        hide.iter_mut().for_each(|v| v.push(json!([h])));
    }
    for (k, w) in ws.iter().enumerate() {
        for c in l.cabinets.iter().filter(|c| !w.occurrences.contains(&c.occurrence)) {
            hide[k].push(json!([c.occurrence]));
        }
    }
    let other = |top: u64| Some(top) != l.hardware && l.cabinets.iter().all(|c| c.occurrence != top);
    for item in &model.items {
        for &top in item.occurrences.iter().filter(|o| other(**o)) {
            let Some(b) = union(item.all.iter().filter(|b| b.path.first() == Some(&top)).map(|b| b.bbox)) else { continue };
            let with = belongs(&b, &boxes);
            for k in (0..ws.len()).filter(|k| !with.contains(k)) {
                hide[k].push(json!([top]));
            }
        }
        // bodies of the design itself, one by one
        for body in item.all.iter().filter(|b| b.path.is_empty()) {
            let with = belongs(&body.bbox, &boxes);
            for k in (0..ws.len()).filter(|k| !with.contains(k)) {
                hide_bodies[k].push(json!({"body": body.name}));
            }
        }
    }
    (ws.iter().zip(hide.into_iter().zip(hide_bodies)))
        .map(|(w, (hide, hide_bodies))| {
            let mut shows = json!({});
            if !hide.is_empty() {
                shows["hide"] = json!(hide);
            }
            if !hide_bodies.is_empty() {
                shows["hide_bodies"] = json!(hide_bodies);
            }
            Picture { name: w.name.clone(), view: iso(w.front, left.unwrap_or_else(|| from_left(l, w))), shows }
        })
        .collect()
}

/// A picture for each component made of two parts or more, else one of the whole design.
pub fn assemblies(model: &general::Model, left: bool) -> Vec<Picture> {
    let view = if left { "iso_front_left" } else { "iso_front_right" };
    let found: Vec<Picture> = (model.items.iter())
        .filter(|i| !i.occurrences.is_empty() && i.bodies.len() > 1)
        .map(|i| Picture {
            name: general::label(&i.name),
            view,
            shows: json!({"source": {"occurrences": [[i.occurrences[0]]]}}),
        })
        .collect();
    match found.is_empty() {
        true => vec![Picture { name: String::new(), view, shows: json!({}) }],
        false => found,
    }
}

/// The room on a sheet of `size` for the picture: [x0, y0, x1, y1], clear of the title strip
/// and of the name under it.
fn room(shop: &Shop, size: [f64; 2]) -> [f64; 4] {
    let p = assembly::Page::for_sheet(shop, size, false);
    [p.margin + 5.0, p.margin + TITLE, size[0] - p.margin - p.strip - 5.0, size[1] - p.margin - 5.0]
}

/// The Axo sheets entry.
pub fn axo(params: &Value, shop: &Shop, run: &mut Run) -> Result<Value, String> {
    let left = match params["from"].as_str() {
        Some("left") => Some(true),
        Some("right") => Some(false),
        _ => None,
    };
    let layout = match plan::read(run) {
        Ok(l) => Some(l),
        Err(e) if e.starts_with("no Woodwork cabinets") => None,
        Err(e) => return Err(e),
    };
    let model = general::read(run)?;
    let pictures = match &layout {
        Some(l) => runs(l, &walls(l), &model, left),
        None => assemblies(&model, left == Some(true)),
    };
    let drawing = crate::sheet::open_drawing(run)?;
    let mut sheets = drawing["sheets"].as_array().cloned().unwrap_or_default();
    let last = sheets.last().ok_or("the open drawing has no sheet")?;
    let size = [last["size_mm"][0].as_f64().unwrap_or(914.4), last["size_mm"][1].as_f64().unwrap_or(609.6)];
    let [x0, y0, x1, y1] = room(shop, size);
    let at = [round((x0 + x1) / 2.0), round((y0 + y1) / 2.0)];
    let (mut made, mut skipped) = (Vec::new(), Vec::new());
    for p in pictures {
        let words = format!("AXO {}", p.name).trim().to_string();
        if let Some(old) = crate::sheet::has_sheet(&sheets, &words) {
            skipped.push(old);
            continue;
        }
        let mut view = json!({"view": p.view, "scale": format!("1:{TRIAL}"), "position_mm": at});
        for (k, v) in p.shows.as_object().into_iter().flatten() {
            view[k] = v.clone();
        }
        let measured = run("drawing.view.snapshot", view.clone())?;
        let side = |k: usize| {
            let (hi, lo) = (measured["boundary_mm"]["max"][k].as_f64(), measured["boundary_mm"]["min"][k].as_f64());
            hi.zip(lo).map(|(hi, lo)| hi - lo).ok_or("drawing.view.snapshot gave no size")
        };
        // as large as the sheet takes: a picture, not to a shop scale
        let n = (TRIAL * (side(0)? / (x1 - x0)).max(side(1)? / (y1 - y0))).ceil().max(1.0);
        let number = crate::sheet::number_text(crate::sheet::next_number(&sheets));
        let name = format!("{number} {words}");
        // thin lines, so they don't swamp the colours
        let sheet = run("drawing.sheet.add", json!({"name": name, "line_group": "0.25"}))?["sheet"]
            .as_str()
            .ok_or("drawing.sheet.add gave no sheet id")?
            .to_string();
        sheets.push(json!({"name": name}));
        view["sheet"] = json!(sheet);
        view["scale"] = json!(format!("1:{n}"));
        view["visual_style"] = json!("shaded_visible");
        view["tangent_edges"] = json!("hide");
        run("drawing.view.base", view)?;
        run("drawing.note.add", crate::sheet::number_note(shop, &sheet, &number))?;
        let title = format!("{} AXONOMETRIC", p.name).trim().to_string();
        for (text, cap, up) in [(title.as_str(), 5.0, 14.0), ("NOT TO SCALE", 3.0, 7.0)] {
            run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": [round(x0), round(y0 - TITLE + up)],
                "align": "left", "cap_mm": cap, "content": text}))?;
        }
        made.push(json!({"sheet": sheet, "name": name, "scale": format!("1:{n}")}));
    }
    let mut message = format!("Drew {} axo sheet(s).", made.len());
    if !skipped.is_empty() {
        message += &format!(" Already there: {}.", skipped.join(", "));
    }
    Ok(json!({"sheets": made, "skipped": skipped, "message": message}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::tests::kitchen_pub as kitchen;

    #[test]
    fn each_wall_hides_the_others_cabinets() {
        let l = kitchen();
        let ws = walls(&l);
        let model = general::Model { items: Vec::new(), placed: Vec::new() };
        let p = runs(&l, &ws, &model, None);
        assert_eq!(p.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["BACK WALL", "RIGHT WALL"]);
        assert_eq!((p[0].view, p[1].view), ("iso_front_left", "iso_front_left"));
        for (k, w) in ws.iter().enumerate() {
            let hidden: Vec<u64> = p[k].shows["hide"].as_array().unwrap().iter().filter_map(|h| h[0].as_u64()).collect();
            assert!(w.occurrences.iter().all(|o| !hidden.contains(o)));
        }
    }

    #[test]
    fn a_thing_goes_with_the_runs_it_touches_else_the_nearest() {
        let wall = |x: f64, y: f64| vec![[[x, y, 0.0], [x + 1000.0, y + 600.0, 900.0]]];
        let walls = [wall(0.0, 0.0), wall(1000.0, -1600.0)];
        let at = |x: f64, y: f64| [[x, y, 0.0], [x + 100.0, y + 100.0, 100.0]];
        assert_eq!(belongs(&at(10.0, 10.0), &walls), [0]);
        assert_eq!(belongs(&[[900.0, -1100.0, 0.0], [1100.0, 50.0, 40.0]], &walls), [0, 1]);
        assert_eq!(belongs(&at(3000.0, -1500.0), &walls), [1]);
    }
}
