//! Assembly sheets: one sheet for each different assembly, for the people who build it, to the
//! rules in docs/assembly-sheet-rules.md:
//!
//! - matching cabinets share one sheet, their plan numbers as its mark and their count as QTY; a
//!   different size, contents, part, material or hardware count makes a different assembly;
//! - each base run's toe kick (its cabinets' plinth or kick boards) is an assembly of its own,
//!   TK1, TK2, on its own sheet;
//! - 8.5 x 11 portrait, one page per assembly, no title block (`assembly.paper` "drawing" keeps
//!   the drawing's own paper);
//! - top to bottom: a header (the mark large on the left with a one-line description; the job,
//!   size, QTY, sheet number of all of them, wall and scale on the right), the views (an axo
//!   with width, depth and height, and the front; a toe kick's axo and top), the parts list
//!   (item, qty, part, material as thickness and name, size; case parts first, fronts last), the
//!   hardware counted from the model, and short notes;
//! - text never smaller than 3/32 in: when a sheet is full the views get smaller, not the text.
//!
//! The first sheet is used when nothing is on it yet; the rest are added after the last sheet. A
//! sheet whose name is already in the drawing is left alone, so running it again adds only the
//! assemblies that are new.

use crate::fmt;
use crate::plan::{self, union, Box3, Cabinet, Layout};
use crate::shop::Shop;
use crate::Run;
use serde_json::{json, Value};

/// The scales a picture may be drawn at, 1:n, largest first.
pub const LADDER: [f64; 12] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 96.0];

/// Host calls one sheet may take: the sheet and its paper, two views, its parts' edges, three
/// dimensions and its notes.
const PER_SHEET: usize = 26;
/// What a run may spend in all (SolidCraft's limit is 256), leaving room to read the design.
const BUDGET: usize = 240;

/// Letter paper, portrait, mm.
pub const LETTER: [f64; 2] = [215.9, 279.4];
/// The smallest text on a sheet: 3/32 in, on a capital.
pub const MIN_CAP: f64 = 2.38;
/// A note's line pitch, in text heights (measured on SolidCraft 0.64's sheets).
pub const LINE: f64 = 1.667;
/// The width of a capital, in text heights, for laying out columns.
pub const CHAR: f64 = 0.95;

/// How a sheet is laid out: its size, margin and text heights, mm.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub size: [f64; 2],
    pub margin: f64,
    /// Room kept clear down the right edge for a title strip (none on letter paper).
    pub strip: f64,
    pub cap: f64,
    pub mark_cap: f64,
}

impl Page {
    /// The shop's `assembly` settings (`margin_mm`, `cap_mm`, `header_cap_mm`) on a sheet of
    /// `size`; `letter` when the plugin made the sheet letter paper itself.
    pub fn for_sheet(shop: &Shop, size: [f64; 2], letter: bool) -> Page {
        let a = &shop.assembly;
        Page {
            size,
            margin: a["margin_mm"].as_f64().unwrap_or(12.0).max(10.2),
            strip: if letter { 0.0 } else { 0.08 * size[0] + 3.0 },
            cap: a["cap_mm"].as_f64().unwrap_or(2.5).max(MIN_CAP),
            mark_cap: a["header_cap_mm"].as_f64().unwrap_or(7.0).max(MIN_CAP),
        }
    }

    fn pitch(&self) -> f64 {
        LINE * self.cap
    }

    fn x1(&self) -> f64 {
        self.size[0] - self.margin - self.strip
    }
}

/// Whether the sheets are made letter paper (the default) or keep the drawing's.
pub fn letter_paper(shop: &Shop) -> bool {
    shop.assembly["paper"].as_str().unwrap_or("letter") != "drawing"
}

/// The largest scale on the ladder at which a W x H x D box, drawn iso, fits in `w` x `h` mm
/// with room round it for a row of dimensions.
pub fn fit_scale(width: f64, height: f64, depth: f64, w: f64, h: f64) -> f64 {
    let (iso_w, iso_h) = (0.866 * (width + depth), height + 0.5 * (width + depth));
    let room = 28.0;
    (LADDER.iter().copied())
        .find(|n| iso_w / n <= w - room && iso_h / n <= h - room)
        .unwrap_or(*LADDER.last().unwrap())
}

/// The standard iso view that looks at the cabinet from its front and right: the eye stands
/// out in front of it and toward its Side R (`u`).
pub fn iso_for(c: &Cabinet) -> &'static str {
    let eye = [c.front[0] + c.u[0], c.front[1] + c.u[1]];
    match (eye[0] > 0.0, eye[1] > 0.0) {
        (true, false) => "iso_front_right",
        (false, false) => "iso_front_left",
        (true, true) => "iso_back_right",
        (false, true) => "iso_back_left",
    }
}

/// A corner of a body's box: toward the cabinet's Side R (`su` +1) or Side L (-1), its front
/// (`sf` +1) or back (-1), its top (`top`) or bottom.
fn corner(c: &Cabinet, b: &Box3, su: f64, sf: f64, top: bool) -> [f64; 3] {
    let d = [su * c.u[0] + sf * c.front[0], su * c.u[1] + sf * c.front[1]];
    // exact: SolidCraft finds a corner only at its own coordinates, so no rounding
    let pick = |i: usize| if d[i] > 0.0 { b[1][i] } else { b[0][i] };
    [pick(0), pick(1), if top { b[1][2] } else { b[0][2] }]
}

fn side(c: &Cabinet, s: &str) -> Option<Box3> {
    let want = format!("{} {s}", c.name);
    c.bodies.iter().find(|(n, _)| *n == want).map(|(_, b)| *b)
}

/// A side's edges as `model.edges` lists them, with the side's body name.
pub struct Edges<'a> {
    pub body: String,
    pub list: &'a [Value],
}

fn end(e: &Value, k: &str) -> Option<[f64; 3]> {
    let v = &e[k];
    Some([v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64()?])
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 0.01)
}

/// A corner as a dimension takes it: the two of a side's edges that meet there, by body and
/// index, so that a corner other bodies share too (a side against its neighbour) is never
/// ambiguous; the bare point when the side has no two edges there.
fn corner_ref(c: &Cabinet, e: &Edges, p: [f64; 3]) -> Value {
    let meeting: Vec<Value> = (e.list.iter())
        .filter(|x| end(x, "start").is_some_and(|q| near(q, p)) || end(x, "end").is_some_and(|q| near(q, p)))
        .take(2)
        // the path goes on the corner, not on its edges
        .map(|x| json!({"body": e.body, "index": x["index"]}))
        .collect();
    match meeting.len() {
        2 => json!({"edges": meeting, "path": [c.occurrence]}),
        _ => json!({"point": p, "path": [c.occurrence]}),
    }
}

/// The way to the right on paper in the cabinet's axo view, on the floor plan.
fn screen_right(c: &Cabinet) -> [f64; 2] {
    let eye = [c.front[0] + c.u[0], c.front[1] + c.u[1]];
    [-eye[1], eye[0]]
}

