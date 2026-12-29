//! Plan and elevations for a design with no Woodwork cabinets: doors, tables, stair treads,
//! anything modelled as components. Each component placed in the design is one item (copies of
//! it share a number and an elevation); bodies outside any component are one item together.
//! The plan is a top view with the items numbered and listed; each item's elevations are its
//! broad face and its side, with overall width, depth and height.

use crate::elevations::{lay_out, round};
use crate::plan::{union, Box3};
use crate::shop::Shop;
use crate::{fmt, Run};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Items drawn on one elevation sheet.
const PER_SHEET: usize = 6;

/// SolidCraft stops a plugin after 256 calls, and a sheet of six items takes about a hundred.
const CALLS: usize = 256;
const SHEET_CALLS: usize = 110;

#[derive(Debug, Clone)]
pub struct Body {
    /// The body's own name, without the placement measure writes after a copy's.
    pub name: String,
    /// Occurrence ids from the top to the body's component; empty for a body of the design.
    pub path: Vec<u64>,
    /// Whether nothing on that path turns it, so its own faces point the way the model's axes do.
    square: bool,
    /// How far the path moves it.
    shift: [f64; 3],
    pub bbox: Box3,
    faces: u64,
}

#[derive(Debug)]
pub struct Item {
    pub name: String,
    /// The top placements that are this item; empty for the design's own bodies.
    pub occurrences: Vec<u64>,
    /// The first placement's bodies: what is drawn and dimensioned.
    pub bodies: Vec<Body>,
    /// Every placement's bodies, for the plan.
    pub all: Vec<Body>,
}

impl Item {
    pub fn qty(&self) -> usize {
        self.occurrences.len().max(1)
    }
    pub fn size(&self) -> [f64; 3] {
        union(self.bodies.iter().map(|b| b.bbox)).map_or([0.0; 3], |b| [0, 1, 2].map(|i| b[1][i] - b[0][i]))
    }
}

pub struct Model {
    pub items: Vec<Item>,
    /// Every top placement, to hide when the design's own bodies are drawn alone.
    pub placed: Vec<u64>,
}

struct Occurrence {
    id: u64,
    name: String,
    component: u64,
    parent: u64,
    square: bool,
    shift: [f64; 3],
}

fn bbox(v: &Value) -> Option<Box3> {
    let p = |k: &str| Some([v[k][0].as_f64()?, v[k][1].as_f64()?, v[k][2].as_f64()?]);
    Some([p("min")?, p("max")?])
}

