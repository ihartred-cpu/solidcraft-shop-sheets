//! Exploded sheets: one portrait sheet for each different assembly, with a shaded picture of it
//! pulled apart, a number on each part and a parts list with sizes under it.
//!
//! SolidCraft can't shade or balloon a Woodwork cabinet's panels as they are (they are bodies of
//! one component), so the cabinet is copied, the copy's panels are made parts and moved apart,
//! and it is drawn on a spare sheet. That sheet's picture is put on the final sheet as an image
//! and the copy is deleted: a copy left in the design would be counted in Woodwork's cut list.
//! The picture therefore does not follow later changes to the cabinet.

use crate::assembly::{self, Page, Part, Text, LETTER};
use crate::plan::{self, union, Box3, Cabinet};
use crate::shop::{self, Shop};
use crate::{fmt, general, Run};
use serde_json::{json, Value};

/// Where the sheet's picture is kept on its way onto the sheet (the image is then saved in the
/// design, so the file is only scratch).
pub const SCRATCH: &str = "_exploded.png";
const DPI: u32 = 200;
/// Host calls kept spare for one more assembly (a drawer base takes the most), and SolidCraft's
/// limit for a run.
const PER_SHEET: usize = 90;
const LIMIT: usize = 250;
/// Room round the picture for its numbers, mm.
const RING: f64 = 9.0;
/// The share of the picture room's width the exploded picture takes; the assembled view has
/// the rest, to its right.
const PULLED: f64 = 0.64;
/// The scale the picture is first measured at, 1:n.
const TRIAL: f64 = 16.0;

/// How far a part of the cabinet moves, mm: `name` is the part's name in its cabinet ("Side L"),
/// `size` the cabinet's width, height and depth, `left` whether hardware sits left of centre.
pub fn offset(c: &Cabinet, name: &str, size: [f64; 3], left: bool) -> [f64; 3] {
    let [w, h, d] = size;
    let side = |k: f64| [k * 0.3 * w * c.u[0], k * 0.3 * w * c.u[1], 0.0];
    let out = |k: f64| [k * d * c.front[0], k * d * c.front[1], 0.0];
    let up = |k: f64| [0.0, 0.0, k * h];
    let first = name.split_whitespace().next().unwrap_or("");
    if name.starts_with("HW ") {
        return side(if left { -1.0 } else { 1.0 });
    }
    if assembly::is_kick(name) {
        return up(-0.4);
    }
    match first {
        "Side" if name.ends_with('L') => side(-1.0),
        "Side" if name.ends_with('R') => side(1.0),
        "Bottom" => up(-0.2),
        "Top" | "Rail" => up(0.25),
        "Back" => out(-0.65),
        "Door" => out(1.0),
        _ if name.contains("Front") => out(1.0),
        _ if name.contains("Drawer") || name.contains("Rollout") => out(0.6),
        _ => [0.0; 3],
    }
}

