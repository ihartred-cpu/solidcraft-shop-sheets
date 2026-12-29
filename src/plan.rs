//! Plan + schedule: a top view of the Woodwork cabinets on the open drawing's first sheet, each
//! cabinet numbered and named, chain dimensions along each run, and the cabinet schedule.
//!
//! The cabinets are what Woodwork made: top-level components whose metadata Woodwork wrote
//! (`io.github.tomasdjo.woodwork`). Their positions come from their bodies (`inspect.measure`),
//! so a cabinet turned to another wall lands in that wall's run.

use crate::fmt;
use crate::shop::{Codes, Shop};
use crate::Run;
use serde_json::{json, Value};

/// Woodwork's key in a component's metadata.
pub const WOODWORK: &str = "io.github.tomasdjo.woodwork";
/// The component that holds Woodwork's hardware definitions, hidden in the view.
const HARDWARE: &str = "Woodwork hardware";
/// A cabinet this far off the floor (mm) is an upper, also without a wall mount.
const UPPER_FROM: f64 = 600.0;

/// A body's world box, min and max.
pub type Box3 = [[f64; 3]; 2];

#[derive(Debug, Clone)]
pub struct Cabinet {
    pub name: String,
    /// The occurrence it is placed through, from the top.
    pub occurrence: u64,
    pub entry: String,
    pub params: Value,
    pub link_to: Option<String>,
    pub bodies: Vec<(String, Box3)>,
    /// Its width axis (Side L to Side R) and the way its front faces, in the floor plan.
    pub u: [f64; 2],
    pub front: [f64; 2],
    pub upper: bool,
    /// Each body's material, by body name, as `inspect.measure` gives it (empty when none).
    pub materials: std::collections::BTreeMap<String, String>,
    /// Its doors' and drawers' components: name and occurrence id, under the cabinet's.
    pub children: Vec<(String, u64)>,
    /// The bodies of the cabinet's own component (empty when not known).
    pub own: std::collections::BTreeSet<String>,
}

impl Cabinet {
    /// Whether a dimension can hold on to this body through the cabinet's occurrence: a door or
    /// drawer is placed a level further down, and an applied panel outside the cabinet.
    pub fn holds(&self, body: &str) -> bool {
        self.own.is_empty() || self.own.contains(body)
    }
}

/// One run of cabinets against one wall, in order along it, and its number in the plan.
#[derive(Debug, Clone)]
pub struct RunOf {
    pub wall: String,
    pub cabinets: Vec<usize>,
    pub upper: bool,
}

pub struct Layout {
    pub cabinets: Vec<Cabinet>,
    pub runs: Vec<RunOf>,
    /// Cabinet index → its number on the plan.
    pub numbers: Vec<usize>,
    pub hardware: Option<u64>,
    /// The hardware bodies the measure listed, `HW hinge (Upper:1/Upper Door R:1/HW hinge:20)`.
    pub hardware_bodies: Vec<String>,
}

fn param<'a>(c: &'a Cabinet, key: &str) -> &'a Value {
    &c.params[key]
}

fn bbox(v: &Value) -> Option<Box3> {
    let at = |end: &str, i: usize| v[end][i].as_f64();
    let corner = |end: &str| Some([at(end, 0)?, at(end, 1)?, at(end, 2)?]);
    Some([corner("min")?, corner("max")?])
}

pub fn union(boxes: impl Iterator<Item = Box3>) -> Option<Box3> {
    boxes.reduce(|a, b| {
        [
            [0, 1, 2].map(|i| a[0][i].min(b[0][i])),
            [0, 1, 2].map(|i| a[1][i].max(b[1][i])),
        ]
    })
}

pub fn mid(b: &Box3, i: usize) -> f64 {
    (b[0][i] + b[1][i]) / 2.0
}

pub fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// A box cabinet's width axis and front, from its two sides (as Woodwork's shop drawings read
/// them): none when the sides stand square to each other, as a corner cabinet's do.
fn facing(l: &Box3, r: &Box3) -> Option<([f64; 2], [f64; 2])> {
    let thin_x = |b: &Box3| b[1][0] - b[0][0] < b[1][1] - b[0][1];
    if thin_x(l) != thin_x(r) {
        return None;
    }
    let (dx, dy) = (mid(r, 0) - mid(l, 0), mid(r, 1) - mid(l, 1));
    let u = match dx.abs() > dy.abs() {
        true => [dx.signum(), 0.0],
        false => [0.0, dy.signum()],
    };
    Some((u, [u[1], -u[0]]))
}

/// The wall a run's front faces away from, with the plan's back wall at the top.
fn wall(front: [f64; 2]) -> (usize, &'static str) {
    match front.map(|v| v.round() as i32) {
        [0, -1] => (0, "BACK WALL"),
        [-1, 0] => (1, "RIGHT WALL"),
        [0, 1] => (2, "FRONT WALL"),
        _ => (3, "LEFT WALL"),
    }
}