/// Reads the design's items.
pub fn read(run: &mut Run) -> Result<Model, String> {
    let tree = run("component.list", json!({}))?;
    let measure = run("inspect.measure", json!({}))?;
    let mut components: BTreeMap<u64, (String, Vec<String>)> = BTreeMap::new();
    let mut occurrences: Vec<Occurrence> = Vec::new();
    for c in tree["components"].as_array().into_iter().flatten() {
        let Some(id) = c["id"].as_u64() else { continue };
        let bodies = c["bodies"].as_array().into_iter().flatten().filter_map(|b| b.as_str().map(String::from)).collect();
        components.insert(id, (c["name"].as_str().unwrap_or_default().to_string(), bodies));
        for o in c["occurrences"].as_array().into_iter().flatten() {
            let (Some(oid), Some(parent)) = (o["id"].as_u64(), o["parent"].as_u64()) else { continue };
            let t = &o["transform"];
            let at = |i: usize, j: usize| t[i][j].as_f64().unwrap_or(if i == j { 1.0 } else { 0.0 });
            occurrences.push(Occurrence {
                id: oid,
                name: o["name"].as_str().unwrap_or_default().to_string(),
                component: id,
                parent,
                square: (0..3).all(|i| (0..3).all(|j| (at(i, j) - f64::from(u8::from(i == j))).abs() < 1e-6)),
                shift: [0, 1, 2].map(|j| at(3, j)),
            });
        }
    }
    // the path of occurrences to a component's first placement
    let first = |component: u64| {
        let mut chain: Vec<&Occurrence> = Vec::new();
        let mut at = component;
        while at != 0 && chain.len() < 16 {
            let Some(o) = occurrences.iter().find(|o| o.component == at) else { break };
            chain.insert(0, o);
            at = o.parent;
        }
        chain
    };
    // the chain a copy's suffix names: "Table:2/Leg:3"
    let named = |suffix: &str| {
        let mut chain: Vec<&Occurrence> = Vec::new();
        let mut parent = 0;
        for part in suffix.split('/') {
            let o = occurrences.iter().find(|o| o.name == part && o.parent == parent)?;
            chain.push(o);
            parent = o.component;
        }
        Some(chain)
    };
    let mut found: Vec<(Body, Option<(u64, u64)>)> = Vec::new();
    for b in measure["bodies"].as_array().into_iter().flatten() {
        let (Some(full), Some(bx)) = (b["name"].as_str(), bbox(&b["bbox"])) else { continue };
        // the placement may have brackets of its own ("Stud (2):3"), so try each opening one
        let copy = full.strip_suffix(')').and_then(|s| {
            s.match_indices(" (").find_map(|(i, _)| named(&s[i + 2..]).map(|chain| (s[..i].to_string(), chain)))
        });
        let (name, chain) = match copy {
            Some(c) => c,
            None => {
                let owner = components.iter().find(|(id, (_, bodies))| **id != 0 && bodies.iter().any(|n| n == full));
                (full.to_string(), owner.map_or_else(Vec::new, |(id, _)| first(*id)))
            }
        };
        let body = Body {
            name,
            path: chain.iter().map(|o| o.id).collect(),
            square: chain.iter().all(|o| o.square),
            shift: [0, 1, 2].map(|i| chain.iter().map(|o| o.shift[i]).sum()),
            bbox: bx,
            faces: b["faces"].as_u64().unwrap_or(0),
        };
        found.push((body, chain.first().map(|o| (o.component, o.id))));
    }
    let mut items: Vec<(u64, Item)> = Vec::new();
    for (body, top) in found {
        let (component, occurrence) = top.unwrap_or((0, 0));
        let item = match items.iter().position(|(c, _)| *c == component) {
            Some(i) => &mut items[i].1,
            None => {
                let name = components.get(&component).map(|c| c.0.clone()).unwrap_or_default();
                items.push((component, Item { name, occurrences: Vec::new(), bodies: Vec::new(), all: Vec::new() }));
                &mut items.last_mut().unwrap().1
            }
        };
        if occurrence != 0 && !item.occurrences.contains(&occurrence) {
            item.occurrences.push(occurrence);
        }
        if item.occurrences.first().is_none_or(|&o| o == occurrence) {
            item.bodies.push(body.clone());
        }
        item.all.push(body);
    }
    let items: Vec<Item> = items.into_iter().map(|(_, i)| i).collect();
    if items.is_empty() {
        return Err("there is nothing in the design to draw".into());
    }
    let placed = occurrences.iter().filter(|o| o.parent == 0).map(|o| o.id).collect();
    Ok(Model { items, placed })
}

/// How to dimension `bodies` along model axis `axis`, as `drawing.dimension.add`'s kind: the
/// body that spans the whole extent, else the flat faces at its two ends. None when neither is
/// there to hold (the sizes are written under the view all the same).
fn span(bodies: &[&Body], axis: usize, direction: &str, faces: &mut BTreeMap<String, Value>, run: &mut Run)
    -> Result<Option<Value>, String> {
    let Some(all) = union(bodies.iter().map(|b| b.bbox)) else { return Ok(None) };
    let (lo, hi) = (all[0][axis], all[1][axis]);
    let with_path = |mut v: Value, path: &[u64]| {
        if !path.is_empty() {
            v["path"] = json!(path);
        }
        v
    };
    if let Some(b) = bodies.iter().find(|b| (b.bbox[0][axis] - lo).abs() < 0.01 && (b.bbox[1][axis] - hi).abs() < 0.01) {
        return Ok(Some(json!({"overall": with_path(json!({"body": b.name, "direction": direction}), &b.path)})));
    }
    let mut ends = Vec::new();
    for (end, sign) in [(lo, -1.0), (hi, 1.0)] {
        let mut hit = None;
        for b in bodies.iter().filter(|b| b.square && b.faces <= MAX_FACES && (b.bbox[usize::from(sign > 0.0)][axis] - end).abs() < 0.01) {
            if !faces.contains_key(&b.name) {
                faces.insert(b.name.clone(), run("model.faces", json!({"body": b.name}))?);
            }
            hit = (faces[&b.name]["faces"].as_array().into_iter().flatten())
                .find(|f| {
                    f["surface_type"] == "plane"
                        && f["plane_normal"][axis].as_f64().is_some_and(|n| (n - sign).abs() < 1e-6)
                        && f["point"][axis].as_f64().is_some_and(|p| (p + b.shift[axis] - end).abs() < 0.01)
                })
                .and_then(|f| f["index"].as_u64())
                .map(|i| with_path(json!({"body": b.name, "index": i}), &b.path));
            if hit.is_some() {
                break;
            }
        }
        match hit {
            Some(h) => ends.push(h),
            None => return Ok(None),
        }
    }
    Ok(Some(json!({"faces": {"a": ends[0], "b": ends[1], "direction": direction}})))
}