/// A copy's part without what copying added: "Sink Door L (2):1" is "Sink Door L".
pub fn plain(name: &str) -> &str {
    let name = name.rsplit_once(':').map_or(name, |(a, _)| a);
    match name.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
        Some((a, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => a,
        _ => name,
    }
}

/// One row of the sheet's list: a part of the copy and the places it stands.
struct Item {
    component: u64,
    occurrences: Vec<u64>,
    part: Part,
}

fn row(c: &Cabinet, name: &str, qty: usize, shop: &Shop) -> Part {
    if let Some(hw) = name.strip_prefix("HW ") {
        return Part { name: hw.to_uppercase(), qty, material: String::new(), size: String::new(), order: 4 };
    }
    let own: Vec<&(String, Box3)> = (c.bodies.iter())
        .filter(|(n, _)| n == name || n.strip_prefix(name).is_some_and(|r| r.starts_with(' ')))
        .collect();
    let label = name.strip_prefix(&*c.name).unwrap_or(name).trim().to_uppercase();
    let Some(b) = union(own.iter().map(|(_, b)| *b)) else {
        return Part { name: label, qty, material: String::new(), size: String::new(), order: 0 };
    };
    let mut s = [0, 1, 2].map(|i| b[1][i] - b[0][i]);
    s.sort_by(|a, b| b.total_cmp(a));
    let material = match own.as_slice() {
        [(n, _)] => assembly::material(c.materials.get(n).map_or("", String::as_str), s[2], shop),
        _ => String::new(),
    };
    Part { name: label, qty, material, size: s.map(|v| fmt::length(v, "mm", &shop.units, shop.fraction)).join(" x "), order: 0 }
}

fn point(v: &Value) -> Option<[f64; 2]> {
    Some([v[0].as_f64()?, v[1].as_f64()?])
}

/// Where each item's number points: the middle of the longest visible straight line of the
/// item's edges, as (body, edge, path, point on paper).
pub fn anchor(snapshot: &Value, occurrences: &[u64]) -> Option<(String, u64, Value, [f64; 2])> {
    let mut best: Option<(bool, f64, String, u64, Value, [f64; 2])> = None;
    for l in snapshot["lines"].as_array().into_iter().flatten() {
        let path = &l["occurrence"];
        let ours = path.as_array().is_some_and(|p| p.len() == 2 && p[1].as_u64().is_some_and(|o| occurrences.contains(&o)));
        let (true, Some(edge), Some(body)) = (ours, l["source"]["edge"].as_u64(), l["body"].as_str()) else { continue };
        for piece in l["pieces"].as_array().into_iter().flatten() {
            let seg = &piece["path"][0];
            let (Some(a), Some(b)) = (point(&seg["a"]), point(&seg["b"])) else { continue };
            let shown = piece["visibility"] == "visible";
            let long = (b[0] - a[0]).hypot(b[1] - a[1]);
            if best.as_ref().is_none_or(|x| (shown, long) > (x.0, x.1)) {
                let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                best = Some((shown, long, body.to_string(), edge, path.clone(), mid));
            }
        }
    }
    best.map(|x| (x.2, x.3, x.4, x.5))
}

/// Places for numbers round a view centred on `centre`, evenly spaced on an ellipse in the order
/// their points lie round it; offsets from the centre, in the order of `points`.
pub fn ring(points: &[[f64; 2]], centre: [f64; 2], rx: f64, ry: f64) -> Vec<[f64; 2]> {
    let n = points.len();
    let mut by: Vec<(f64, usize)> = (points.iter().enumerate())
        .map(|(i, p)| ((p[1] - centre[1]).atan2(p[0] - centre[0]), i))
        .collect();
    by.sort_by(|a, b| a.0.total_cmp(&b.0));
    let step = std::f64::consts::TAU / n.max(1) as f64;
    let base = by.iter().enumerate().map(|(k, (a, _))| a - k as f64 * step).sum::<f64>() / n.max(1) as f64;
    let mut out = vec![[0.0; 2]; n];
    for (k, (_, i)) in by.iter().enumerate() {
        let a = base + k as f64 * step;
        out[*i] = [(rx * a.cos() * 100.0).round() / 100.0, (ry * a.sin() * 100.0).round() / 100.0];
    }
    out
}

fn component<'a>(tree: &'a Value, id: u64) -> Option<&'a Value> {
    tree["components"].as_array()?.iter().find(|c| c["id"].as_u64() == Some(id))
}

/// The n of the 1:n at which a view `paper` mm at the trial scale fills `room` with its numbers.
pub fn fill_scale(paper: [f64; 2], room: [f64; 2]) -> f64 {
    let need = |k: usize| paper[k] / (room[k] - 3.0 * RING).max(1.0);
    (TRIAL * need(0).max(need(1))).ceil().max(1.0)
}

/// Copies the cabinet and makes its panels parts: the copy's component, its placement, and its
/// parts as `component.list` gives them.
fn copy(c: &Cabinet, run: &mut Run) -> Result<(u64, u64, Vec<Value>), String> {
    let added = run("component.paste_new", json!({"component": c.name, "occurrence": c.occurrence,
        "translate": [0, -3000, 0]}))?;
    let id = added["component"].as_u64().ok_or("component.paste_new gave no component")?;
    let tree = run("component.list", json!({}))?;
    let comp = component(&tree, id).ok_or("the cabinet's copy is not in the design")?;
    let occurrence = comp["occurrences"][0]["id"].as_u64().ok_or("the cabinet's copy is not placed")?;
    let bodies = comp["bodies"].clone();
    if bodies.as_array().is_some_and(|b| !b.is_empty()) {
        run("component.activate", json!({"component": id}))?;
        run("component.from_bodies", json!({"bodies": bodies}))?;
        run("component.activate", json!({"component": 0}))?;
    }
    let tree = run("component.list", json!({}))?;
    let parts = component(&tree, id).and_then(|c| c["children"].as_array().cloned()).unwrap_or_default();
    Ok((id, occurrence, parts))
}