/// Reads the design: its Woodwork cabinets, their bodies and where they face.
pub fn read(run: &mut Run) -> Result<Layout, String> {
    let tree = run("component.list", json!({}))?;
    let measure = run("inspect.measure", json!({}))?;
    let components = tree["components"].as_array().cloned().unwrap_or_default();
    let mut hardware = None;
    let mut cabinets: Vec<Cabinet> = Vec::new();
    for c in &components {
        let name = c["name"].as_str().unwrap_or_default();
        let Some(top) = (c["occurrences"].as_array().into_iter().flatten())
            .find(|o| o["parent"] == 0)
            .and_then(|o| o["id"].as_u64())
        else {
            continue;
        };
        if name == HARDWARE {
            hardware = Some(top);
            continue;
        }
        let about = run("component.metadata", json!({"component": name}))?;
        let ours = &about["metadata"][WOODWORK];
        let entry = ours["entry"].as_str().unwrap_or_default();
        if entry != "cabinet" && entry != "corner" {
            continue;
        }
        cabinets.push(Cabinet {
            name: name.into(),
            occurrence: top,
            entry: entry.into(),
            params: ours["params"].clone(),
            link_to: ours["link"]["to"].as_str().map(String::from),
            bodies: Vec::new(),
            u: [1.0, 0.0],
            front: [0.0, -1.0],
            upper: false,
            materials: Default::default(),
            children: Vec::new(),
            own: (c["bodies"].as_array().into_iter().flatten()).filter_map(|b| Some(b.as_str()?.to_string())).collect(),
        });
    }
    if cabinets.is_empty() {
        return Err("no Woodwork cabinets in this design: make them with Woodwork's Cabinet first".into());
    }
    // a cabinet's doors and drawers: components placed under its component
    let ids: Vec<(u64, String)> = (components.iter())
        .filter_map(|c| Some((c["id"].as_u64()?, c["name"].as_str()?.to_string())))
        .collect();
    // (hardware is placed under the cabinet too, though its component lives in Woodwork hardware)
    for c in &components {
        let Some(name) = c["name"].as_str() else { continue };
        for o in c["occurrences"].as_array().into_iter().flatten() {
            let Some(parent) = o["parent"].as_u64() else { continue };
            let Some((_, pname)) = ids.iter().find(|(i, _)| *i == parent) else { continue };
            let Some(cab) = cabinets.iter_mut().find(|k| k.name == *pname) else { continue };
            if let Some(id) = o["id"].as_u64() {
                cab.children.push((name.to_string(), id));
            }
        }
    }
    let mut hardware_bodies = Vec::new();
    // each body to the cabinet whose name is the longest one it starts with ("Base 2 Side L"
    // is Base 2's, not Base's)
    for b in measure["bodies"].as_array().into_iter().flatten() {
        let (Some(name), Some(bx)) = (b["name"].as_str(), bbox(&b["bbox"])) else { continue };
        if name.starts_with("HW ") {
            hardware_bodies.push(name.to_string());
            continue;
        }
        let owner = (cabinets.iter_mut())
            .filter(|c| name.strip_prefix(&*c.name).is_some_and(|r| r.starts_with(' ')))
            .max_by_key(|c| c.name.len());
        if let Some(c) = owner {
            c.bodies.push((name.into(), bx));
            c.materials.insert(name.into(), b["material"].as_str().unwrap_or_default().trim().to_string());
        }
    }
    let mut l = layout(cabinets, hardware);
    l.hardware_bodies = hardware_bodies;
    Ok(l)
}