fn inch_format(mut d: Value, shop: &Shop, drawing: &Value) -> Value {
    if shop.units == "in" && drawing["units"]["fixed"]["unit"] == "in" && [2, 4, 8, 16, 32, 64].contains(&shop.fraction) {
        d["length_format"] = json!("fractional_inch");
        d["fraction_denominator"] = json!(shop.fraction);
    }
    d
}

/// Adds a dimension the model can hold. A shape SolidCraft can't bound that way (a slanted
/// post's end) is left undimensioned: the schedule still gives its size.
fn add_dimension(d: Value, run: &mut Run) -> bool {
    let mut trial = d.clone();
    trial["dry_run"] = json!(true);
    run("drawing.dimension.add", trial).is_ok() && run("drawing.dimension.add", d).is_ok()
}

fn length(mm: f64, shop: &Shop) -> String {
    fmt::length(mm, "mm", &shop.units, shop.fraction)
}

/// The tallest a part drawn from above can be: a top, a tread, a panel laid flat.
const FLAT: f64 = 150.0;

/// A part with more faces than this can't be read back: SolidCraft caps what a plugin is told.
const MAX_FACES: u64 = 800;

/// The longest an item's name is written: past it, names run into their neighbours.
const NAME: usize = 32;

pub fn label(name: &str) -> String {
    short(&if name.is_empty() { "PARTS".into() } else { name.to_uppercase() }, NAME)
}

fn short(name: &str, max: usize) -> String {
    match name.chars().count() > max {
        true => format!("{}...", name.chars().take(max - 3).collect::<String>().trim_end_matches(['.', ' '])),
        false => name.into(),
    }
}