/// Draws the pulled-apart copy, shaded and numbered, on a spare sheet and writes its picture:
/// the view, the list it is numbered from, (the spare sheet, each item's number) and the scale.
#[allow(clippy::type_complexity)]
fn picture(mut view: Value, items: &[Item], copy_id: u64, room: [f64; 2], name: &str, run: &mut Run)
    -> Result<(String, String, (String, Vec<usize>), f64), String> {
    let at = [view["position_mm"][0].as_f64().unwrap_or(0.0), view["position_mm"][1].as_f64().unwrap_or(0.0)];
    let snapshot = run("drawing.view.snapshot", view.clone())?;
    let paper = |k: usize| {
        let (hi, lo) = (snapshot["boundary_mm"]["max"][k].as_f64(), snapshot["boundary_mm"]["min"][k].as_f64());
        hi.zip(lo).map(|(hi, lo)| hi - lo).ok_or("drawing.view.snapshot gave no size")
    };
    let (bw, bh) = (paper(0)?, paper(1)?);
    let n = fill_scale([bw, bh], room);
    view["scale"] = json!(format!("1:{n}"));
    // the trial's points, at the scale drawn
    let resize = TRIAL / n;
    let spare = run("drawing.sheet.add", json!({"name": format!("{name} PICTURE"), "size": {"standard": "letter"},
        "orientation": "portrait", "title_block": null}))?;
    let spare = spare["sheet"].as_str().ok_or("drawing.sheet.add gave no sheet id")?.to_string();
    let mut base = view;
    base["sheet"] = json!(spare);
    base["visual_style"] = json!("shaded_visible");
    base["reference_style"] = json!("shaded_visible");
    let vid = run("drawing.view.base", base)?["view"].as_str().ok_or("drawing.view.base gave no view id")?.to_string();
    // the numbers read SolidCraft's own list of the copy, kept off the paper
    let list = run("drawing.table.add", json!({"sheet": spare, "kind": "parts_list",
        "set": {"list": {"component": copy_id, "levels": "top"}, "place": {"at": [1000, 1000]}}}))?;
    let list = list["table"].as_str().or(list["record"]["id"].as_str()).ok_or("drawing.table.add gave no id")?.to_string();
    let found: Vec<_> = items.iter().map(|i| anchor(&snapshot, &i.occurrences)).collect();
    let points: Vec<[f64; 2]> = (found.iter().flatten())
        .map(|f| [at[0] + (f.3[0] - at[0]) * resize, at[1] + (f.3[1] - at[1]) * resize])
        .collect();
    let half = |size: f64, room: f64| (size * resize / 2.0 + RING).min(room / 2.0 - 5.0);
    let spots = ring(&points, at, half(bw, room[0]), half(bh, room[1]));
    let mut numbers = Vec::new();
    let mut spot = spots.iter();
    for f in &found {
        let Some((body, edge, path, _)) = f else {
            numbers.push(usize::MAX);
            continue;
        };
        let to = spot.next().copied().unwrap_or_default();
        let reply = run("drawing.balloon.add", json!({"view": vid, "edge": {"body": body, "index": edge, "path": path},
            "at": to, "parts_list": list}))?;
        numbers.push(reply["item"].as_str().and_then(|s| s.parse().ok()).unwrap_or(usize::MAX));
    }
    let path = format!("grant:{}/{SCRATCH}", shop::GRANT);
    run("drawing.export", json!({"sheet": spare, "format": "png", "dpi": DPI, "colour": "rgb", "path": path}))?;
    Ok((vid, list, (spare, numbers), n))
}