/// The part the height dimension goes on: of the parts as tall as the cabinet, the one that
/// reaches farthest right on paper, so that the dimension stands on the outline. That is
/// Side R on a box cabinet; on a corner cabinet, whose sides stand square, it can be another.
pub fn height_body(c: &Cabinet) -> Option<String> {
    let (lo, hi) = c.bodies.iter().fold((f64::MAX, f64::MIN), |(a, b), (_, x)| (a.min(x[0][2]), b.max(x[1][2])));
    let right = screen_right(c);
    let reach = |b: &Box3| {
        [b[0][0], b[1][0]].iter().flat_map(|&x| [b[0][1], b[1][1]].map(|y| x * right[0] + y * right[1]))
            .fold(f64::MIN, f64::max)
    };
    (c.bodies.iter())
        .filter(|(n, b)| c.holds(n) && b[1][2] - b[0][2] > 0.95 * (hi - lo))
        .max_by(|(_, a), (_, b)| reach(a).total_cmp(&reach(b)))
        .map(|(n, _)| n.clone())
}

/// The cabinet's width, depth and height dimensions on its axo view, in true length, on edges
/// of its outline so that their lines stand clear of it: width along the top back edge and
/// depth along Side L's top edge (both above), height on an upright edge of `eh`, the
/// full-height part farthest right on paper (`height_body`), to its right. On the top front edge a dimension would lie over the top face. A corner
/// cabinet, whose sides stand square, gets its height only.
pub fn dimensions(c: &Cabinet, view: &str, el: &Edges, er: &Edges, eh: &Edges) -> Vec<Value> {
    let (Some(l), Some(r)) = (side(c, "Side L"), side(c, "Side R")) else { return Vec::new() };
    let linear = |a: Value, b: Value, offset: f64| {
        json!({"view": view, "offset_mm": offset, "kind": {"linear": {"a": a, "b": b, "reading": "true"}}})
    };
    let mut out = Vec::new();
    if c.entry != "corner" {
        let back_left_top = corner(c, &l, -1.0, -1.0, true);
        let back_right_top = corner(c, &r, 1.0, -1.0, true);
        let front_left_top = corner(c, &l, -1.0, 1.0, true);
        out.push(linear(corner_ref(c, el, back_left_top), corner_ref(c, er, back_right_top), 10.0));
        out.push(linear(corner_ref(c, el, front_left_top), corner_ref(c, el, back_left_top), 10.0));
    }
    let right = screen_right(c);
    let upright = |x: &Value| match (end(x, "start"), end(x, "end")) {
        (Some(a), Some(b)) => (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01 && (a[2] - b[2]).abs() > 1.0,
        _ => false,
    };
    let tall = |x: &Value| (end(x, "start").unwrap()[2] - end(x, "end").unwrap()[2]).abs();
    let reach = |x: &Value| {
        let a = end(x, "start").unwrap();
        a[0] * right[0] + a[1] * right[1]
    };
    let best = [eh]
        .into_iter()
        .flat_map(|e| e.list.iter().filter(|x| upright(x)).map(move |x| (e, x)))
        .max_by(|(_, a), (_, b)| {
            // the full-height edges first, then the one farthest right
            (tall(a) > tall(b) + 1.0).cmp(&(tall(b) > tall(a) + 1.0))
                .then(reach(a).total_cmp(&reach(b)))
        });
    if let Some((e, x)) = best {
        out.push(json!({"view": view, "offset_mm": -8.0, "kind": {"length": {"edge":
            {"body": e.body, "index": x["index"], "path": [c.occurrence]}, "reading": "true"}}}));
    }
    out
}

/// A body's part name: the cabinet's name taken off, a last L, R or number dropped, so Door L
/// and Door R are one part twice. In capitals.
pub fn part_name(cabinet: &str, body: &str) -> String {
    let own = body.strip_prefix(cabinet).unwrap_or(body).trim();
    let mut words: Vec<&str> = own.split_whitespace().collect();
    if words.len() > 1 {
        let last = *words.last().unwrap();
        if last == "L" || last == "R" || last.chars().all(|ch| ch.is_ascii_digit()) {
            words.pop();
        }
    }
    words.join(" ").to_uppercase()
}

/// One row of a parts list: how many in one assembly, the part, its material (thickness and
/// name) and size (longest first, the thickness last). `order` puts case parts first, then
/// drawer boxes and rollouts, and fronts last.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub name: String,
    pub qty: usize,
    pub material: String,
    pub size: String,
    pub order: u8,
}

/// A body's name in its cabinet: "Sink Door L" is "Door L".
fn own<'a>(c: &Cabinet, body: &'a str) -> &'a str {
    body.strip_prefix(&*c.name).unwrap_or(body).trim()
}

/// Whether a cabinet's part is its toe kick: Woodwork's plinth (and its return) or kick board.
pub fn is_kick(own: &str) -> bool {
    matches!(own.split_whitespace().next(), Some("Plinth" | "Kick" | "Toe"))
}

fn order(own: &str) -> u8 {
    match crate::report::kind(own) {
        "case" | "frames" | "moldings" => 0,
        "drawer_boxes" => 1,
        "rollouts" => 2,
        _ => 3,
    }
}

/// A part's material as the list writes it: its thickness and full name, "3/4 Mahogany"; a name
/// that starts with its thickness already ("3/4 Prefinished Maple Plywood") as it is. A body
/// with no material says so rather than guess.
pub fn material(name: &str, thick_mm: f64, shop: &Shop) -> String {
    let t = match shop.units.as_str() {
        "mm" => format!("{} mm", fmt::length(thick_mm, "mm", "mm", shop.fraction)),
        _ => fmt::length(thick_mm, "mm", &shop.units, shop.fraction),
    };
    let name = name.trim();
    let text = if name.is_empty() {
        format!("{t}, NO MATERIAL IN MODEL")
    } else if name.starts_with(|ch: char| ch.is_ascii_digit()) {
        name.to_string()
    } else {
        format!("{t} {name}")
    };
    if shop.uppercase { text.to_uppercase() } else { text }
}

/// One body as a piece of a parts list.
struct Piece {
    name: String,
    side: &'static str,
    size: String,
    material: String,
    order: u8,
}

fn piece(c: &Cabinet, body: &str, b: &Box3, shop: &Shop) -> Piece {
    let mut s = [0, 1, 2].map(|i| b[1][i] - b[0][i]);
    s.sort_by(|a, b| b.total_cmp(a));
    let own = own(c, body);
    let side = match own.split_whitespace().last() {
        Some("L") => "LEFT",
        Some("R") => "RIGHT",
        _ => "",
    };
    Piece {
        name: part_name(&c.name, body),
        side,
        size: s.map(|v| fmt::length(v, "mm", &shop.units, shop.fraction)).join(" x "),
        material: material(c.materials.get(body).map_or("", String::as_str), s[2], shop),
        order: order(own),
    }
}