/// The plan: a top view on the first sheet, the items numbered, the overall size and a schedule.
pub fn plan(params: &Value, shop: &Shop, drawing: &Value, sheet: &str, run: &mut Run) -> Result<Value, String> {
    if (drawing["sheets"].as_array().into_iter().flatten())
        .any(|s| s["id"] == sheet && s["views"].as_array().is_some_and(|v| !v.is_empty()))
    {
        return Err("the first sheet already has a view on it: delete it to draw the plan again".into());
    }
    let model = read(run)?;
    let size = (drawing["sheets"].as_array().into_iter().flatten().find(|s| s["id"] == sheet))
        .map(|s| [s["size_mm"][0].as_f64().unwrap_or(914.4), s["size_mm"][1].as_f64().unwrap_or(609.6)])
        .unwrap_or([914.4, 609.6]);
    let bodies: Vec<&Body> = model.items.iter().flat_map(|i| i.all.iter()).collect();
    let all = union(bodies.iter().map(|b| b.bbox)).ok_or("there is nothing in the design to draw")?;
    let asked = match params["scale"].as_str() {
        Some(s) if !s.trim().is_empty() => s.trim(),
        _ => shop.plan_scale.as_str(),
    };
    let mut n = fmt::scale_n(asked)?;
    // at that scale, or a smaller one when it would not fit the plan's half of the sheet
    let room = [size[0] * 0.55, size[1] * 0.6];
    let need = ((all[1][0] - all[0][0]) / room[0]).max((all[1][1] - all[0][1]) / room[1]);
    if need > n {
        n = need.ceil();
    }
    // where the shop's plan goes, unless this paper is too small for that
    let half = [(all[1][0] - all[0][0]) / n / 2.0, (all[1][1] - all[0][1]) / n / 2.0];
    let fits = (0..2).all(|k| shop.plan_at[k] - half[k] >= 25.0 && shop.plan_at[k] + half[k] <= size[k] - 25.0);
    let mut at = if fits { shop.plan_at } else { [round(size[0] * 0.35), round(size[1] * 0.58)] };
    // the schedule, moved in from the paper's edge as far as it needs
    let mut cols: [Vec<String>; 4] = [vec!["NO".into()], vec!["ITEM".into()], vec!["QTY".into()], vec!["W x D x H".into()]];
    for (i, item) in model.items.iter().enumerate() {
        cols[0].push((i + 1).to_string());
        cols[1].push(label(&item.name));
        cols[2].push(item.qty().to_string());
        cols[3].push(item.size().map(|v| length(v, shop)).join(" x "));
    }
    let widths = cols.clone().map(|col| {
        col.iter().map(|t| t.chars().count()).max().unwrap_or(0) as f64 * shop.schedule_cap * 0.88 + shop.schedule_cap * 2.5
    });
    let width: f64 = widths.iter().sum();
    let on = shop.schedule_at[0] < size[0] * 0.85 && shop.schedule_at[1] < size[1] - 15.0;
    let [x, y] = if on { shop.schedule_at } else { [size[0] * 0.66, size[1] - 40.0] };
    let x = x.min(size[0] - 15.0 - width).max(15.0);
    // a note is placed by its middle: a long list comes down until its head is on the paper
    let height = cols[0].len() as f64 * shop.schedule_cap * 1.7;
    let y = y.min(size[1] - 15.0 - height / 2.0);
    let with_schedule = params["schedule"].as_bool().unwrap_or(true);
    if with_schedule && at[0] + half[0] + 15.0 > x {
        // the plan goes under the schedule when it is too wide to sit beside it
        let bottom = y - height / 2.0;
        at[1] = round(at[1].min(bottom - 20.0 - half[1]).max(half[1] + 60.0));
    }
    let view = run("drawing.view.base", json!({"sheet": sheet, "view": "top", "scale": format!("1:{n}"), "position_mm": at}))?;
    let id = view["view"].as_str().ok_or("drawing.view.base gave no view id")?.to_string();
    let centre = [(all[0][0] + all[1][0]) / 2.0, (all[0][1] + all[1][1]) / 2.0];
    let mut spots = Vec::new();
    for (i, item) in model.items.iter().enumerate() {
        let mut seen: Vec<&[u64]> = Vec::new();
        for first in &item.all {
            let top: &[u64] = &first.path[..first.path.len().min(1)];
            if seen.contains(&top) {
                continue;
            }
            seen.push(top);
            let own = union(item.all.iter().filter(|b| b.path.first() == top.first()).map(|b| b.bbox)).unwrap_or(all);
            let mut at = [0, 1].map(|k| round(((own[0][k] + own[1][k]) / 2.0 - centre[k]) / n));
            // a thin item (a door seen from above) has its number just over it, clear of its lines
            if (own[1][1] - own[0][1]) / n < shop.label_cap * 2.0 {
                at[1] = round((own[1][1] - centre[1]) / n + 1.5);
            }
            // things inside one another (a frame in its headboard) have their numbers side by side
            while spots.iter().any(|s: &[f64; 2]| (s[0] - at[0]).abs() < shop.label_cap * 2.0 && (s[1] - at[1]).abs() < shop.label_cap) {
                at[0] += shop.label_cap * 2.5;
            }
            spots.push(at);
            run("drawing.note.add", json!({"anchor": {"view": id}, "at": at, "content": (i + 1).to_string(),
                "cap_mm": shop.label_cap, "align": "centre"}))?;
        }
    }
    let mut faces = BTreeMap::new();
    if params["dimensions"].as_bool().unwrap_or(true) {
        for (axis, direction, offset) in [(0, "horizontal", -12.0), (1, "vertical", 12.0)] {
            if let Some(kind) = span(&bodies, axis, direction, &mut faces, run)? {
                add_dimension(inch_format(json!({"view": id, "offset_mm": offset, "kind": kind}), shop, drawing), run);
            }
        }
    }
    let under = [round(view["boundary_mm"]["min"][0].as_f64().unwrap_or(0.0)),
        round(view["boundary_mm"]["min"][1].as_f64().unwrap_or(30.0) - 22.0)];
    run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": under, "align": "left", "cap_mm": 6.0,
        "content": [{"text": "PLAN  \""}, {"field": {"source": "drawing", "key": "properties.description"}}, {"text": "\""}]}))?;
    run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": [under[0], round(under[1] - 8.0)], "align": "left", "cap_mm": 3.5,
        "content": format!("SCALE: {}", fmt::arch_scale(n, &shop.units))}))?;
    if with_schedule {
        let mut x = x;
        for (col, width) in cols.iter().zip(widths) {
            run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": [round(x), round(y)],
                "align": "left", "cap_mm": shop.schedule_cap, "content": col.join("\n")}))?;
            x += width;
        }
    }
    Ok(json!({"view": id, "sheet": sheet, "scale": format!("1:{n}"),
        "items": model.items.iter().map(|i| json!([i.name, i.qty()])).collect::<Vec<_>>()}))
}