/// Faces, runs and numbers, from the cabinets as read.
pub fn layout(mut cabinets: Vec<Cabinet>, hardware: Option<u64>) -> Layout {
    let side = |c: &Cabinet, s: &str| {
        let want = format!("{} {s}", c.name);
        c.bodies.iter().find(|(n, _)| *n == want).map(|(_, b)| *b)
    };
    let bottom = |c: &Cabinet| c.bodies.iter().map(|(_, b)| b[0][2]).reduce(f64::min);
    // the floor is z = 0, or lower if a cabinet stands lower
    let floor = cabinets.iter().filter_map(bottom).fold(0.0, f64::min);
    let mut known = vec![false; cabinets.len()];
    for (i, c) in cabinets.iter_mut().enumerate() {
        let mount = c.params["wall_mount"].as_str().unwrap_or("none");
        c.upper = mount != "none" || bottom(c).is_some_and(|z| z - floor > UPPER_FROM);
        if let (Some(l), Some(r)) = (side(c, "Side L"), side(c, "Side R")) {
            if let Some((u, f)) = facing(&l, &r) {
                (c.u, c.front, known[i]) = (u, f, true);
            }
        }
    }
    // a corner cabinet joins the run of the cabinet it is placed against, or of one placed
    // against it
    for _ in 0..2 {
        for i in 0..cabinets.len() {
            if known[i] {
                continue;
            }
            let name = cabinets[i].name.clone();
            let to = cabinets[i].link_to.clone();
            let next = (0..cabinets.len()).find(|&j| {
                known[j] && (Some(&cabinets[j].name) == to.as_ref()
                    || cabinets[j].link_to.as_deref() == Some(&name))
            });
            if let Some(j) = next {
                (cabinets[i].u, cabinets[i].front) = (cabinets[j].u, cabinets[j].front);
                known[i] = true;
            }
        }
    }
    // runs: same front, same upper or base, back faces within 150 mm of each other
    let foot = |c: &Cabinet| union(c.bodies.iter().map(|(_, b)| *b));
    let back_at = |c: &Cabinet| {
        let b = [-c.front[0], -c.front[1]];
        foot(c).map_or(0.0, |f| {
            let x = if b[0] > 0.0 { f[1][0] } else { f[0][0] };
            let y = if b[1] > 0.0 { f[1][1] } else { f[0][1] };
            dot([x, y], b)
        })
    };
    let mut runs: Vec<(usize, f64, RunOf)> = Vec::new();
    for (i, c) in cabinets.iter().enumerate() {
        let (order, name) = wall(c.front);
        let at = back_at(c);
        let same = runs.iter_mut().find(|(o, a, r)| {
            *o == order && r.upper == c.upper && (a - at).abs() < 150.0
        });
        match same {
            Some((_, _, r)) => r.cabinets.push(i),
            None => runs.push((order, at, RunOf { wall: name.into(), cabinets: vec![i], upper: c.upper })),
        }
    }
    runs.sort_by(|a, b| (a.2.upper, a.0).cmp(&(b.2.upper, b.0)).then(b.1.total_cmp(&a.1)));
    let along = |i: usize| {
        let c = &cabinets[i];
        foot(c).map_or(0.0, |f| dot([mid(&f, 0), mid(&f, 1)], c.u))
    };
    let mut seen: Vec<(bool, String)> = Vec::new();
    let mut out = Vec::new();
    for (_, _, mut r) in runs {
        r.cabinets.sort_by(|&a, &b| along(a).total_cmp(&along(b)));
        let base = r.wall.clone();
        let n = seen.iter().filter(|(u, w)| *u == r.upper && *w == base).count();
        seen.push((r.upper, base.clone()));
        if n > 0 {
            r.wall = format!("{base} {}", n + 1);
        }
        out.push(r);
    }
    let mut numbers = vec![0; cabinets.len()];
    let mut next = 1;
    for r in &out {
        for &i in &r.cabinets {
            numbers[i] = next;
            next += 1;
        }
    }
    Layout { cabinets, runs: out, numbers, hardware, hardware_bodies: Vec::new() }
}

fn count(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).unwrap_or(0)
}

/// A length parameter in inches.
fn inches(c: &Cabinet, key: &str) -> f64 {
    let v = param(c, key).as_f64().unwrap_or(0.0);
    match param(c, "units").as_str() {
        Some("in") => v,
        _ => v / 25.4,
    }
}

/// The cabinet's name on the plan and in the schedule.
pub fn code(c: &Cabinet, codes: &Codes) -> String {
    let shape = param(c, "shape").as_str().unwrap_or("box");
    let (doors, drawers) = (count(param(c, "doors")), count(param(c, "drawers")));
    match shape {
        "L-shaped" => codes.corner_l.clone(),
        "diagonal" => codes.corner_d.clone(),
        _ if c.upper => codes.upper.clone(),
        _ if inches(c, "height") >= codes.tall_from_in => codes.tall.clone(),
        _ if drawers > 0 && doors == 0 => codes.drawers.replace("{n}", &drawers.to_string()),
        _ if drawers > 0 => codes.door_drawer.clone(),
        _ => codes.base.clone(),
    }
}

/// Its size: 24 W x 34-1/2 H x 23-5/8 D, or a corner's 36 x 36 x 34-1/2 H.
pub fn size(c: &Cabinet, shop: &Shop) -> String {
    let units = param(c, "units").as_str().unwrap_or("mm");
    let l = |k: &str| fmt::length(param(c, k).as_f64().unwrap_or(0.0), units, &shop.units, shop.fraction);
    match param(c, "shape").as_str() {
        Some("L-shaped") | Some("diagonal") => {
            format!("{} x {} x {} H", l("width"), l("return"), l("height"))
        }
        _ => format!("{} W x {} H x {} D", l("width"), l("height"), l("depth")),
    }
}