/// Pieces alike in name, size and material counted as one row. Two rows of one name (a left
/// side in the door material, a right one in the case's) say which side each is.
fn group(pieces: Vec<Piece>) -> Vec<Part> {
    let mut out: Vec<(Part, Vec<&'static str>)> = Vec::new();
    for p in pieces {
        match out.iter_mut().find(|(r, _)| r.name == p.name && r.size == p.size && r.material == p.material) {
            Some((r, sides)) => {
                r.qty += 1;
                sides.push(p.side);
            }
            None => out.push((Part { name: p.name, qty: 1, material: p.material, size: p.size, order: p.order }, vec![p.side])),
        }
    }
    let names: Vec<String> = out.iter().map(|(r, _)| r.name.clone()).collect();
    for (r, sides) in out.iter_mut() {
        let shared = names.iter().filter(|n| **n == r.name).count() > 1;
        if shared && !sides[0].is_empty() && sides.iter().all(|s| *s == sides[0]) {
            r.name = format!("{} {}", sides[0], r.name);
        }
    }
    let mut rows: Vec<Part> = out.into_iter().map(|(r, _)| r).collect();
    rows.sort_by_key(|r| r.order);
    rows
}

/// The cabinet's parts from its bodies' boxes, a base's toe kick left out (it has its own
/// sheet). The sizes are boxes, so a shaped part reads its overall size.
pub fn parts(c: &Cabinet, shop: &Shop) -> Vec<Part> {
    group((c.bodies.iter())
        .filter(|(n, _)| c.upper || !is_kick(own(c, n)))
        .map(|(n, b)| piece(c, n, b, shop))
        .collect())
}

/// The cabinet's hardware, counted from the model's hardware bodies
/// (`HW hinge (Sink:1/Sink Door L:1/HW hinge:20)`): item and quantity, in the order first met.
pub fn hardware(l: &Layout, c: &Cabinet) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for b in &l.hardware_bodies {
        let Some((what, path)) = b.split_once(" (") else { continue };
        if path.split(':').next() != Some(&*c.name) {
            continue;
        }
        let item = what.trim_start_matches("HW ").trim().to_uppercase();
        match out.iter_mut().find(|(i, _)| *i == item) {
            Some(row) => row.1 += 1,
            None => out.push((item, 1)),
        }
    }
    out
}

fn tag(l: &Layout, i: usize) -> String {
    match l.cabinets[i].upper {
        true => format!("({})", l.numbers[i]),
        false => l.numbers[i].to_string(),
    }
}

/// What makes two cabinets one assembly: everything the sheet shows of them.
fn signature(l: &Layout, i: usize, shop: &Shop) -> String {
    let c = &l.cabinets[i];
    format!(
        "{}|{}|{}|{}|{:?}|{:?}",
        c.upper,
        plan::code(c, &shop.codes),
        plan::size(c, shop),
        plan::contents(c),
        parts(c, shop),
        hardware(l, c)
    )
}

/// The cabinets as assemblies: matching ones together, each group in plan order.
pub fn groups(l: &Layout, shop: &Shop) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..l.cabinets.len()).collect();
    order.sort_by_key(|&i| l.numbers[i]);
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for i in order {
        let s = signature(l, i, shop);
        match out.iter_mut().find(|(k, _)| *k == s) {
            Some((_, g)) => g.push(i),
            None => out.push((s, vec![i])),
        }
    }
    out.into_iter().map(|(_, g)| g).collect()
}

/// An assembly's mark: its cabinets' plan numbers, "1, 4, 6".
pub fn mark(l: &Layout, g: &[usize]) -> String {
    g.iter().map(|&i| tag(l, i)).collect::<Vec<_>>().join(", ")
}

/// The sheet's name: its mark and its name, "1, 4 BASE".
pub fn sheet_name(l: &Layout, g: &[usize], shop: &Shop) -> String {
    format!("{} {}", mark(l, g), plan::code(&l.cabinets[g[0]], &shop.codes))
}

fn wall_of(l: &Layout, i: usize) -> String {
    (l.runs.iter())
        .find(|r| r.cabinets.contains(&i))
        .map(|r| if r.upper { format!("UPPERS - {}", r.wall) } else { r.wall.clone() })
        .unwrap_or_default()
}

/// The wall an assembly's cabinets stand on, or SEVERAL WALLS.
fn walls_of(l: &Layout, g: &[usize]) -> String {
    let w = wall_of(l, g[0]);
    match g.iter().all(|&i| wall_of(l, i) == w) {
        true => w,
        false => "SEVERAL WALLS".into(),
    }
}

/// A base run's toe kick: the plinth and kick boards of its cabinets, as one assembly.
#[derive(Debug, Clone)]
pub struct Kick {
    pub mark: String,
    pub wall: String,
    pub cabinets: Vec<usize>,
    pub parts: Vec<Part>,
    /// Its overall length, height and depth, mm.
    pub size: [f64; 3],
}

/// Each base run's toe kick, TK1, TK2 in plan order, where its cabinets have one.
pub fn kicks(l: &Layout, shop: &Shop) -> Vec<Kick> {
    let mut out = Vec::new();
    for r in l.runs.iter().filter(|r| !r.upper) {
        let mut pieces = Vec::new();
        let mut boxes = Vec::new();
        for &i in &r.cabinets {
            let c = &l.cabinets[i];
            for (n, b) in c.bodies.iter().filter(|(n, _)| is_kick(own(c, n))) {
                pieces.push(piece(c, n, b, shop));
                boxes.push(*b);
            }
        }
        let Some(b) = union(boxes.into_iter()) else { continue };
        let u = l.cabinets[r.cabinets[0]].u;
        let (dx, dy) = (b[1][0] - b[0][0], b[1][1] - b[0][1]);
        let (along, across) = if u[0].abs() > u[1].abs() { (dx, dy) } else { (dy, dx) };
        out.push(Kick {
            mark: format!("TK{}", out.len() + 1),
            wall: r.wall.clone(),
            cabinets: r.cabinets.clone(),
            parts: group(pieces),
            size: [along, b[1][2] - b[0][2], across],
        });
    }
    out
}

fn round2(p: [f64; 2]) -> Value {
    json!([(p[0] * 100.0).round() / 100.0, (p[1] * 100.0).round() / 100.0])
}

/// Where a note of `lines` lines goes so that its first line hangs from `top`: SolidCraft
/// places a note by the middle of its block of lines (measured: a 16-line list at 3.2 mm
/// spans 80 mm round its `at`).
pub fn hang(top: [f64; 2], lines: usize, cap: f64) -> [f64; 2] {
    [top[0], top[1] - lines as f64 * LINE * cap / 2.0]
}

/// What one sheet says, apart from its views.
pub struct Text<'a> {
    pub mark: String,
    pub description: String,
    /// The header's right side under the job: size, QTY and sheet number, wall, scale.
    pub right: Vec<String>,
    pub parts: &'a [Part],
    /// None for an assembly whose hardware the plugin can't count (a toe kick).
    pub hardware: Option<&'a [(String, usize)]>,
    pub notes: Vec<String>,
}