/// The elevations: each item's broad face and its side, on sheets of their own.
pub fn elevations(params: &Value, shop: &Shop, drawing: &Value, run: &mut Run) -> Result<Value, String> {
    let used = std::cell::Cell::new(1);
    let mut counted = |id: &str, args: Value| {
        used.set(used.get() + 1);
        run(id, args)
    };
    // one call is the drawing.inspect that read `drawing`, made before this
    let run: &mut Run = &mut counted;
    let model = read(run)?;
    let sheets = drawing["sheets"].as_array().cloned().unwrap_or_default();
    // two views an item, so the elevation sheets say how far the last run got
    let words = crate::sheet::words(&shop.elevation_sheet);
    let done = (sheets.iter())
        .filter(|s| s["name"].as_str().is_some_and(|n| crate::sheet::words(n) == words))
        .map(|s| s["views"].as_array().map_or(0, Vec::len))
        .sum::<usize>()
        / 2;
    if let Some(old) = crate::sheet::has_sheet(&sheets, &shop.elevation_sheet) {
        if done == 0 || done >= model.items.len() {
            return Err(format!("the drawing already has a sheet `{old}`: delete it to draw the elevations again"));
        }
    }
    let last = sheets.last().ok_or("the open drawing has no sheet")?;
    let size = [last["size_mm"][0].as_f64().unwrap_or(914.4), last["size_mm"][1].as_f64().unwrap_or(609.6)];
    let start = match params["scale"].as_str() {
        Some(s) if !s.trim().is_empty() => fmt::scale_n(s.trim())?,
        _ => fmt::scale_n(&shop.elevation_scale)?,
    };
    let dims = params["dimensions"].as_bool().unwrap_or(true);
    let (area, mut next) = crate::sheet::next_number(&sheets);
    let mut faces = BTreeMap::new();
    let mut drawn = Vec::new();
    let mut upto = done;
    for (page, group) in model.items[done..].chunks(PER_SHEET).enumerate() {
        if page > 0 && used.get() + SHEET_CALLS > CALLS {
            break;
        }
        upto += group.len();
        let number = crate::sheet::number_text((area, next));
        next += 1;
        let name = format!("{number} {}", crate::sheet::words(&shop.elevation_sheet));
        // (item, view, the model axes across and up the view)
        let mut views: Vec<(usize, &str, usize, usize)> = Vec::new();
        for (i, item) in group.iter().enumerate() {
            let s = item.size();
            let (front, side) = if s[1] <= s[0] { (("front", 0), ("right", 1)) } else { (("right", 1), ("front", 0)) };
            // a flat part's (a top, a tread) broad face is seen from above, with its long edge
            let (first, second) = match s[2] < s[0].min(s[1]) / 2.0 && s[2] <= FLAT {
                true => (("top", 0, 1), (front.0, front.1, 2)),
                false => ((front.0, front.1, 2), (side.0, side.1, 2)),
            };
            views.push((done + page * PER_SHEET + i, first.0, first.1, first.2));
            views.push((done + page * PER_SHEET + i, second.0, second.1, second.2));
        }
        let sizes: Vec<[f64; 2]> = (views.iter())
            .map(|&(i, _, across, up)| [model.items[i].size()[across], model.items[i].size()[up]])
            .collect();
        let (n, centres) = lay_out(&sizes, size, start);
        let sheet = run("drawing.sheet.add", json!({"name": name}))?["sheet"]
            .as_str()
            .ok_or("drawing.sheet.add gave no sheet id")?
            .to_string();
        run("drawing.note.add", crate::sheet::number_note(shop, &sheet, &number))?;
        for (k, (&(i, view, across, rise), (centre, s))) in views.iter().zip(centres.iter().zip(&sizes)).enumerate() {
            let item = &model.items[i];
            let mut args = json!({"sheet": sheet, "view": view, "scale": format!("1:{n}"),
                "position_mm": [round(centre[0]), round(centre[1])]});
            match item.occurrences.first() {
                Some(o) => args["source"] = json!({"occurrences": [[o]]}),
                None if !model.placed.is_empty() => args["hide"] = json!(model.placed.iter().map(|o| json!([o])).collect::<Vec<_>>()),
                None => {}
            }
            let v = run("drawing.view.base", args)?;
            let vid = v["view"].as_str().ok_or("drawing.view.base gave no view id")?.to_string();
            // overall sizes the view can't hold a dimension on (a round or curved part)
            let mut unheld = Vec::new();
            if dims {
                let bodies: Vec<&Body> = item.bodies.iter().collect();
                // the width goes under the view, or over it when the part that spans it is up
                // top (a table's top, above its legs)
                let all = union(item.bodies.iter().map(|b| b.bbox)).unwrap_or([[0.0; 3]; 2]);
                let spans = |b: &&Body| b.bbox[0][across] - all[0][across] < 0.01 && all[1][across] - b.bbox[1][across] < 0.01;
                let up = rise == 2
                    && bodies.iter().find(|b| spans(b)).is_some_and(|b| b.bbox[0][2] - all[0][2] > (all[1][2] - all[0][2]) / 2.0);
                let below = if up { 10.0 } else { -10.0 };
                for (axis, direction, offset) in [(across, "horizontal", below), (rise, "vertical", 10.0)] {
                    let held = span(&bodies, axis, direction, &mut faces, run)?.is_some_and(|kind| {
                        add_dimension(inch_format(json!({"view": vid, "offset_mm": offset, "kind": kind}), shop, drawing), run)
                    });
                    if !held {
                        let side = if direction == "horizontal" { "WIDE" } else if rise == 2 { "HIGH" } else { "DEEP" };
                        unheld.push(format!("{} {side}", length(item.size()[axis], shop)));
                    }
                }
            }
            let under = [round(centre[0] - s[0] / n / 2.0), round(centre[1] - s[1] / n / 2.0 - 24.0)];
            // the title stops short of the side view's, beside it
            let room = match (k % 2, centres.get(k + 1), sizes.get(k + 1)) {
                (0, Some(c), Some(s)) if c[1] == centre[1] => c[0] - s[0] / n / 2.0 - under[0] - 6.0,
                _ => size[0] - under[0],
            };
            let tail = format!("  QTY {}", item.qty());
            let lead = format!("{}  ", i + 1);
            let fits = ((room / (4.0 * 0.8)) as usize).saturating_sub(lead.len() + tail.len()).max(6);
            let title = match k % 2 {
                0 => format!("{lead}{}{tail}", short(&label(&item.name), fits)),
                _ => format!("{}  {}", i + 1, if item.size()[2] < item.size()[0].min(item.size()[1]) / 2.0 && item.size()[2] <= FLAT { "EDGE" } else { "SIDE" }),
            };
            run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": under, "align": "left", "cap_mm": 4.0, "content": title}))?;
            run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": [under[0], round(under[1] - 6.0)], "align": "left",
                "cap_mm": 3.0, "content": format!("SCALE: {}", fmt::arch_scale(n, &shop.units))}))?;
            if !unheld.is_empty() {
                run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": [under[0], round(under[1] - 12.0)],
                    "align": "left", "cap_mm": 3.0, "content": unheld.join("  x  ")}))?;
            }
        }
        drawn.push(json!({"sheet": name, "scale": format!("1:{n}")}));
    }
    let mut out = json!({"sheets": drawn, "items": model.items.len()});
    if upto < model.items.len() {
        out["note"] = json!(format!("drew items {} to {upto} of {}: run Elevations again for the rest", done + 1, model.items.len()));
    }
    Ok(out)
}