/// What it holds: 2 DR, 1 DWR, 4 SHELVES.
pub fn contents(c: &Cabinet) -> String {
    let mut parts = Vec::new();
    match (param(c, "shape").as_str(), param(c, "doors")) {
        (Some("L-shaped"), _) => parts.push("BI-FOLD DR".to_string()),
        (Some("diagonal"), _) => parts.push("1 DR".to_string()),
        (_, d) if count(d) > 0 => parts.push(format!("{} DR", count(d))),
        _ => {}
    }
    let shape = param(c, "shape").as_str().unwrap_or("box");
    let drawers = count(param(c, "drawers"));
    if drawers > 0 && !(shape == "box" && count(param(c, "doors")) == 0) {
        parts.push(format!("{drawers} DWR"));
    }
    let shelves = count(param(c, "shelves"));
    if shelves > 1 {
        parts.push(format!("{shelves} SHELVES"));
    }
    parts.join(", ")
}

/// The number as the plan writes it: uppers in brackets.
pub fn tag(l: &Layout, i: usize) -> String {
    match l.cabinets[i].upper {
        true => format!("({})", l.numbers[i]),
        false => l.numbers[i].to_string(),
    }
}

/// The schedule as columns of text (number, name, size, contents), one line each, every column
/// the same number of lines so that notes set side by side line up.
pub fn schedule(l: &Layout, shop: &Shop) -> [Vec<String>; 4] {
    let mut cols: [Vec<String>; 4] = Default::default();
    let mut row = |a: String, b: String, c: String, d: String| {
        for (col, t) in cols.iter_mut().zip([a, b, c, d]) {
            col.push(if t.is_empty() { " ".into() } else { t });
        }
    };
    row("CABINET SCHEDULE".into(), "".into(), "".into(), "".into());
    for r in &l.runs {
        row("".into(), "".into(), "".into(), "".into());
        let title = if r.upper { format!("UPPERS - {}", r.wall) } else { r.wall.clone() };
        row(title, "".into(), "".into(), "".into());
        for &i in &r.cabinets {
            let c = &l.cabinets[i];
            row(tag(l, i), code(c, &shop.codes), size(c, shop), contents(c));
        }
    }
    cols
}

/// Where a cabinet's run ends along `u` (`s` +1 its far end, -1 its near end), at the back, on
/// the top (`top`) or the bottom of the body that reaches farthest: a corner a dimension can
/// hold on to.
pub fn end_at(c: &Cabinet, u: [f64; 2], s: f64, top: bool) -> Option<[f64; 3]> {
    let b = [-c.front[0], -c.front[1]];
    let d = [s * u[0] + b[0], s * u[1] + b[1]];
    let corner = |bx: &Box3| {
        let pick = |i: usize| if d[i] > 0.0 { bx[1][i] } else { bx[0][i] };
        [pick(0), pick(1), if top { bx[1][2] } else { bx[0][2] }]
    };
    // of corners in line, the highest for a top and the lowest for a bottom: a full top's
    // underside has no corner where the sides run past it
    let height = if top { 1.0 } else { -1.0 };
    let key = |p: &[f64; 3]| (dot([p[0], p[1]], [s * u[0], s * u[1]]), dot([p[0], p[1]], b), height * p[2]);
    c.bodies.iter().filter(|(n, _)| c.holds(n)).map(|(_, bx)| corner(bx)).max_by(|p, q| {
        let (a, b2) = (key(p), key(q));
        a.0.total_cmp(&b2.0).then(a.1.total_cmp(&b2.1)).then(a.2.total_cmp(&b2.2))
    })
}

/// The points of a run's chain dimension, each on a body of its cabinet: the run's near end,
/// then each cabinet's far end, and the near end of a cabinet with an opening before it. A run that starts against a corner cabinet of another run
/// starts at that corner's far side, so the dimension reads the corner's leg too. Each point is
/// past the one before (SolidCraft refuses a chain that isn't), and a cabinet inside another (a
/// rollout in a sink base) gives none.
pub fn chain(l: &Layout, r: &RunOf) -> Vec<(u64, [f64; 3])> {
    chain_at(l, r, true)
}