/// Draws one assembly's sheet.
#[allow(clippy::too_many_arguments)]
fn sheet(c: &Cabinet, g: &[usize], l: &plan::Layout, shop: &Shop, name: &str, count: (usize, usize),
    first_free: &mut Option<String>, run: &mut Run) -> Result<Value, String> {
    let (width, height) = (mm(c, "width"), mm(c, "height"));
    let depth = mm(c, "depth").max(if c.entry == "corner" { mm(c, "return") } else { 0.0 });
    let (copy_id, occurrence, children) = copy(c, run)?;
    let mut items: Vec<Item> = Vec::new();
    for child in &children {
        let (Some(id), Some(comp), Some(full)) = (child["id"].as_u64(), child["component"].as_u64(), child["name"].as_str()) else {
            continue;
        };
        let part = plain(full);
        let own = if part.starts_with("HW ") { part } else { part.strip_prefix(&*c.name).unwrap_or(part).trim() };
        let left = child["transform"][3][0].as_f64().unwrap_or(0.0) < 0.0;
        let by = offset(c, own, [width, height, depth], left);
        if by != [0.0; 3] {
            run("occurrence.move", json!({"occurrence": id, "translate": by, "space": "world", "move_grounded": true}))?;
        }
        match items.iter_mut().find(|i| i.component == comp) {
            Some(i) => {
                i.occurrences.push(id);
                i.part.qty += 1;
            }
            None => items.push(Item { component: comp, occurrences: vec![id], part: row(c, part, 1, shop) }),
        }
    }
    if items.is_empty() {
        return Err(format!("{}: its copy has no parts to draw", c.name));
    }
    let page = Page::for_sheet(shop, LETTER, true);
    let header = |rows: &[Part], scale: &str, final_sheet: &str| {
        let contents = plan::contents(c);
        let text = Text {
            mark: assembly::mark(l, g),
            description: match contents.is_empty() {
                true => plan::code(c, &shop.codes),
                false => format!("{} - {}", plan::code(c, &shop.codes), contents),
            },
            right: vec![
                plan::size(c, shop),
                format!("QTY {}    EXPLODED SHEET {} OF {}", g.len(), count.0, count.1),
                scale.to_string(),
            ],
            parts: rows,
            hardware: None,
            notes: Vec::new(),
        };
        assembly::sheet_notes(&page, final_sheet, &text)
    };
    let mut rows: Vec<Part> = items.iter().map(|i| i.part.clone()).collect();
    // the room left for the picture, which depends on how many rows the list has
    let (_, region) = header(&rows, "NOT TO SCALE", "");
    let [x0, y0, full, y1] = region;
    let x1 = ((x0 + (full - x0) * PULLED) * 100.0).round() / 100.0;
    let at = [((x0 + x1) / 2.0 * 100.0).round() / 100.0, ((y0 + y1) / 2.0 * 100.0).round() / 100.0];
    // drawn to fill the room, not at a shop scale: measured once, then scaled to fit
    let view = json!({"view": assembly::iso_for(c), "scale": format!("1:{TRIAL}"), "position_mm": at,
        "source": {"occurrences": [[occurrence]]}});
    let (_, _, (spare, numbers), n) = picture(view, &items, copy_id, [x1 - x0, y1 - y0], name, run)?;
    let path = format!("grant:{}/{SCRATCH}", shop::GRANT);
    let last = assembly::new_sheet(run, first_free, name, true)?;
    // the whole page goes back, at its own size: images draw under the notes and views, and a file
    // the plugin writes is not on disk until the run ends, so it cannot be cut down first
    run("drawing.image.add", json!({"sheet": last, "file": path, "rect_mm": [0.0, 0.0, LETTER[0], LETTER[1]]}))?;
    run("drawing.sheet.delete", json!({"sheet": spare, "contents": "delete"}))?;
    run("component.delete", json!({"component": copy_id}))?;
    // the cabinet put together, beside it: a view of the cabinet itself, which follows the model
    let mut whole = json!({"view": assembly::iso_for(c), "scale": format!("1:{TRIAL}"),
        "position_mm": [((x1 + full) / 2.0 * 100.0).round() / 100.0, at[1]], "source": {"occurrences": [[c.occurrence]]}});
    if let Some(h) = l.hardware {
        whole["hide"] = json!([[h]]);
    }
    let measured = run("drawing.view.snapshot", whole.clone())?;
    // at the exploded picture's scale, or smaller if that doesn't fit
    let side = |k: usize| {
        let (hi, lo) = (measured["boundary_mm"]["max"][k].as_f64(), measured["boundary_mm"]["min"][k].as_f64());
        hi.zip(lo).map_or(0.0, |(hi, lo)| hi - lo)
    };
    let fits = (side(0) / (full - x1 - 4.0).max(1.0)).max(side(1) / (y1 - y0 - 4.0).max(1.0));
    whole["scale"] = json!(format!("1:{}", n.max((TRIAL * fits).ceil())));
    whole["sheet"] = json!(last);
    whole["visual_style"] = json!("shaded_visible");
    run("drawing.view.base", whole)?;
    // the list in the order of the numbers, so its rows read the numbers on the picture
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| numbers[i]);
    rows = order.iter().map(|&i| items[i].part.clone()).collect();
    let (notes, _) = header(&rows, "NOT TO SCALE", &last);
    for note in notes {
        run("drawing.note.add", note)?;
    }
    Ok(json!({"sheet": last, "name": name, "qty": g.len(), "scale": format!("1:{n}")}))
}