/// A sheet's notes, top to bottom (header, parts list, hardware, notes), and the region left
/// for its views between the header and the parts list: [x0, y0, x1, y1].
pub fn sheet_notes(page: &Page, sheet: &str, t: &Text) -> (Vec<Value>, [f64; 4]) {
    let note = |at: [f64; 2], cap: f64, align: &str, content: Value| {
        json!({"anchor": {"sheet": sheet}, "at": round2(at), "align": align, "cap_mm": cap, "content": content})
    };
    let (cap, pitch, m) = (page.cap, page.pitch(), page.margin);
    let (x0, x1, top) = (m, page.x1(), page.size[1] - m);
    let mut out = Vec::new();
    // header: the mark and its description on the left, the job and the rest on the right
    let desc_cap = (cap * 1.2).max(MIN_CAP);
    out.push(note(hang([x0, top], 1, page.mark_cap), page.mark_cap, "left", json!(t.mark)));
    let desc_top = top - page.mark_cap * LINE;
    out.push(note(hang([x0, desc_top], 1, desc_cap), desc_cap, "left", json!(t.description)));
    let job = json!([{"field": {"source": "drawing", "key": "properties.project"}}, {"text": "  "},
        {"field": {"source": "drawing", "key": "properties.description"}}]);
    out.push(note(hang([x1, top], 1, desc_cap), desc_cap, "right", job));
    let right_top = top - desc_cap * LINE - 1.0;
    out.push(note(hang([x1, right_top], t.right.len(), cap), cap, "right", json!(t.right.join("\n"))));
    let header_low = (desc_top - desc_cap * LINE).min(right_top - t.right.len() as f64 * pitch) - 3.0;
    // columns of text, each as wide as its widest line
    let columns = |y_top: f64, cols: Vec<Vec<String>>, out: &mut Vec<Value>| {
        let mut x = x0;
        for col in cols {
            let wide = col.iter().map(|s| s.chars().count()).max().unwrap_or(0) as f64;
            out.push(note(hang([x, y_top], col.len(), cap), cap, "left", json!(col.join("\n"))));
            x += wide * cap * CHAR + cap * 2.0;
        }
    };
    let mut y = m;
    // notes at the foot, five at most
    if !t.notes.is_empty() {
        let mut lines = vec!["NOTES".to_string()];
        lines.extend(t.notes.iter().take(5).cloned());
        columns(y + lines.len() as f64 * pitch, vec![lines.clone()], &mut out);
        y += lines.len() as f64 * pitch + cap;
    }
    // hardware above them
    if let Some(hw) = t.hardware {
        match hw.is_empty() {
            true => {
                columns(y + pitch, vec![vec!["HARDWARE: NONE IN THE MODEL".to_string()]], &mut out);
                y += pitch + cap;
            }
            false => {
                let mut qty = vec!["QTY".to_string()];
                let mut item = vec!["HARDWARE".to_string()];
                for (i, n) in hw {
                    qty.push(n.to_string());
                    item.push(i.clone());
                }
                columns(y + qty.len() as f64 * pitch, vec![qty.clone(), item], &mut out);
                y += qty.len() as f64 * pitch + cap;
            }
        }
    }
    // the parts list above the hardware
    let mut cols: Vec<Vec<String>> =
        ["ITEM", "QTY", "PART", "MATERIAL", "SIZE (L x W x T)"].iter().map(|h| vec![h.to_string()]).collect();
    for (k, p) in t.parts.iter().enumerate() {
        cols[0].push((k + 1).to_string());
        cols[1].push(p.qty.to_string());
        cols[2].push(p.name.clone());
        // a dash, not an empty line: trailing empty lines are trimmed and shift the column
        let cell = |v: &str| if v.is_empty() { "-".to_string() } else { v.to_string() };
        cols[3].push(cell(&p.material));
        cols[4].push(cell(&p.size));
    }
    let rows = cols[0].len() as f64;
    columns(y + rows * pitch, cols, &mut out);
    y += rows * pitch + 4.0;
    (out, [x0, y, x1, header_low])
}

/// The largest scale on the ladder at which a W x H x D cabinet fits the views region: its axo
/// on the left (with room for its dimensions) and its front view on the right.
pub fn fit_views(width: f64, height: f64, depth: f64, region: [f64; 4]) -> (f64, [f64; 2], [f64; 2]) {
    let [x0, y0, x1, y1] = region;
    let split = x0 + 0.62 * (x1 - x0);
    let n_axo = fit_scale(width, height, depth, split - x0, y1 - y0);
    let n_front = (LADDER.iter().copied())
        .find(|n| width / n <= x1 - split - 12.0 && height / n <= y1 - y0 - 12.0)
        .unwrap_or(*LADDER.last().unwrap());
    let n = n_axo.max(n_front);
    let mid = (y0 + y1) / 2.0;
    (n, [(x0 + split) / 2.0, mid], [(split + x1) / 2.0, mid])
}

/// A toe kick's views: its axo above and its top view below, at one scale.
pub fn fit_kick(size: [f64; 3], region: [f64; 4]) -> (f64, [f64; 2], [f64; 2]) {
    let [x0, y0, x1, y1] = region;
    let split = y0 + 0.45 * (y1 - y0);
    let [len, h, d] = size;
    let n_axo = fit_scale(len, h, d, x1 - x0, y1 - split);
    let n_top = (LADDER.iter().copied())
        .find(|n| len / n <= x1 - x0 - 12.0 && d / n <= split - y0 - 12.0)
        .unwrap_or(*LADDER.last().unwrap());
    let x = (x0 + x1) / 2.0;
    (n_axo.max(n_top), [x, (split + y1) / 2.0], [x, (y0 + split) / 2.0])
}

/// What a toe kick's views leave out of its run's cabinets: the hardware, the doors and drawers
/// (`hide`), and every one of the cabinets' own bodies that is not the kick (`hide_bodies`).
pub fn kick_hidden(l: &Layout, k: &Kick) -> (Value, Value) {
    let mut hide: Vec<Value> = l.hardware.into_iter().map(|h| json!([h])).collect();
    let mut bodies = Vec::new();
    for &i in &k.cabinets {
        let c = &l.cabinets[i];
        for (_, occ) in &c.children {
            hide.push(json!([c.occurrence, occ]));
        }
        let in_child = |n: &str| (c.children.iter()).any(|(cn, _)| n.strip_prefix(&**cn).is_some_and(|r| r.is_empty() || r.starts_with(' ')));
        for (n, _) in c.bodies.iter().filter(|(n, _)| c.holds(n) && !is_kick(own(c, n)) && !in_child(n)) {
            bodies.push(json!({"path": [c.occurrence], "body": n}));
        }
    }
    (json!(hide), json!(bodies))
}

/// The bodies a toe kick's view still draws (`drawing.view.inspect`'s `bodies`) that are not
/// the kick's, as `hide_bodies` entries.
pub fn still_drawn(l: &Layout, k: &Kick, inspect: &Value) -> Vec<Value> {
    let kick = |body: &str| {
        k.cabinets.iter().any(|&i| {
            let c = &l.cabinets[i];
            body.strip_prefix(&*c.name).is_some_and(|r| r.starts_with(' ')) && is_kick(own(c, body))
        })
    };
    (inspect["bodies"].as_array().into_iter().flatten())
        .filter(|b| b["drawn"] != false)
        .filter(|b| b["body"].as_str().is_some_and(|n| !kick(n)))
        .map(|b| json!({"path": b["path"], "body": b["body"]}))
        .collect()
}