/// As `chain`, on the bodies' tops (`top`) or bottoms: a wall elevation dimensions its bases
/// below them and its uppers above.
pub fn chain_at(l: &Layout, r: &RunOf, top: bool) -> Vec<(u64, [f64; 3])> {
    let end = |c: &Cabinet, u: [f64; 2], s: f64| end_at(c, u, s, top);
    let mut points = Vec::new();
    // how far a cabinet reaches along the run, and in height
    let span = |i: usize, u: [f64; 2]| {
        union(l.cabinets[i].bodies.iter().map(|(_, b)| *b)).map(|b| {
            let a = dot([b[0][0], b[0][1]], u);
            let z = dot([b[1][0], b[1][1]], u);
            [a.min(z), a.max(z), b[0][2], b[1][2]]
        })
    };
    let Some(&first) = r.cabinets.first() else { return points };
    let u = l.cabinets[first].u;
    let holds = |a: [f64; 4], b: [f64; 4]| a[0] <= b[0] + 1.0 && a[1] >= b[1] - 1.0 && a[2] <= b[2] + 1.0 && a[3] >= b[3] - 1.0;
    let inside = |i: usize| {
        let Some(own) = span(i, u) else { return false };
        // of two that fill the same space, the first stands for both
        (r.cabinets.iter()).any(|&j| j != i && span(j, u).is_some_and(|o| holds(o, own) && (!holds(own, o) || j < i)))
    };
    let cabinets: Vec<usize> = r.cabinets.iter().copied().filter(|&i| !inside(i)).collect();
    let c0 = &l.cabinets[cabinets[0]];
    let along = |p: [f64; 3]| dot([p[0], p[1]], c0.u);
    // only a point past the one before goes on the line
    let add = |points: &mut Vec<(u64, [f64; 3])>, occurrence: u64, p: [f64; 3]| {
        if points.last().is_none_or(|&(_, last)| along(p) - along(last) > 1.0) {
            points.push((occurrence, p));
        }
    };
    let corner = c0.link_to.as_ref().and_then(|to| {
        (l.cabinets.iter())
            .find(|c| &c.name == to && c.entry == "corner" && !r.cabinets.iter().any(|&i| l.cabinets[i].name == c.name))
    });
    if let Some(k) = corner {
        let mut k2 = k.clone();
        k2.front = c0.front;
        if let Some(p) = end(&k2, c0.u, -1.0) {
            add(&mut points, k.occurrence, p);
        }
    }
    if let Some(p) = end(c0, c0.u, -1.0) {
        add(&mut points, c0.occurrence, p);
    }
    for (k, &i) in cabinets.iter().enumerate() {
        let c = &l.cabinets[i];
        // an opening before it (a range, a dishwasher, a fridge): its near end too, so the
        // opening reads as a width of its own
        if k > 0 {
            if let Some(near) = end(c, c0.u, -1.0) {
                add(&mut points, c.occurrence, near);
            }
        }
        if let Some(p) = end(c, c0.u, 1.0) {
            add(&mut points, c.occurrence, p);
        }
    }
    points
}

/// The plan's middle in the model (x, y): the middle of every cabinet's bodies.
fn centre(l: &Layout) -> [f64; 2] {
    let all = union(l.cabinets.iter().flat_map(|c| c.bodies.iter().map(|(_, b)| *b)));
    all.map_or([0.0, 0.0], |b| [mid(&b, 0), mid(&b, 1)])
}

/// Paper mm from the view's centre for a model point, at 1:`n`.
fn paper(p: [f64; 2], c: [f64; 2], n: f64) -> [f64; 2] {
    [(p[0] - c[0]) / n, (p[1] - c[1]) / n]
}

fn round2(p: [f64; 2]) -> Value {
    json!([(p[0] * 100.0).round() / 100.0, (p[1] * 100.0).round() / 100.0])
}