/// Where a part moves to, mm: out from the middle of the assembly, mostly along its own thin
/// axis (a panel comes off its face). `reach` is how far that is.
pub fn spread(part: Box3, whole: Box3, reach: f64) -> [f64; 3] {
    let size = [0, 1, 2].map(|i| part[1][i] - part[0][i]);
    let d = [0, 1, 2].map(|i| (part[0][i] + part[1][i] - whole[0][i] - whole[1][i]) / 2.0);
    let thin = (0..3).min_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(0);
    let by = match d[thin].abs() > 5.0 {
        true => {
            let mut by = d.map(|v| v * 0.3);
            by[thin] = reach * d[thin].signum();
            by
        }
        false => d.map(|v| v * 0.6),
    };
    by.map(|v| (v * 10.0).round() / 10.0)
}

/// The sheets for a design with no cabinets: one for each component made of two parts or more.
fn parts_sheets(shop: &Shop, used: &std::cell::Cell<usize>, run: &mut Run) -> Result<Value, String> {
    let model = general::read(run)?;
    let tree = run("component.list", json!({}))?;
    let parts_of = |name: &str| {
        (tree["components"].as_array().into_iter().flatten())
            .find(|c| c["name"] == name)
            .map_or(0, |c| c["children"].as_array().map_or(0, Vec::len).max(c["bodies"].as_array().map_or(0, Vec::len)))
    };
    let todo: Vec<(usize, &general::Item)> = (model.items.iter().enumerate())
        .filter(|(_, i)| !i.occurrences.is_empty() && parts_of(&i.name) > 1)
        .collect();
    if todo.is_empty() {
        return Err("nothing to pull apart: an assembly is a component holding two parts or more".into());
    }
    let drawing = crate::sheet::open_drawing(run)?;
    let sheets = drawing["sheets"].as_array().cloned().unwrap_or_default();
    let first = sheets.first().ok_or("the open drawing has no sheet")?;
    let mut first_free = (first["views"].as_array().is_none_or(|v| v.is_empty())
        && first["notes"].as_array().is_none_or(|v| v.is_empty()))
    .then(|| first["id"].as_str().unwrap_or_default().to_string());
    let (mut made, mut skipped, mut left_out) = (Vec::new(), Vec::new(), Vec::new());
    for (number, (i, item)) in todo.iter().enumerate() {
        let name = format!("{} {} EXPLODED", i + 1, general::label(&item.name));
        if sheets.iter().any(|s| s["name"] == name.as_str()) {
            skipped.push(name);
        } else if !made.is_empty() && used.get() + PER_SHEET > LIMIT {
            left_out.push(name);
        } else {
            made.push(parts_sheet(item, *i + 1, shop, &name, (number + 1, todo.len()), &mut first_free, run)?);
        }
    }
    let mut message = format!("Drew {} exploded sheet(s).", made.len());
    if !skipped.is_empty() {
        message += &format!(" Already there: {}.", skipped.join(", "));
    }
    if !left_out.is_empty() {
        message += &format!(" Run again for: {}.", left_out.join(", "));
    }
    Ok(json!({"sheets": made, "skipped": skipped, "left_out": left_out, "message": message}))
}