/// Makes the next sheet: the first one when nothing is on it yet, else a new one after the last;
/// letter portrait with no title block unless the shop keeps the drawing's paper.
pub fn new_sheet(run: &mut Run, first_free: &mut Option<String>, name: &str, letter: bool) -> Result<String, String> {
    let mut args = json!({"name": name});
    if letter {
        args["size"] = json!({"standard": "letter"});
        args["orientation"] = json!("portrait");
        args["title_block"] = Value::Null;
    }
    match first_free.take() {
        Some(id) => {
            args["sheet"] = json!(id);
            run("drawing.sheet.set", args)?;
            Ok(id)
        }
        None => {
            let added = run("drawing.sheet.add", args)?;
            Ok(added["sheet"].as_str().ok_or("drawing.sheet.add gave no sheet id")?.to_string())
        }
    }
}

/// The cabinets the user chose: those selected (any of their bodies, or the cabinet itself), or
/// every one. In plan order.
pub fn chosen(l: &Layout, which: &str, selection: &Value) -> Result<Vec<usize>, String> {
    let mut order: Vec<usize> = (0..l.cabinets.len()).collect();
    order.sort_by_key(|&i| l.numbers[i]);
    if which != "selected" {
        return Ok(order);
    }
    let items = selection["items"].as_array().cloned().unwrap_or_default();
    let picked = |i: usize| {
        let c = &l.cabinets[i];
        items.iter().any(|it| {
            let path = it["occurrence_path"].as_array().or(it["path"].as_array());
            let top = path.and_then(|p| p.first()).and_then(Value::as_u64);
            top == Some(c.occurrence)
                || it["component"]["name"].as_str() == Some(&c.name)
                || it["body"].as_str().is_some_and(|b| b.strip_prefix(&*c.name).is_some_and(|r| r.starts_with(' ')))
        })
    };
    let out: Vec<usize> = order.into_iter().filter(|&i| picked(i)).collect();
    if out.is_empty() {
        return Err("no cabinet is selected: select one or more cabinets in the model (Ctrl for several), or choose All cabinets".into());
    }
    Ok(out)
}

/// The Assembly sheets entry.
pub fn assembly(params: &Value, shop: &Shop, run: &mut Run) -> Result<Value, String> {
    let which = params["cabinets"].as_str().unwrap_or("selected");
    let selection = match which {
        "selected" => run("selection.get", json!({"detail": false}))?,
        _ => Value::Null,
    };
    let l = plan::read(run)?;
    let picked = chosen(&l, which, &selection)?;
    // whole assemblies: a group is drawn when any of its cabinets is chosen, and counts them all
    let todo: Vec<Vec<usize>> = groups(&l, shop).into_iter().filter(|g| g.iter().any(|i| picked.contains(i))).collect();
    let kicks: Vec<Kick> = kicks(&l, shop).into_iter().filter(|k| k.cabinets.iter().any(|i| picked.contains(i))).collect();
    let drawing = crate::sheet::open_drawing(run)?;
    let sheets = drawing["sheets"].as_array().cloned().unwrap_or_default();
    let first = sheets.first().ok_or("the open drawing has no sheet")?;
    let letter = letter_paper(shop);
    let size = match letter {
        true => LETTER,
        false => [first["size_mm"][0].as_f64().unwrap_or(431.8), first["size_mm"][1].as_f64().unwrap_or(279.4)],
    };
    let page = Page::for_sheet(shop, size, letter);
    // fractions wherever the shop works in inches: a new drawing for these sheets may not have
    // its units set, and decimals (23.62) are no use in the shop
    let fractions = shop.units == "in" && [2, 4, 8, 16, 32, 64].contains(&shop.fraction);
    let exists = |name: &str| sheets.iter().any(|s| s["name"] == name);
    let mut first_free = (first["views"].as_array().is_none_or(|v| v.is_empty()))
        .then(|| first["id"].as_str().unwrap_or_default().to_string());
    let room = BUDGET.saturating_sub(10 + l.cabinets.len() * 2) / PER_SHEET;
    let total = todo.len() + kicks.len();
    let mut made = Vec::new();
    let mut skipped = Vec::new();
    let mut left_out = Vec::new();
    let mut problems = Vec::new();
    let kick_of = |i: usize| kicks.iter().find(|k| k.cabinets.contains(&i)).map(|k| k.mark.clone());
    for (number, g) in todo.iter().enumerate() {
        let name = sheet_name(&l, g, shop);
        if exists(&name) {
            skipped.push(name);
            continue;
        }
        if made.len() >= room {
            left_out.push(name);
            continue;
        }
        let i = g[0];
        let c = &l.cabinets[i];
        let sheet = new_sheet(run, &mut first_free, &name, letter)?;
        let rows = parts(c, shop);
        let hw = hardware(&l, c);
        let mut notes = Vec::new();
        if let Some(tk) = kick_of(i) {
            notes.push(format!("TOE KICK IS {tk}, ON ITS OWN SHEET."));
        }
        let contents = plan::contents(c);
        let mut text = Text {
            mark: mark(&l, g),
            description: match contents.is_empty() {
                true => plan::code(c, &shop.codes),
                false => format!("{} - {}", plan::code(c, &shop.codes), contents),
            },
            right: vec![
                plan::size(c, shop),
                format!("QTY {}    ASSEMBLY SHEET {} OF {}", g.len(), number + 1, total),
                walls_of(&l, g),
            ],
            parts: &rows,
            hardware: Some(&hw),
            notes,
        };
        let (_, region) = sheet_notes(&page, &sheet, &text);
        let depth = in_mm(c, "depth").max(if c.entry == "corner" { in_mm(c, "return") } else { 0.0 });
        let (n, axo_at, front_at) = fit_views(in_mm(c, "width"), in_mm(c, "height"), depth, region);
        text.right.push(format!("SCALE {}", fmt::arch_scale(n, &shop.units)));
        let (notes, _) = sheet_notes(&page, &sheet, &text);
        let hide = l.hardware.map(|h| json!([[h]]));
        let mut args = json!({"sheet": sheet, "view": iso_for(c), "scale": format!("1:{n}"),
            "position_mm": round2(axo_at), "source": {"occurrences": [[c.occurrence]]}});
        if let Some(h) = &hide {
            args["hide"] = h.clone();
        }
        let view = run("drawing.view.base", args)?;
        let vid = view["view"].as_str().ok_or("drawing.view.base gave no view id")?.to_string();
        let mut front = json!({"sheet": sheet, "view": crate::elevations::view_for(c.front), "scale": format!("1:{n}"),
            "position_mm": round2(front_at), "source": {"occurrences": [[c.occurrence]]}});
        if let Some(h) = &hide {
            front["hide"] = h.clone();
        }
        run("drawing.view.base", front)?;
        let edges = |run: &mut Run, s: &str| -> Result<(String, Vec<Value>), String> {
            let body = format!("{} {s}", c.name);
            let got = run("model.edges", json!({"body": body}))?;
            Ok((body, got["edges"].as_array().cloned().unwrap_or_default()))
        };
        if side(c, "Side L").is_some() && side(c, "Side R").is_some() {
            let (bl, ll) = edges(run, "Side L")?;
            let (br, lr) = edges(run, "Side R")?;
            let (el, er) = (Edges { body: bl.clone(), list: &ll }, Edges { body: br.clone(), list: &lr });
            let hb = height_body(c).unwrap_or(br.clone());
            let lh = match &hb {
                b if *b == bl => ll.clone(),
                b if *b == br => lr.clone(),
                b => run("model.edges", json!({"body": b}))?["edges"].as_array().cloned().unwrap_or_default(),
            };
            let eh = Edges { body: hb, list: &lh };
            for mut d in dimensions(c, &vid, &el, &er, &eh) {
                if fractions {
                    d["length_format"] = json!("fractional_inch");
                    d["fraction_denominator"] = json!(shop.fraction);
                }
                run("drawing.dimension.add", d)?;
            }
        }
        for note in notes {
            run("drawing.note.add", note)?;
        }
        made.push(json!({"sheet": sheet, "name": name, "qty": g.len(), "scale": format!("1:{n}")}));
    }
    for (j, k) in kicks.iter().enumerate() {
        let name = format!("{} TOE KICK", k.mark);
        if exists(&name) {
            skipped.push(name);
            continue;
        }
        if made.len() >= room {
            left_out.push(name);
            continue;
        }
        let sheet = new_sheet(run, &mut first_free, &name, letter)?;
        let len = |mm: f64| fmt::length(mm, "mm", &shop.units, shop.fraction);
        let marks = mark(&l, &k.cabinets);
        let mut text = Text {
            mark: k.mark.clone(),
            description: format!("TOE KICK - {}", k.wall),
            right: vec![
                format!("{} L x {} H x {} D", len(k.size[0]), len(k.size[1]), len(k.size[2])),
                format!("QTY 1    ASSEMBLY SHEET {} OF {}", todo.len() + j + 1, total),
                format!("UNDER CABINETS {marks}"),
            ],
            parts: &k.parts,
            hardware: None,
            notes: vec!["FASTENERS ARE NOT CALLED OUT: THE MODEL HAS NONE FOR THE TOE KICK.".to_string()],
        };
        let (_, region) = sheet_notes(&page, &sheet, &text);
        let (n, axo_at, top_at) = fit_kick(k.size, region);
        text.right.push(format!("SCALE {}", fmt::arch_scale(n, &shop.units)));
        let (notes, _) = sheet_notes(&page, &sheet, &text);
        let (hide, hide_bodies) = kick_hidden(&l, k);
        let source: Vec<Value> = k.cabinets.iter().map(|&i| json!([l.cabinets[i].occurrence])).collect();
        // a view that SolidCraft refuses is reported, and the sheet keeps its lists
        for (view, at) in [(iso_for(&l.cabinets[k.cabinets[0]]), axo_at), ("top", top_at)] {
            let args = json!({"sheet": sheet, "view": view, "scale": format!("1:{n}"), "position_mm": round2(at),
                "source": {"occurrences": source}, "hide": hide, "hide_bodies": hide_bodies});
            match run("drawing.view.base", args) {
                Ok(v) => {
                    // what the paths above miss (hardware placed through Woodwork's hardware
                    // component): every body the view still draws that is not the kick, as the
                    // view itself names it
                    let Some(vid) = v["view"].as_str() else { continue };
                    let more = run("drawing.view.inspect", json!({"view": vid}))
                        .map(|i| still_drawn(&l, k, &i))
                        .unwrap_or_default();
                    if !more.is_empty() {
                        let mut all = hide_bodies.as_array().cloned().unwrap_or_default();
                        all.extend(more);
                        if let Err(e) = run("drawing.view.edit", json!({"view": vid, "set": {"hide_bodies": all}})) {
                            problems.push(format!("{name}: {view} view: {e}"));
                        }
                    }
                }
                Err(e) => problems.push(format!("{name}: {view} view: {e}")),
            }
        }
        for note in notes {
            run("drawing.note.add", note)?;
        }
        made.push(json!({"sheet": sheet, "name": name, "qty": 1, "scale": format!("1:{n}")}));
    }
    let mut out = json!({"sheets": made, "already_there": skipped});
    if !left_out.is_empty() {
        out["left_out"] = json!(left_out);
        out["note"] = json!("one run makes a limited number of sheets: run it again for the rest");
    }
    if !problems.is_empty() {
        out["problems"] = json!(problems);
    }
    Ok(out)
}