/// The commands that draw the plan on `sheet`, after the view: labels, dimensions, schedule.
/// `view` and `boundary` are `drawing.view.base`'s reply.
pub fn annotate(l: &Layout, shop: &Shop, view: &str, sheet: &str, n: f64, boundary: Box3, dims: bool, with_schedule: bool) -> Vec<(&'static str, Value)> {
    let mut out = Vec::new();
    let c = centre(l);
    let foot = |cab: &Cabinet| union(cab.bodies.iter().map(|(_, b)| *b));
    for (i, cab) in l.cabinets.iter().enumerate() {
        let Some(f) = foot(cab) else { continue };
        let at = paper([mid(&f, 0), mid(&f, 1)], c, n);
        let name = code(cab, &shop.codes);
        if cab.upper {
            // toward its back, clear of the base cabinet's label under it
            let b = [-cab.front[0], -cab.front[1]];
            let reach = (dot([f[1][0] - f[0][0], f[1][1] - f[0][1]], [b[0].abs(), b[1].abs()]) * 0.3) / n;
            let p = [at[0] + b[0] * reach, at[1] + b[1] * reach];
            out.push(("drawing.note.add", json!({"anchor": {"view": view}, "at": round2(p),
                "content": format!("{} {name}", tag(l, i)), "cap_mm": shop.label_cap * 0.5, "align": "centre"})));
        } else {
            out.push(("drawing.note.add", json!({"anchor": {"view": view}, "at": round2([at[0], at[1] + 2.5]),
                "content": tag(l, i), "cap_mm": shop.label_cap, "align": "centre"})));
            out.push(("drawing.note.add", json!({"anchor": {"view": view}, "at": round2([at[0], at[1] - 3.5]),
                "content": name, "cap_mm": shop.label_cap * 0.37, "align": "centre"})));
        }
    }
    if dims {
        for r in l.runs.iter().filter(|r| !r.upper) {
            let points = chain(l, r);
            let c0 = &l.cabinets[r.cabinets[0]];
            let b = [-c0.front[0], -c0.front[1]];
            // positive puts a dimension above or left of what it measures: the wall's side
            let side = if b[1] > 0.5 || b[0] < -0.5 { 1.0 } else { -1.0 };
            let direction = if c0.u[0].abs() > 0.5 { "horizontal" } else { "vertical" };
            let corner = |(occ, p): &(u64, [f64; 3])| json!({"point": p, "path": [occ]});
            match points.len() {
                0 | 1 => {}
                2 => out.push(("drawing.dimension.add", json!({"view": view, "offset_mm": side * 10.0,
                    "kind": {"linear": {"a": corner(&points[0]), "b": corner(&points[1]), "direction": direction}}}))),
                _ => {
                    out.push(("drawing.dimension.add", json!({"view": view, "offset_mm": side * 10.0,
                        "kind": {"chain": {"points": points.iter().map(corner).collect::<Vec<_>>(), "direction": direction}}})));
                    // the run's overall is the wall it fills: a site measure
                    out.push(("drawing.dimension.add", json!({"view": view, "offset_mm": side * 20.0,
                        "kind": {"linear": {"a": corner(&points[0]), "b": corner(points.last().unwrap()), "direction": direction}},
                        "override_text": crate::elevations::VERIFY})));
                }
            }
        }
    }
    // the view's name and scale under it
    let under = [boundary[0][0], boundary[0][1] - 22.0];
    out.push(("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": round2(under), "align": "left", "cap_mm": 6.0,
        "content": [{"text": "PLAN  \""}, {"field": {"source": "drawing", "key": "properties.description"}}, {"text": "\""}]})));
    out.push(("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": round2([under[0], under[1] - 8.0]), "align": "left", "cap_mm": 3.5,
        "content": format!("SCALE: {}", fmt::arch_scale(n, &shop.units))})));
    if with_schedule {
        let cols = schedule(l, shop);
        let mut x = shop.schedule_at[0];
        // a heading row (text in the first column only) runs on over the empty columns, so it
        // does not set the first column's width
        let heading = |i: usize| cols[1..].iter().all(|c| c[i] == " ");
        for col in cols.iter() {
            let widest = (col.iter().enumerate())
                .filter(|(i, _)| !heading(*i))
                .map(|(_, t)| t.chars().count())
                .max()
                .unwrap_or(0) as f64;
            out.push(("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": round2([x, shop.schedule_at[1]]),
                "align": "left", "cap_mm": shop.schedule_cap, "content": col.join("\n")})));
            x += widest * shop.schedule_cap * 0.88 + shop.schedule_cap * 2.5;
        }
    }
    out
}