fn parts_sheet(assembly: &general::Item, mark: usize, shop: &Shop, name: &str, count: (usize, usize),
    first_free: &mut Option<String>, run: &mut Run) -> Result<Value, String> {
    let original = assembly.occurrences[0];
    let added = run("component.paste_new", json!({"component": assembly.name, "occurrence": original,
        "translate": [0, -3000, 0]}))?;
    let copy_id = added["component"].as_u64().ok_or("component.paste_new gave no component")?;
    let tree = run("component.list", json!({}))?;
    let comp = component(&tree, copy_id).ok_or("the copy is not in the design")?;
    let occurrence = comp["occurrences"][0]["id"].as_u64().ok_or("the copy is not placed")?;
    let bodies = comp["bodies"].clone();
    if bodies.as_array().is_some_and(|b| !b.is_empty()) {
        run("component.activate", json!({"component": copy_id}))?;
        run("component.from_bodies", json!({"bodies": bodies}))?;
        run("component.activate", json!({"component": 0}))?;
    }
    let tree = run("component.list", json!({}))?;
    let children = component(&tree, copy_id).and_then(|c| c["children"].as_array().cloned()).unwrap_or_default();
    let model = general::read(run)?;
    let copied: Vec<&general::Body> = (model.items.iter().flat_map(|i| i.all.iter()))
        .filter(|b| b.path.first() == Some(&occurrence))
        .collect();
    let whole = union(copied.iter().map(|b| b.bbox)).ok_or("the copy has no parts to draw")?;
    let mut extents = [0, 1, 2].map(|i| whole[1][i] - whole[0][i]);
    extents.sort_by(f64::total_cmp);
    let reach = extents[1] * 0.35;
    let mut items: Vec<Item> = Vec::new();
    for child in &children {
        let (Some(id), Some(comp), Some(full)) = (child["id"].as_u64(), child["component"].as_u64(), child["name"].as_str()) else {
            continue;
        };
        let Some(b) = union(copied.iter().filter(|b| b.path.get(1) == Some(&id)).map(|b| b.bbox)) else { continue };
        let by = spread(b, whole, reach);
        if by != [0.0; 3] {
            run("occurrence.move", json!({"occurrence": id, "translate": by, "space": "world", "move_grounded": true}))?;
        }
        match items.iter_mut().find(|i| i.component == comp) {
            Some(i) => {
                i.occurrences.push(id);
                i.part.qty += 1;
            }
            None => {
                let mut s = [0, 1, 2].map(|i| b[1][i] - b[0][i]);
                s.sort_by(|a, b| b.total_cmp(a));
                let size = s.map(|v| fmt::length(v, "mm", &shop.units, shop.fraction)).join(" x ");
                let part = Part { name: plain(full).to_uppercase(), qty: 1, material: String::new(), size, order: 0 };
                items.push(Item { component: comp, occurrences: vec![id], part });
            }
        }
    }
    if items.is_empty() {
        return Err(format!("{}: its copy has no parts to draw", assembly.name));
    }
    let page = Page::for_sheet(shop, LETTER, true);
    let header = |rows: &[Part], final_sheet: &str| {
        let text = Text {
            mark: mark.to_string(),
            description: general::label(&assembly.name),
            right: vec![
                assembly.size().map(|v| fmt::length(v, "mm", &shop.units, shop.fraction)).join(" x "),
                format!("QTY {}    EXPLODED SHEET {} OF {}", assembly.qty(), count.0, count.1),
                "NOT TO SCALE".to_string(),
            ],
            parts: rows,
            hardware: None,
            notes: Vec::new(),
        };
        assembly::sheet_notes(&page, final_sheet, &text)
    };
    let rows: Vec<Part> = items.iter().map(|i| i.part.clone()).collect();
    let (_, region) = header(&rows, "");
    let [x0, y0, full, y1] = region;
    let round = |v: f64| (v * 100.0).round() / 100.0;
    // the picture and the whole thing share the room: stacked for a long assembly, which would
    // be tiny in a narrow column, else side by side
    let [w, d, h] = assembly.size();
    let long = w.max(d) > 1.8 * h;
    let (pulled, rest) = match long {
        true => {
            let cut = round(y1 - (y1 - y0) * PULLED);
            ([x0, cut, full, y1], [x0, y0, full, cut])
        }
        false => {
            let cut = round(x0 + (full - x0) * PULLED);
            ([x0, y0, cut, y1], [cut, y0, full, y1])
        }
    };
    let middle = |r: [f64; 4]| [round((r[0] + r[2]) / 2.0), round((r[1] + r[3]) / 2.0)];
    let at = middle(pulled);
    let view = json!({"view": "iso", "scale": format!("1:{TRIAL}"), "position_mm": at,
        "source": {"occurrences": [[occurrence]]}});
    let (_, _, (spare, numbers), n) = picture(view, &items, copy_id, [pulled[2] - pulled[0], pulled[3] - pulled[1]], name, run)?;
    let path = format!("grant:{}/{SCRATCH}", shop::GRANT);
    let last = assembly::new_sheet(run, first_free, name, true)?;
    run("drawing.image.add", json!({"sheet": last, "file": path, "rect_mm": [0.0, 0.0, LETTER[0], LETTER[1]]}))?;
    run("drawing.sheet.delete", json!({"sheet": spare, "contents": "delete"}))?;
    run("component.delete", json!({"component": copy_id}))?;
    // put together, a view of the design itself, which follows the model
    let mut assembled = json!({"view": "iso", "scale": format!("1:{TRIAL}"), "position_mm": middle(rest),
        "source": {"occurrences": [[original]]}});
    let measured = run("drawing.view.snapshot", assembled.clone())?;
    let side = |k: usize| {
        let (hi, lo) = (measured["boundary_mm"]["max"][k].as_f64(), measured["boundary_mm"]["min"][k].as_f64());
        hi.zip(lo).map_or(0.0, |(hi, lo)| hi - lo)
    };
    let fits = (side(0) / (rest[2] - rest[0] - 8.0).max(1.0)).max(side(1) / (rest[3] - rest[1] - 8.0).max(1.0));
    assembled["scale"] = json!(format!("1:{}", n.max((TRIAL * fits).ceil())));
    assembled["sheet"] = json!(last);
    assembled["visual_style"] = json!("shaded_visible");
    run("drawing.view.base", assembled)?;
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| numbers[i]);
    let rows: Vec<Part> = order.iter().map(|&i| items[i].part.clone()).collect();
    for note in header(&rows, &last).0 {
        run("drawing.note.add", note)?;
    }
    Ok(json!({"sheet": last, "name": name, "qty": assembly.qty(), "scale": format!("1:{n}")}))
}