/// A size parameter in mm.
pub fn in_mm(c: &Cabinet, key: &str) -> f64 {
    let v = c.params[key].as_f64().unwrap_or(0.0);
    match c.params["units"].as_str() {
        Some("in") => v * 25.4,
        _ => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::tests::kitchen_pub as kitchen;

    fn find<'a>(l: &'a Layout, name: &str) -> usize {
        l.cabinets.iter().position(|c| c.name == name).unwrap()
    }

    #[test]
    fn fits_the_views_on_letter() {
        // a 36 x 34-1/2 x 23-5/8 base with a short parts list, on letter paper
        let shop = Shop::parse("{}").unwrap();
        let page = Page::for_sheet(&shop, LETTER, true);
        assert_eq!((page.margin, page.cap, page.strip), (12.0, 2.5, 0.0));
        let rows = vec![Part { name: "SIDE".into(), qty: 2, material: "3/4 MAPLE".into(), size: "1 x 2 x 3".into(), order: 0 }; 8];
        let t = Text { mark: "4".into(), description: "BASE".into(), right: vec!["a".into(); 4], parts: &rows,
            hardware: Some(&[]), notes: vec![] };
        let (notes, r) = sheet_notes(&page, "s", &t);
        assert!(r[3] - r[1] > 100.0 && r[2] - r[0] > 180.0, "{r:?}");
        let (n, axo, front) = fit_views(914.4, 876.3, 600.0, r);
        assert_eq!(n, 16.0);
        assert!(axo[0] < front[0]);
        // every note stays inside the margins
        for v in &notes {
            let y = v["at"][1].as_f64().unwrap();
            assert!(y > 12.0 && y < 279.4 - 12.0, "{v}");
        }
        // text is never set below 3/32 in
        let tiny = Shop::parse(r#"{"assembly": {"cap_mm": 1.5}}"#).unwrap();
        assert_eq!(Page::for_sheet(&tiny, LETTER, true).cap, MIN_CAP);
        // a tall one drops a step
        assert!(fit_views(609.6, 2133.6, 600.0, r).0 > n);
    }

    #[test]
    fn looks_from_the_front_right() {
        let l = kitchen();
        assert_eq!(iso_for(&l.cabinets[find(&l, "Sink")]), "iso_front_right");
        // the return faces the left wall's way (-X), its Side R toward the room's front (-Y)
        let ret = &l.cabinets[find(&l, "Return")];
        assert_eq!((ret.front, ret.u), ([-1.0, 0.0], [0.0, -1.0]));
        assert_eq!(iso_for(ret), "iso_front_left");
    }

    /// A box's twelve edges as `model.edges` lists them.
    pub fn box_edges(b: &Box3) -> Vec<Value> {
        let p = |i: usize, j: usize, k: usize| [b[i][0], b[j][1], b[k][2]];
        let mut out = Vec::new();
        for (a, z) in [(p(0, 0, 0), p(1, 0, 0)), (p(0, 1, 0), p(1, 1, 0)), (p(0, 0, 1), p(1, 0, 1)), (p(0, 1, 1), p(1, 1, 1)),
            (p(0, 0, 0), p(0, 1, 0)), (p(1, 0, 0), p(1, 1, 0)), (p(0, 0, 1), p(0, 1, 1)), (p(1, 0, 1), p(1, 1, 1)),
            (p(0, 0, 0), p(0, 0, 1)), (p(1, 0, 0), p(1, 0, 1)), (p(0, 1, 0), p(0, 1, 1)), (p(1, 1, 0), p(1, 1, 1))] {
            out.push(json!({"index": out.len(), "start": a, "end": z}));
        }
        out
    }

    #[test]
    fn dimensions_hold_on_the_sides() {
        let l = kitchen();
        let dims = |name: &str| {
            let c = &l.cabinets[find(&l, name)];
            let (bl, br) = (side(c, "Side L").unwrap(), side(c, "Side R").unwrap());
            let (ll, lr) = (box_edges(&bl), box_edges(&br));
            let el = Edges { body: format!("{name} Side L"), list: &ll };
            let er = Edges { body: format!("{name} Side R"), list: &lr };
            let hb = height_body(c).unwrap();
            let lh = box_edges(&c.bodies.iter().find(|(n, _)| *n == hb).unwrap().1);
            let eh = Edges { body: hb, list: &lh };
            (dimensions(c, "v", &el, &er, &eh), ll, lr)
        };
        let (d, ll, lr) = dims("Sink");
        assert_eq!(d.len(), 3);
        // each corner is two edges of its side, by index
        let a = &d[0]["kind"]["linear"]["a"];
        assert_eq!(a["edges"].as_array().unwrap().len(), 2, "{a}");
        assert_eq!(a["edges"][0]["body"], "Sink Side L");
        assert!(a["edges"][0]["path"].is_null() && a["path"].is_array(), "{a}");
        let at = |r: &Value, list: &[Value]| {
            let i = r["edges"][0]["index"].as_u64().unwrap() as usize;
            let j = r["edges"][1]["index"].as_u64().unwrap() as usize;
            let (e, f) = (&list[i], &list[j]);
            let pts = [&e["start"], &e["end"], &f["start"], &f["end"]];
            let same = |p: &Value, q: &Value| (0..3).all(|k| (p[k].as_f64().unwrap() - q[k].as_f64().unwrap()).abs() < 0.01);
            (pts.iter().find(|p| same(p, pts[2]) || same(p, pts[3])).unwrap()).to_owned().clone()
        };
        let len = |a: &Value, b: &Value| {
            let s: f64 = (0..3).map(|i| (a[i].as_f64().unwrap() - b[i].as_f64().unwrap()).powi(2)).sum();
            (s.sqrt() / 25.4 * 16.0).round() / 16.0
        };
        let w = &d[0]["kind"]["linear"];
        assert_eq!(len(&at(&w["a"], &ll), &at(&w["b"], &lr)), 36.0);
        let dd = &d[1]["kind"]["linear"];
        assert_eq!(len(&at(&dd["a"], &ll), &at(&dd["b"], &ll)), 23.625);
        // height: Side R's back edge, farthest right in a front-right view
        let h = &d[2]["kind"]["length"]["edge"];
        assert_eq!(h["body"], "Sink Side R");
        let e = &lr[h["index"].as_u64().unwrap() as usize];
        assert_eq!((e["start"][0].as_f64().unwrap(), e["start"][1].as_f64().unwrap() > 0.0), (1676.4, true), "{e}");
        let (corner, _, _) = dims("Corner");
        assert_eq!(corner.len(), 1);
        // the corner's height goes on the part farthest right in its view, not on a side
        let c = &l.cabinets[find(&l, "Corner")];
        assert_ne!(height_body(c).unwrap(), "Corner Side L");
    }

    #[test]
    fn lists_the_parts() {
        let l = kitchen();
        let shop = Shop::parse("{}").unwrap();
        let p = parts(&l.cabinets[find(&l, "Sink")], &shop);
        let names: Vec<&str> = p.iter().map(|r| r.name.as_str()).collect();
        // the plinth is the toe kick's, the door last
        assert_eq!(names, ["SIDE", "BOTTOM", "RAIL FRONT", "RAIL BACK", "SHELF", "BACK", "DOOR"], "{p:?}");
        let side = &p[0];
        assert_eq!((side.qty, side.size.as_str()), (2, "34-1/2 x 23-5/8 x 3/4"), "{p:?}");
        assert_eq!(side.material, "3/4, NO MATERIAL IN MODEL");
        assert_eq!(p.last().unwrap().qty, 2);
        assert_eq!(part_name("Base 2", "Base 2 Shelf 1"), "SHELF");
        assert_eq!(part_name("Sink", "Sink Back"), "BACK");
    }

    #[test]
    fn names_materials_and_sides() {
        let shop = Shop::parse("{}").unwrap();
        assert_eq!(material("Mahogany", 19.05, &shop), "3/4 MAHOGANY");
        assert_eq!(material("3/4 Prefinished Maple Plywood", 19.05, &shop), "3/4 PREFINISHED MAPLE PLYWOOD");
        // a finished left side in the door material is its own row, and says which side
        let mut l = kitchen();
        let i = find(&l, "Sink");
        l.cabinets[i].materials.insert("Sink Side L".into(), "Mahogany".into());
        l.cabinets[i].materials.insert("Sink Side R".into(), "3/4 Prefinished Maple Plywood".into());
        let p = parts(&l.cabinets[i], &shop);
        assert_eq!(p[0].name, "LEFT SIDE");
        assert_eq!(p[0].material, "3/4 MAHOGANY");
        assert_eq!(p[1].name, "RIGHT SIDE");
    }

    #[test]
    fn groups_matching_cabinets() {
        let mut l = kitchen();
        let shop = Shop::parse("{}").unwrap();
        let n = groups(&l, &shop).len();
        assert_eq!(n, 7);
        // Base 2 made the same as Base joins its sheet
        let (b, b2) = (find(&l, "Base"), find(&l, "Base 2"));
        let base = l.cabinets[b].clone();
        let rename = |s: &str| s.replacen("Base", "Base 2", 1);
        l.cabinets[b2].params = base.params.clone();
        l.cabinets[b2].bodies = base.bodies.iter().map(|(n, x)| (rename(n), *x)).collect();
        l.cabinets[b2].materials = base.materials.iter().map(|(n, m)| (rename(n), m.clone())).collect();
        let hw: Vec<String> = l.hardware_bodies.iter().filter(|h| h.contains("(Base:")).map(|h| h.replace("(Base:", "(Base 2:")).collect();
        l.hardware_bodies.retain(|h| !h.contains("(Base 2:"));
        l.hardware_bodies.extend(hw);
        let g = groups(&l, &shop);
        assert_eq!(g.len(), 6);
        let both = g.iter().find(|g| g.contains(&b)).unwrap();
        assert_eq!(both.len(), 2);
        assert_eq!(sheet_name(&l, both, &shop), format!("{}, {} BASE", l.numbers[b].min(l.numbers[b2]), l.numbers[b].max(l.numbers[b2])));
        // a different finished end makes it another assembly
        l.cabinets[b2].materials.insert("Base 2 Side L".into(), "Mahogany".into());
        assert_eq!(groups(&l, &shop).len(), 7);
    }

    #[test]
    fn a_toe_kick_per_base_run() {
        let l = kitchen();
        let shop = Shop::parse("{}").unwrap();
        let k = kicks(&l, &shop);
        assert!(!k.is_empty());
        assert_eq!(k[0].mark, "TK1");
        assert!(k.iter().all(|k| k.cabinets.iter().all(|&i| !l.cabinets[i].upper)));
        assert!(k[0].parts.iter().all(|p| p.name.starts_with("PLINTH")), "{:?}", k[0].parts);
        // its views hide everything of its cabinets but the kick
        let (hide, bodies) = kick_hidden(&l, &k[0]);
        assert!(hide.as_array().unwrap().iter().any(|p| p.as_array().unwrap().len() == 2), "{hide}");
        // whatever the view still draws besides the kick is hidden after it is placed
        let inspect = json!({"bodies": [
            {"path": [14], "body": "Base Plinth", "drawn": true},
            {"path": [68, 117], "body": "HW slide cabinet 22 in", "drawn": true},
            {"path": [14], "body": "Base Side L", "drawn": false}]});
        assert_eq!(still_drawn(&l, &k[0], &inspect), [json!({"path": [68, 117], "body": "HW slide cabinet 22 in"})]);
        // the drawer slides placed under the drawer stack are hidden too
        let stack = &l.cabinets[find(&l, "Base 2")];
        assert!(stack.children.iter().any(|(n, _)| n.starts_with("HW ")), "{:?}", stack.children);
        let names: Vec<&str> = bodies.as_array().unwrap().iter().map(|b| b["body"].as_str().unwrap()).collect();
        assert!(!names.iter().any(|n| n.contains("Plinth") || n.contains("Door")), "{names:?}");
        assert!(names.iter().any(|n| n.ends_with("Side L")));
    }

    #[test]
    fn counts_the_hardware() {
        let l = kitchen();
        let hw = hardware(&l, &l.cabinets[find(&l, "Upper")]);
        assert_eq!(hw, [("HINGE PLATE".to_string(), 4), ("HINGE".to_string(), 4)]);
    }

    #[test]
    fn chooses_the_selected_cabinets() {
        let l = kitchen();
        let sink = l.cabinets[find(&l, "Sink")].occurrence;
        let sel = json!({"items": [{"kind": "body", "body": "Upper Door L"}, {"kind": "occurrence", "path": [sink]}]});
        let names = |v: Vec<usize>| v.into_iter().map(|i| l.cabinets[i].name.clone()).collect::<Vec<_>>();
        assert_eq!(names(chosen(&l, "selected", &sel).unwrap()), ["Sink", "Upper"]);
        assert_eq!(chosen(&l, "all", &Value::Null).unwrap().len(), 7);
        assert!(chosen(&l, "selected", &json!({"items": []})).is_err());
    }

    #[test]
    fn makes_a_sheet_per_cabinet() {
        let comps: Value = serde_json::from_str(include_str!("../fixtures/components.json")).unwrap();
        let measure: Value = serde_json::from_str(include_str!("../fixtures/measure.json")).unwrap();
        let md: std::collections::BTreeMap<String, Value> =
            serde_json::from_str(include_str!("../fixtures/metadata.json")).unwrap();
        let mut seen: Vec<(String, Value)> = Vec::new();
        let mut added = 0;
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            seen.push((cmd.to_string(), args.clone()));
            Ok(match cmd {
                "component.list" => comps.clone(),
                "inspect.measure" => measure.clone(),
                "component.metadata" => md.get(args["component"].as_str().unwrap()).cloned().unwrap_or(json!({})),
                "drawing.list" => json!({"drawings": [{"id": "d", "open": true}]}),
                "drawing.inspect" => json!({"id": "d", "sheets": [
                    {"id": "s1", "name": "Sheet 1", "size_mm": [431.8, 279.4], "views": []},
                    {"id": "s2", "name": "2 BASE", "size_mm": [431.8, 279.4], "views": ["v"]}]}),
                "drawing.sheet.add" => { added += 1; json!({"sheet": format!("n{added}")}) }
                "drawing.view.base" => json!({"view": "v9"}),
                _ => json!({}),
            })
        };
        let shop = Shop::parse("{}").unwrap();
        let out = assembly(&json!({"cabinets": "all"}), &shop, &mut run).unwrap();
        assert_eq!(out["already_there"], json!(["2 BASE"]));
        let names: Vec<&str> = out["sheets"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["1 TALL", "3 DWR STACK 3", "4 BASE", "5 CORNER L", "6 DR / DWR", "(7) UPPER", "TK1 TOE KICK", "TK2 TOE KICK"]);
        assert_eq!(out["sheets"][0], json!({"sheet": "s1", "name": "1 TALL", "qty": 1, "scale": "1:24"}));
        // every sheet is made letter portrait, with no title block
        let papers: Vec<&Value> = seen.iter().filter(|(c, _)| c == "drawing.sheet.add" || c == "drawing.sheet.set").map(|(_, a)| a).collect();
        assert_eq!(papers.len(), 8);
        assert!(papers.iter().all(|a| a["size"] == json!({"standard": "letter"}) && a["orientation"] == "portrait" && a["title_block"].is_null()));
        // the toe kick's views hide its cabinets' other bodies
        let tk: Vec<&Value> = seen.iter().filter(|(c, a)| c == "drawing.view.base" && a["hide_bodies"].is_array()).map(|(_, a)| a).collect();
        assert_eq!(tk.len(), 4);
        // material and item columns are on every cabinet sheet
        let notes: Vec<&str> = seen.iter().filter(|(c, _)| c == "drawing.note.add").filter_map(|(_, a)| a["content"].as_str()).collect();
        assert_eq!(notes.iter().filter(|n| n.starts_with("MATERIAL\n")).count(), 8);
        assert!(notes.iter().any(|n| n.contains("QTY 1    ASSEMBLY SHEET 1 OF 9")), "{notes:?}");
        assert!(!seen.iter().any(|(c, _)| c == "selection.get"));
        let calls = seen.len();
        assert!(calls < 256, "{calls} host calls");
        let views: Vec<&Value> = seen.iter().filter(|(c, _)| c == "drawing.view.base").map(|(_, a)| a).collect();
        assert_eq!(views[0]["source"]["occurrences"][0].as_array().unwrap().len(), 1);
    }
}

#[cfg(test)]
mod dump {
    /// `DUMP_DIMS=1 cargo test dump_dims -- --nocapture` writes each cabinet's view and
    /// dimension arguments for the test kitchen, to try them through MCP.
    #[test]
    fn dump_dims() {
        if std::env::var("DUMP_DIMS").is_err() { return }
        let l = crate::plan::tests::kitchen_pub();
        let out: Vec<_> = l.cabinets.iter().map(|c| serde_json::json!({"name": c.name, "occ": c.occurrence,
            "iso": super::iso_for(c)})).collect();
        std::fs::write("/tmp/dims.json", serde_json::to_string_pretty(&out).unwrap()).unwrap();
    }
}