/// The Plan entry: reads the design and the open drawing, then draws.
pub fn plan(params: &Value, shop: &Shop, run: &mut Run) -> Result<Value, String> {
    let drawing = crate::sheet::open_drawing(run)?;
    let sheets = drawing["sheets"].as_array().cloned().unwrap_or_default();
    let sheet = (sheets.iter().find(|s| s["name"] == shop.first_sheet.as_str()))
        .or(sheets.first())
        .and_then(|s| s["id"].as_str())
        .ok_or("the open drawing has no sheet")?
        .to_string();
    let scale = match params["scale"].as_str() {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => shop.plan_scale.clone(),
    };
    let n = fmt::scale_n(&scale)?;
    let l = match read(run) {
        Ok(l) => l,
        // doors, tables, treads: a plan of the design's parts instead
        Err(e) if e.starts_with("no Woodwork cabinets") => return crate::general::plan(params, shop, &drawing, &sheet, run),
        Err(e) => return Err(e),
    };
    let mut view_args = json!({"sheet": sheet, "view": "top", "scale": scale, "position_mm": shop.plan_at});
    // the shop's spot is for its own D-size sheet: on shorter paper the dimensions over the
    // plan would run off the top
    let tall = (drawing["sheets"].as_array().into_iter().flatten())
        .find(|s| s["id"] == sheet)
        .and_then(|s| s["size_mm"][1].as_f64());
    if let Some(tall) = tall.filter(|t| shop.plan_at[1] + 150.0 > *t) {
        view_args["position_mm"] = json!([shop.plan_at[0], (tall * 0.6).round()]);
    }
    if let Some(h) = l.hardware {
        view_args["hide"] = json!([[h]]);
    }
    let view = run("drawing.view.base", view_args)?;
    let id = view["view"].as_str().ok_or("drawing.view.base gave no view id")?.to_string();
    let boundary = [
        [view["boundary_mm"]["min"][0].as_f64().unwrap_or(0.0), view["boundary_mm"]["min"][1].as_f64().unwrap_or(0.0), 0.0],
        [view["boundary_mm"]["max"][0].as_f64().unwrap_or(0.0), view["boundary_mm"]["max"][1].as_f64().unwrap_or(0.0), 0.0],
    ];
    let dims = params["dimensions"].as_bool().unwrap_or(true);
    let with_schedule = params["schedule"].as_bool().unwrap_or(true);
    let steps = annotate(&l, shop, &id, &sheet, n, boundary, dims, with_schedule);
    for (cmd, args) in steps {
        run(cmd, args)?;
    }
    Ok(json!({
        "view": id,
        "sheet": sheet,
        "scale": scale,
        "cabinets": l.cabinets.len(),
        "runs": l.runs.iter().map(|r| json!({"wall": r.wall, "cabinets":
            r.cabinets.iter().map(|&i| json!([l.numbers[i], l.cabinets[i].name])).collect::<Vec<_>>()})).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;

    pub fn kitchen_pub() -> Layout {
        kitchen()
    }

    fn kitchen() -> Layout {
        let comps: Value = serde_json::from_str(include_str!("../fixtures/components.json")).unwrap();
        let measure: Value = serde_json::from_str(include_str!("../fixtures/measure.json")).unwrap();
        let md: BTreeMap<String, Value> = serde_json::from_str(include_str!("../fixtures/metadata.json")).unwrap();
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            match cmd {
                "component.list" => Ok(comps.clone()),
                "inspect.measure" => Ok(measure.clone()),
                "component.metadata" => Ok(md.get(args["component"].as_str().unwrap()).cloned().unwrap_or(json!({}))),
                _ => Err(format!("unexpected {cmd}")),
            }
        };
        read(&mut run).unwrap()
    }

    fn named(l: &Layout) -> Vec<(String, Vec<(usize, String)>)> {
        (l.runs.iter())
            .map(|r| (r.wall.clone(), r.cabinets.iter().map(|&i| (l.numbers[i], l.cabinets[i].name.clone())).collect()))
            .collect()
    }

    #[test]
    fn numbers_the_test_kitchen_by_wall() {
        let l = kitchen();
        assert_eq!(l.hardware, Some(2));
        let n = |s: &str| s.to_string();
        assert_eq!(named(&l), vec![
            (n("BACK WALL"), vec![(1, n("Tall")), (2, n("Base")), (3, n("Base 2")), (4, n("Sink")), (5, n("Corner"))]),
            (n("RIGHT WALL"), vec![(6, n("Return"))]),
            (n("BACK WALL"), vec![(7, n("Upper"))]),
        ]);
    }

    #[test]
    fn an_upper_without_a_wall_mount_is_one_by_its_height() {
        let l = kitchen();
        let mut cabinets = l.cabinets.clone();
        for c in &mut cabinets {
            c.params["wall_mount"] = json!("none");
        }
        assert_eq!(named(&layout(cabinets, None)), named(&l));
    }

    #[test]
    fn writes_the_schedule() {
        let l = kitchen();
        let shop = Shop::parse("{}").unwrap();
        let [num, code, size, what] = schedule(&l, &shop);
        assert_eq!(num.len(), code.len());
        assert_eq!(size.len(), what.len());
        let row = |i: usize| format!("{} | {} | {} | {}", num[i], code[i], size[i], what[i]);
        let rows: Vec<String> = (0..num.len()).map(row).collect();
        assert!(rows.contains(&"1 | TALL | 24 W x 84 H x 23-5/8 D | 2 DR, 4 SHELVES".to_string()), "{rows:#?}");
        assert!(rows.contains(&"2 | BASE | 24 W x 34-1/2 H x 23-5/8 D | 1 DR".to_string()));
        assert!(rows.contains(&"3 | DWR STACK 3 | 18 W x 34-1/2 H x 23-5/8 D |  ".to_string()), "{rows:#?}");
        assert!(rows.contains(&"5 | CORNER L | 36 x 36 x 34-1/2 H | BI-FOLD DR".to_string()));
        assert!(rows.contains(&"6 | DR / DWR | 30 W x 34-1/2 H x 23-5/8 D | 2 DR, 1 DWR".to_string()));
        assert!(rows.contains(&"(7) | UPPER | 36 W x 30 H x 14 D | 2 DR".to_string()));
        assert!(rows.contains(&"UPPERS - BACK WALL |   |   |  ".to_string()));
    }

    #[test]
    fn a_chain_runs_one_way_past_a_cabinet_inside_another() {
        let body = |name: &str, x: [f64; 2], z: [f64; 2]| (name.to_string(), [[x[0], 0.0, z[0]], [x[1], 600.0, z[1]]]);
        let cab = |name: &str, occurrence: u64, x: [f64; 2], z: [f64; 2]| Cabinet {
            name: name.into(),
            occurrence,
            entry: "cabinet".into(),
            params: json!({}),
            link_to: None,
            bodies: vec![body(name, x, z)],
            u: [1.0, 0.0],
            front: [0.0, -1.0],
            upper: false,
            materials: Default::default(),
            children: Vec::new(),
            own: Default::default(),
        };
        // a rollout inside the sink base, then a drawer stack that laps the sink by 19 mm
        let cabinets = vec![
            cab("Rollout", 1, [19.0, 896.0], [120.0, 280.0]),
            cab("Sink", 2, [0.0, 915.0], [0.0, 876.0]),
            cab("Drawers", 3, [896.0, 1600.0], [0.0, 876.0]),
        ];
        let r = RunOf { wall: "BACK WALL".into(), cabinets: vec![0, 1, 2], upper: false };
        let l = Layout { cabinets, runs: vec![r.clone()], numbers: vec![1, 2, 3], hardware: None, hardware_bodies: Vec::new() };
        let x: Vec<f64> = chain(&l, &r).iter().map(|(_, p)| p[0]).collect();
        assert_eq!(x, [0.0, 915.0, 1600.0]);

        // an applied panel named for the sink, outside its component, is not held on to
        let mut l = l;
        l.cabinets[1].own = ["Sink".to_string()].into();
        l.cabinets[1].bodies.push(body("Sink Blind Panel", [915.0, 934.0], [0.0, 876.0]));
        let r = l.runs[0].clone();
        let x: Vec<f64> = chain(&l, &r).iter().map(|(_, p)| p[0]).collect();
        assert_eq!(x, [0.0, 915.0, 1600.0]);
    }

    #[test]
    fn chains_read_the_runs() {
        let l = kitchen();
        let gaps = |r: &RunOf| {
            let p = chain(&l, r);
            let u = l.cabinets[r.cabinets[0]].u;
            p.windows(2).map(|w| ((dot([w[1].1[0], w[1].1[1]], u) - dot([w[0].1[0], w[0].1[1]], u)) / 25.4 * 16.0).round() / 16.0).collect::<Vec<_>>()
        };
        assert_eq!(gaps(&l.runs[0]), vec![24.0, 24.0, 18.0, 36.0, 36.0]);
        assert_eq!(gaps(&l.runs[1]), vec![36.0, 30.0]);
    }

    #[test]
    fn an_opening_reads_as_its_own_width() {
        // a 30 in range opening between Base 2 and the Sink: the Sink and Corner move along
        let mut l = kitchen();
        let shift = 762.0;
        for c in l.cabinets.iter_mut().filter(|c| c.name == "Sink" || c.name == "Corner") {
            for (_, b) in c.bodies.iter_mut() {
                b[0][0] += shift;
                b[1][0] += shift;
            }
        }
        let p = chain(&l, &l.runs[0]);
        let u = l.cabinets[l.runs[0].cabinets[0]].u;
        let gaps: Vec<f64> = p.windows(2)
            .map(|w| ((dot([w[1].1[0], w[1].1[1]], u) - dot([w[0].1[0], w[0].1[1]], u)) / 25.4 * 16.0).round() / 16.0)
            .collect();
        assert_eq!(gaps, vec![24.0, 24.0, 18.0, 30.0, 36.0, 36.0]);
    }

    #[test]
    fn annotates_within_the_budget() {
        let l = kitchen();
        let shop = Shop::parse("{}").unwrap();
        let b = [[153.95, 310.15, 0.0], [446.05, 449.85, 0.0]];
        let steps = annotate(&l, &shop, "v", "s", 12.0, b, true, true);
        let dims = steps.iter().filter(|(c, _)| *c == "drawing.dimension.add").count();
        assert_eq!(dims, 4); // each wall's chain and overall (the right wall's from the corner's far side)
        assert!(steps.len() < 40);
        // the Tall cabinet's number sits at its middle on paper: (-609.6 - 838.2) / 12
        let tall = steps.iter().find(|(_, a)| a["content"] == "1").unwrap();
        assert_eq!(tall.1["at"][0], json!(-120.65));
    }
}

#[cfg(test)]
mod dump {
    /// `DUMP_VIEW=<id> cargo test dump -- --nocapture` prints the plan's commands for the test
    /// kitchen, to try them through MCP.
    #[test]
    fn dump() {
        let Ok(view) = std::env::var("DUMP_VIEW") else { return };
        let l = super::tests::kitchen_pub();
        let shop = crate::shop::Shop::parse(include_str!("../examples/arch-d/shop.json")).unwrap();
        let b = [[153.95, 310.15, 0.0], [446.05, 449.85, 0.0]];
        let steps = super::annotate(&l, &shop, &view, "96jf3s6cdj2tq", 12.0, b, true, true);
        let out: Vec<_> = steps.into_iter().map(|(c, a)| serde_json::json!({"command": c, "params": a})).collect();
        std::fs::write("/tmp/steps.json", serde_json::to_string(&out).unwrap()).unwrap();
    }
}