fn mm(c: &Cabinet, key: &str) -> f64 {
    assembly::in_mm(c, key)
}

/// The Exploded sheets entry.
pub fn exploded(params: &Value, shop: &Shop, host: &mut Run) -> Result<Value, String> {
    // counted, to stop before the host's limit (the settings were read before this)
    let used = std::cell::Cell::new(3usize);
    let mut counted = |cmd: &str, args: Value| {
        used.set(used.get() + 1);
        host(cmd, args)
    };
    let run: &mut Run = &mut counted;
    let which = params["cabinets"].as_str().unwrap_or("selected");
    let selection = match which {
        "selected" => run("selection.get", json!({"detail": false}))?,
        _ => Value::Null,
    };
    let l = match plan::read(run) {
        Ok(l) => l,
        // doors, headboards, tables: each component that is made of parts
        Err(e) if e.starts_with("no Woodwork cabinets") => return parts_sheets(shop, &used, run),
        Err(e) => return Err(e),
    };
    let picked = assembly::chosen(&l, which, &selection)?;
    let todo: Vec<Vec<usize>> =
        assembly::groups(&l, shop).into_iter().filter(|g| g.iter().any(|i| picked.contains(i))).collect();
    let drawing = crate::sheet::open_drawing(run)?;
    let sheets = drawing["sheets"].as_array().cloned().unwrap_or_default();
    let first = sheets.first().ok_or("the open drawing has no sheet")?;
    let mut first_free = (first["views"].as_array().is_none_or(|v| v.is_empty())
        && first["notes"].as_array().is_none_or(|v| v.is_empty()))
    .then(|| first["id"].as_str().unwrap_or_default().to_string());
    let (mut made, mut skipped, mut left_out) = (Vec::new(), Vec::new(), Vec::new());
    for (number, g) in todo.iter().enumerate() {
        let name = format!("{} EXPLODED", assembly::sheet_name(&l, g, shop));
        if sheets.iter().any(|s| s["name"] == name.as_str()) {
            skipped.push(name);
        } else if !made.is_empty() && used.get() + PER_SHEET > LIMIT {
            left_out.push(name);
        } else {
            let c = &l.cabinets[g[0]];
            made.push(sheet(c, g, &l, shop, &name, (number + 1, todo.len()), &mut first_free, run)?);
        }
    }
    let mut message = format!("Drew {} exploded sheet(s).", made.len());
    if !skipped.is_empty() {
        message += &format!(" Already there: {}.", skipped.join(", "));
    }
    if !left_out.is_empty() {
        message += &format!(" Run again for: {}.", left_out.join(", "));
    }
    Ok(json!({"sheets": made, "skipped": skipped, "left_out": left_out, "message": message}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_names_lose_what_copying_added() {
        assert_eq!(plain("Sink Door L (2):1"), "Sink Door L");
        assert_eq!(plain("HW hinge plate (12):4"), "HW hinge plate");
        assert_eq!(plain("Base 2 Side L"), "Base 2 Side L");
    }

    #[test]
    fn numbers_keep_their_order_round_the_picture() {
        let spots = ring(&[[0.0, 10.0], [10.0, 0.0], [-10.0, 0.0], [0.0, -10.0]], [0.0, 0.0], 50.0, 60.0);
        assert!(spots[0][1] > 59.0 && spots[1][0] > 49.0 && spots[2][0] < -49.0 && spots[3][1] < -59.0, "{spots:?}");
    }

    #[test]
    fn a_number_points_at_the_longest_visible_line() {
        let line = |edge: u64, len: f64, vis: &str| json!({"body": "B", "occurrence": [1, 2], "source": {"kind": "edge", "edge": edge},
            "pieces": [{"visibility": vis, "path": [{"type": "line", "a": [0.0, 0.0], "b": [len, 0.0]}]}]});
        let snap = json!({"lines": [line(0, 90.0, "hidden"), line(1, 10.0, "visible"), line(2, 30.0, "visible")]});
        let (_, edge, _, at) = anchor(&snap, &[2]).unwrap();
        assert_eq!((edge, at), (2, [15.0, 0.0]));
        assert!(anchor(&snap, &[3]).is_none());
    }

    #[test]
    fn a_sheet_is_drawn_from_a_copy_that_is_then_deleted() {
        let l = crate::plan::tests::kitchen_pub();
        let shop = Shop::parse(crate::PREVIEW_SHOP).unwrap();
        let i = (0..l.cabinets.len()).find(|&i| l.cabinets[i].name == "Sink").unwrap_or(0);
        let c = &l.cabinets[i];
        let name = c.name.clone();
        let child = |id: u64, part: &str| json!({"id": id, "component": id + 100, "name": format!("{name} {part} (2):1"),
            "transform": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]]});
        let kids = [child(11, "Side L"), child(12, "Bottom")];
        let mut seen: Vec<(String, Value)> = Vec::new();
        let mut items = 0;
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            seen.push((cmd.to_string(), args));
            Ok(match cmd {
                "component.paste_new" => json!({"component": 500}),
                "component.list" => json!({"components": [{"id": 500, "bodies": ["x"], "occurrences": [{"id": 501}], "children": kids}]}),
                "drawing.sheet.add" => json!({"sheet": "s"}),
                "drawing.view.base" => json!({"view": "v"}),
                "drawing.view.snapshot" => {
                    let lines: Vec<Value> = [11u64, 12].map(|o| json!({"body": format!("b{o}"), "occurrence": [501, o],
                        "source": {"kind": "edge", "edge": 0},
                        "pieces": [{"visibility": "visible", "path": [{"a": [60, o * 8], "b": [90, o * 8]}]}]})).into();
                    json!({"boundary_mm": {"min": [50, 80], "max": [160, 200]}, "lines": lines})
                }
                "drawing.table.add" => json!({"table": "t"}),
                "drawing.balloon.add" => {
                    items += 1;
                    json!({"item": (3 - items).to_string()})
                }
                _ => json!({}),
            })
        };
        let mut free = None;
        sheet(c, &[i], &l, &shop, "1 SB36 EXPLODED", (1, 1), &mut free, &mut run).unwrap();
        let at = |cmd: &str| seen.iter().position(|(c, _)| c == cmd).unwrap();
        assert!(at("drawing.export") < at("drawing.image.add"));
        assert!(at("drawing.image.add") < at("component.delete"));
        let whole = seen.iter().rev().find(|(c, _)| c == "drawing.view.base").map(|(_, a)| a.clone()).unwrap();
        let picture = seen.iter().find(|(c, _)| c == "drawing.image.add").map(|(_, a)| a["rect_mm"].clone()).unwrap();
        assert_eq!(whole["source"]["occurrences"][0][0], c.occurrence);
        assert_eq!(picture, json!([0.0, 0.0, LETTER[0], LETTER[1]]));
        let spare = seen.iter().find(|(c, _)| c == "drawing.view.base").map(|(_, a)| a["position_mm"].clone()).unwrap();
        assert!(whole["position_mm"][0].as_f64() > spare[0].as_f64(), "{whole} {spare}");
        if std::env::var("DUMP").is_ok() {
            for (c, a) in &seen {
                println!("{c} {a}");
            }
        }
        // item 1 is the second part ballooned, so it heads the list
        let list = seen.iter().filter(|(c, _)| c == "drawing.note.add").map(|(_, a)| a["content"].to_string())
            .find(|t| t.starts_with("\"PART")).unwrap();
        assert!(list.find("BOTTOM") < list.find("SIDE L"), "{list}");
    }

    #[test]
    fn a_panel_comes_off_its_face_and_a_part_in_the_middle_still_moves() {
        let whole = [[0.0, 0.0, 0.0], [1000.0, 400.0, 800.0]];
        // a back panel, thin front to back and at the back
        let by = spread([[0.0, 380.0, 0.0], [1000.0, 400.0, 800.0]], whole, 200.0);
        assert_eq!(by, [0.0, 200.0, 0.0]);
        // a shelf in the middle of the height moves out the way it is offset
        let by = spread([[0.0, 0.0, 390.0], [200.0, 400.0, 410.0]], whole, 200.0);
        assert_eq!(by, [-240.0, 0.0, 0.0]);
    }
}
