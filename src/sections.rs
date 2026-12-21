//! Sections: a sheet of cabinet sections, cut through the wall elevations. Each wall gets a small
//! key elevation at the top of the sheet, with a lettered section line through each cabinet that
//! is cut; the sections themselves (SolidCraft's section views: the boards cut are hatched) go
//! in rows below at a larger scale, each with its cabinets' plan numbers and its scale.
//!
//! A cut stands a little in from the cabinet's left end (looking at its front), so it passes
//! through a door, not the gap between a pair, and runs the full height of the wall: a base cut
//! also cuts the upper hung above it. It looks to the right, so the section shows the cabinet's
//! side profile: plinth, bottom, shelves, drawer boxes, back, and the upper above.

use crate::elevations::{self, right_of, round, view_for, Wall};
use crate::fmt;
use crate::plan::{self, dot, union, Box3, Cabinet, Layout};
use crate::shop::Shop;
use crate::Run;
use serde_json::{json, Value};

/// Where along a cabinet's width (from its left end, looking at its front) its cut stands.
const CUT_AT: f64 = 0.3;

/// One section: the wall it is cut on (an index into the walls), where along that wall (model
/// mm along the wall's right on paper), the cabinets it cuts, and its size in the section view
/// (depth, height) and heights (bottom, top).
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub wall: usize,
    pub at: f64,
    pub cabinets: Vec<usize>,
    pub kind: String,
    pub size: [f64; 2],
    pub z: [f64; 2],
}

/// A cabinet's extent along `r` (the wall's right on paper): [min, max].
fn span(c: &Cabinet, r: [f64; 2]) -> Option<[f64; 2]> {
    let b = union(c.bodies.iter().map(|(_, x)| *x))?;
    let v: Vec<f64> = [b[0][0], b[1][0]].iter().flat_map(|&x| [b[0][1], b[1][1]].map(|y| dot([x, y], r))).collect();
    Some([v.iter().cloned().fold(f64::MAX, f64::min), v.iter().cloned().fold(f64::MIN, f64::max)])
}

/// The wall's own cabinets (its runs'), corners left out: a cut through an L would show
/// neither leg's profile.
fn cabinets_of(l: &Layout, w: &Wall) -> Vec<usize> {
    [w.base, w.upper]
        .into_iter()
        .flatten()
        .flat_map(|k| l.runs[k].cabinets.iter().copied())
        .filter(|&i| l.cabinets[i].entry != "corner")
        .collect()
}

/// What a cut shows, as text: its cabinets' codes, sizes and contents, bottom to top. Two cuts
/// that show the same are the same section.
fn kind(l: &Layout, cabs: &[usize], shop: &Shop) -> String {
    (cabs.iter())
        .map(|&i| {
            let c = &l.cabinets[i];
            format!("{} {} {}", plan::code(c, &shop.codes), plan::size(c, shop), plan::contents(c))
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

/// The cuts on every wall: one through each cabinet of its base run, and one through each of its
/// uppers that no base cut passes under. `pick` keeps only cuts through those cabinets; `each`
/// keeps one cut of each kind (the first, in plan order).
pub fn cuts(l: &Layout, walls: &[Wall], shop: &Shop, pick: Option<&[usize]>, each: bool) -> Vec<Cut> {
    let mut out: Vec<Cut> = Vec::new();
    for (k, w) in walls.iter().enumerate() {
        let r = right_of(w.front);
        let mine = cabinets_of(l, w);
        let mut order: Vec<usize> = mine.clone();
        // bases first, then the uppers, each in plan order
        order.sort_by_key(|&i| (l.cabinets[i].upper, l.numbers[i]));
        let mut here: Vec<Cut> = Vec::new();
        for i in order {
            if here.iter().any(|c| c.cabinets.contains(&i)) {
                continue;
            }
            let Some(s) = span(&l.cabinets[i], r) else { continue };
            let at = s[0] + CUT_AT * (s[1] - s[0]);
            let mut hit: Vec<usize> = (mine.iter().copied())
                .filter(|&j| span(&l.cabinets[j], r).is_some_and(|t| t[0] + 1.0 < at && at < t[1] - 1.0))
                .collect();
            let bottom = |j: &usize| union(l.cabinets[*j].bodies.iter().map(|(_, x)| *x)).map_or(0.0, |b| b[0][2]);
            hit.sort_by(|a, b| bottom(a).total_cmp(&bottom(b)));
            if let Some(p) = pick {
                if !hit.iter().any(|j| p.contains(j)) {
                    continue;
                }
            }
            let all: Option<Box3> = union(hit.iter().flat_map(|&j| l.cabinets[j].bodies.iter().map(|(_, x)| *x)));
            let Some(b) = all else { continue };
            let f = w.front;
            let deep: Vec<f64> = [b[0][0], b[1][0]].iter().flat_map(|&x| [b[0][1], b[1][1]].map(|y| dot([x, y], f))).collect();
            let depth = deep.iter().cloned().fold(f64::MIN, f64::max) - deep.iter().cloned().fold(f64::MAX, f64::min);
            here.push(Cut {
                wall: k,
                at,
                kind: kind(l, &hit, shop),
                cabinets: hit,
                size: [depth, b[1][2] - b[0][2]],
                z: [b[0][2], b[1][2]],
            });
        }
        out.extend(here);
    }
    if each {
        let mut seen: Vec<String> = Vec::new();
        out.retain(|c| {
            let new = !seen.contains(&c.kind);
            seen.push(c.kind.clone());
            new
        });
    }
    out
}

/// A view's plane, from `drawing.view.inspect`: its origin and its x and y on paper, as model
/// directions. A front view's x is the model's x and its y the model's z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
}

impl Frame {
    pub fn read(view: &Value) -> Option<Frame> {
        let v3 = |v: &Value| Some([v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64()?]);
        let d = &view["direction"];
        Some(Frame { origin: v3(&d["origin"]).unwrap_or([0.0; 3]), x: v3(&d["x"])?, y: v3(&d["y"])? })
    }

    /// A model point on the view's plane, in model mm.
    pub fn on(&self, p: [f64; 3]) -> [f64; 2] {
        let q = [p[0] - self.origin[0], p[1] - self.origin[1], p[2] - self.origin[2]];
        let d = |a: [f64; 3]| q[0] * a[0] + q[1] * a[1] + q[2] * a[2];
        [d(self.x), d(self.y)]
    }
}

/// The cut's section line on the wall's view: bottom to top, 50 mm past the cabinets each way,
/// keeping (and looking at) the side to the right on paper.
pub fn line(cut: &Cut, front: [f64; 2], frame: &Frame) -> Value {
    let r = right_of(front);
    let p = |z: f64| frame.on([r[0] * cut.at, r[1] * cut.at, z]);
    let (a, b) = (p(cut.z[0] - 50.0), p(cut.z[1] + 50.0));
    // the line runs up the paper; a view whose y runs down would turn it, and the side it keeps
    let (a, b) = if b[1] >= a[1] { (a, b) } else { (b, a) };
    let r2 = |q: [f64; 2]| json!([round(q[0]), round(q[1])]);
    json!({"kind": "full", "arrows": "right", "points": [r2(a), r2(b)]})
}

/// The cabinets a section cuts, by their plan numbers: "CAB 4, (7)".
pub fn caption(l: &Layout, cut: &Cut) -> String {
    let tags: Vec<String> = cut.cabinets.iter().map(|&i| plan::tag(l, i)).collect();
    format!("CAB {}", tags.join(", "))
}

/// What a section leaves out: the hardware definitions, and the wall's other cabinets, which a
/// full section would otherwise show beyond the cut.
pub fn hidden(l: &Layout, w: &Wall, cut: &Cut) -> Value {
    let mine: Vec<u64> = cut.cabinets.iter().map(|&i| l.cabinets[i].occurrence).collect();
    let mut out: Vec<Value> = l.hardware.into_iter().map(|h| json!([h])).collect();
    out.extend(w.occurrences.iter().filter(|o| !mine.contains(o)).map(|o| json!([o])));
    Value::Array(out)
}

/// The Sections entry.
pub fn sections(params: &Value, shop: &Shop, run: &mut Run) -> Result<Value, String> {
    let which = params["cabinets"].as_str().unwrap_or("each kind");
    let selection = match which {
        "selected" => run("selection.get", json!({"detail": false}))?,
        _ => Value::Null,
    };
    let l = plan::read(run)?;
    let picked = match which {
        "selected" => Some(crate::assembly::chosen(&l, "selected", &selection)?),
        _ => None,
    };
    let ws = elevations::walls(&l);
    let cs = cuts(&l, &ws, shop, picked.as_deref(), which == "each kind");
    if cs.is_empty() {
        return Err("no cabinet to cut: corner cabinets get no section".into());
    }
    let drawing = crate::sheet::open_drawing(run)?;
    let sheets = drawing["sheets"].as_array().cloned().unwrap_or_default();
    if let Some(old) = crate::sheet::has_sheet(&sheets, &shop.section_sheet) {
        return Err(format!("the drawing already has a sheet `{old}`: delete it to draw the sections again"));
    }
    // numbered on from the sheets before: 1.0 PLAN, 1.1 ELEVATIONS, then 1.2 SECTIONS
    let first_number = crate::sheet::next_number(&sheets);
    let name = format!("{} {}", crate::sheet::number_text(first_number), crate::sheet::words(&shop.section_sheet));
    // the sections take the paper of the drawing's first sheet (its plan), not of the last one,
    // which may be a letter-size assembly sheet
    let first = sheets.first().ok_or("the open drawing has no sheet")?;
    let last = sheets.last().unwrap_or(first);
    let size = [first["size_mm"][0].as_f64().unwrap_or(914.4), first["size_mm"][1].as_f64().unwrap_or(609.6)];
    let same_paper = last["size_mm"] == first["size_mm"];
    let start = match params["scale"].as_str() {
        Some(s) if !s.trim().is_empty() => fmt::scale_n(s.trim())?,
        _ => fmt::scale_n(&shop.section_scale)?,
    };
    // a section is never drawn smaller than `sections.smallest` (1-1/2" = 1'-0"); more sheets instead
    let smallest = fmt::scale_n(&shop.section_smallest)?.max(start);
    // the key elevations along the top, the sections in rows below them
    let [w, h] = size;
    let (x0, x1, top) = (25.0, w - (0.08 * w + 15.0), h - 20.0);
    let key_h = (0.28 * h).max(90.0);
    let region = [x0, 25.0, x1, top - key_h - 8.0];
    let sizes: Vec<[f64; 2]> = cs.iter().map(|c| c.size).collect();
    let pages = pages(&sizes, region, start, smallest, [14.0, 16.0, 24.0]).ok_or_else(|| {
        format!("a section does not fit this drawing's sheet at {}: use a larger sheet, or set sections.smallest in shop.json",
            fmt::arch_scale(smallest, &shop.units))
    })?;
    let numbers: Vec<String> = (0..pages.len())
        .map(|p| crate::sheet::number_text((first_number.0, first_number.1 + p as u32)))
        .collect();
    let names: Vec<String> = (0..pages.len())
        .map(|p| format!("{} {}", numbers[p], crate::sheet::words(&shop.section_sheet)))
        .collect();
    if let Some(n) = names.iter().find(|n| sheets.iter().any(|s| s["name"] == n.as_str())) {
        return Err(format!("the drawing already has a sheet `{n}`: delete it to draw the sections again"));
    }
    let key_start = fmt::scale_n(&shop.elevation_scale).unwrap_or(16.0);
    let plan_view = crate::keys::plan_view(&drawing, run)?;
    let (key, arrow) = crate::keys::symbols(&drawing, run)?;
    let mut tagged = Vec::new();
    let mut drawn = Vec::new();
    let mut made = Vec::new();
    let mut scales = Vec::new();
    let mut key_scales = Vec::new();
    for (p, (n, at, from, count)) in pages.into_iter().enumerate() {
        let here = &cs[from..from + count];
        let keyed: Vec<usize> = (0..ws.len()).filter(|k| here.iter().any(|c| c.wall == *k)).collect();
        let key_sizes: Vec<[f64; 2]> = (keyed.iter())
            .map(|&k| elevations::extent(&l, &ws[k]).map_or([1000.0, 1000.0], |e| [e[1][0] - e[0][0], e[1][1] - e[0][1]]))
            .collect();
        let (kn, key_at) = elevations::lay_out_in(&key_sizes, [x0, top - key_h, x1, top], key_start, [10.0, 12.0, 16.0]);
        let mut add = json!({"name": names[p]});
        if !same_paper {
            add["size"] = json!({"custom": {"sides_mm": size}});
            add["orientation"] = json!(if size[0] >= size[1] { "landscape" } else { "portrait" });
        }
        let sheet = run("drawing.sheet.add", add)?["sheet"]
            .as_str()
            .ok_or("drawing.sheet.add gave no sheet id")?
            .to_string();
        run("drawing.note.add", crate::sheet::number_note(shop, &sheet, &numbers[p]))?;
        let mut next = 0;
        for (j, &k) in keyed.iter().enumerate() {
            let wall = &ws[k];
            let centre = key_at[j];
            let mut args = json!({"sheet": sheet, "view": view_for(wall.front), "scale": format!("1:{kn}"),
                "position_mm": [round(centre[0]), round(centre[1])],
                "source": {"occurrences": wall.occurrences.iter().map(|o| json!([o])).collect::<Vec<_>>()}});
            if let Some(hw) = l.hardware {
                args["hide"] = json!([[hw]]);
            }
            let view = run("drawing.view.base", args)?;
            let vid = view["view"].as_str().ok_or("drawing.view.base gave no view id")?.to_string();
            let frame = Frame::read(&run("drawing.view.inspect", json!({"view": vid}))?)
                .ok_or("drawing.view.inspect gave no view direction")?;
            let s = key_sizes[j];
            let under = [round(centre[0] - s[0] / kn / 2.0), round(centre[1] - s[1] / kn / 2.0 - 10.0)];
            run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": under, "align": "left", "cap_mm": 3.5,
                "content": format!("{} - KEY", wall.name)}))?;
            for cut in here.iter().filter(|c| c.wall == k) {
                let sec = run("drawing.view.section", json!({"parent": vid, "line": line(cut, wall.front, &frame)}))?;
                let sid = sec["view"].as_str().ok_or("drawing.view.section gave no view id")?.to_string();
                let letter = sec["letter"].as_str().unwrap_or_default().to_string();
                // the cuts are placed in their order on the page; this one's place is its index there
                let idx = here.iter().position(|c| std::ptr::eq(c, cut)).unwrap_or(next);
                let c = at[idx];
                run("drawing.view.edit", json!({"view": sid, "set": {"scale": format!("1:{n}"),
                    "place": {"at": [round(c[0]), round(c[1])]}, "label": {"show_scale": false},
                    "hide": hidden(&l, wall, cut)}}))?;
                let foot = [round(c[0] - cut.size[0] / n / 2.0), round(c[1] - cut.size[1] / n / 2.0 - 9.0)];
                run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": foot, "align": "left", "cap_mm": 3.5,
                    "content": caption(&l, cut)}))?;
                run("drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": [foot[0], round(foot[1] - 6.0)],
                    "align": "left", "cap_mm": 2.5, "content": format!("SCALE: {}", fmt::arch_scale(n, &shop.units))}))?;
                // keyed on the plan: its letter and sheet in front of the cabinet it cuts, the
                // arrow looking the way the section does
                let mut placements = Vec::new();
                if let Some(pv) = &plan_view {
                    let r = right_of(wall.front);
                    let spot = crate::keys::spot(&l, &wall.occurrences, wall.front, r, cut.at, 9.0 * pv.n);
                    let steps = crate::keys::on_plan(pv, &key, &arrow, spot, r, &letter, &numbers[p]);
                    placements = crate::keys::place(run, steps)?;
                }
                tagged.push(json!({"view": sid, "key": letter, "sheet": numbers[p], "wall": wall.name, "plan": placements}));
                drawn.push(json!({"section": letter, "wall": wall.name, "cabinets": caption(&l, cut), "view": sid, "sheet": names[p]}));
                next += 1;
            }
        }
        made.push(json!({"sheet": sheet, "name": names[p], "scale": format!("1:{n}")}));
        scales.push(n);
        key_scales.push(kn);
    }
    let mut record = crate::sheet::meta(&drawing);
    record["sections"] = json!(tagged);
    run("drawing.properties.set", json!({"values": {crate::sheet::META: record}}))?;
    // the smallest scale any page uses, as one sheet's run reported it before
    let n = scales.iter().cloned().fold(0.0, f64::max);
    let kn = key_scales.iter().cloned().fold(0.0, f64::max);
    let mut out = json!({"sheet": made[0]["sheet"], "name": name, "scale": format!("1:{n}"), "key_scale": format!("1:{kn}"),
        "sheets": made, "sections": drawn});
    if plan_view.is_none() {
        out["note"] = json!("no plan view yet, so the sections aren't keyed on the plan: run Plan + schedule first next time");
    }
    Ok(out)
}

/// The sections split into pages, in order: each page's scale (the largest from `start` that
/// fits, never smaller than 1:`smallest`), the centres of its sections, and which of `sizes`
/// it holds (from, count). None when a section is too big for a page at 1:`smallest`.
pub fn pages(sizes: &[[f64; 2]], region: [f64; 4], start: f64, smallest: f64, room: [f64; 3]) -> Option<Vec<(f64, Vec<[f64; 2]>, usize, usize)>> {
    let fit = |part: &[[f64; 2]]| {
        let (n, at) = elevations::lay_out_in(part, region, start, room);
        (n <= smallest && at.len() == part.len()).then_some((n, at))
    };
    let mut out = Vec::new();
    let mut from = 0;
    while from < sizes.len() {
        let mut count = 1;
        while from + count < sizes.len() && fit(&sizes[from..from + count + 1]).is_some() {
            count += 1;
        }
        let (n, at) = fit(&sizes[from..from + count])?;
        out.push((n, at, from, count));
        from += count;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::tests::kitchen_pub as kitchen;

    fn shop() -> Shop {
        Shop::parse("{}").unwrap()
    }

    fn names(l: &Layout, c: &Cut) -> Vec<String> {
        c.cabinets.iter().map(|&i| l.cabinets[i].name.clone()).collect()
    }

    #[test]
    fn cuts_each_cabinet_and_the_upper_above() {
        let l = kitchen();
        let ws = elevations::walls(&l);
        let all = cuts(&l, &ws, &shop(), None, false);
        let got: Vec<Vec<String>> = all.iter().map(|c| names(&l, c)).collect();
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // the corner gets none; the upper hangs over the sink, so the sink's cut takes it too
        assert_eq!(got, vec![v(&["Tall"]), v(&["Base"]), v(&["Base 2"]), v(&["Sink", "Upper"]), v(&["Return"])]);
        let sink = &all[3];
        assert!((sink.z[1] - 1638.3).abs() < 0.5, "{:?}", sink.z);
        assert!((sink.size[0] - 600.0).abs() < 25.0, "{:?}", sink.size);
        // in from the sink's left end, off the middle where its doors meet
        assert!((sink.at - (762.0 + 0.3 * 914.4)).abs() < 25.0, "{}", sink.at);
    }

    #[test]
    fn each_kind_drops_repeats() {
        let l = kitchen();
        let ws = elevations::walls(&l);
        let all = cuts(&l, &ws, &shop(), None, false);
        let each = cuts(&l, &ws, &shop(), None, true);
        // the test kitchen's cabinets all differ
        assert_eq!(each.len(), all.len());
        // two of a kind make one section
        let mut two = all.clone();
        two.push(all[1].clone());
        let mut seen = Vec::new();
        two.retain(|c| { let n = !seen.contains(&c.kind); seen.push(c.kind.clone()); n });
        assert_eq!(two.len(), all.len());
    }

    #[test]
    fn picks_the_selected_cabinets() {
        let l = kitchen();
        let ws = elevations::walls(&l);
        let upper = l.cabinets.iter().position(|c| c.name == "Upper").unwrap();
        let c = cuts(&l, &ws, &shop(), Some(&[upper]), false);
        assert_eq!(c.len(), 1);
        assert_eq!(names(&l, &c[0]), ["Sink", "Upper"]);
        assert_eq!(caption(&l, &c[0]), "CAB 4, (7)");
    }

    #[test]
    fn the_line_runs_up_through_the_cut() {
        let l = kitchen();
        let ws = elevations::walls(&l);
        let c = &cuts(&l, &ws, &shop(), None, false)[3];
        let front = Frame { origin: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 0.0, 1.0] };
        let li = line(c, ws[0].front, &front);
        assert_eq!(li["arrows"], "right");
        let p = li["points"].as_array().unwrap();
        assert_eq!(p[0][0], p[1][0]);
        assert!(p[0][1].as_f64().unwrap() < 0.0 && p[1][1].as_f64().unwrap() > 1638.0);
        // a view looking the other way (the right wall's) puts the cut on its own x
        let left = Frame { origin: [0.0; 3], x: [0.0, -1.0, 0.0], y: [0.0, 0.0, 1.0] };
        let r = &cuts(&l, &ws, &shop(), None, false)[4];
        let li = line(r, ws[1].front, &left);
        let at = li["points"][0][0].as_f64().unwrap();
        assert!((at - round(r.at)).abs() < 0.01 || (at + round(r.at)).abs() < 0.01, "{at} {}", r.at);
    }

    #[test]
    fn never_smaller_than_the_smallest_scale() {
        // eight 24 x 34-1/2 in sections in a small region: 1:8 holds a few, the rest go on more pages
        let sizes = vec![[600.0, 876.3]; 8];
        let region = [25.0, 25.0, 400.0, 200.0];
        let p = pages(&sizes, region, 8.0, 8.0, [14.0, 16.0, 24.0]).unwrap();
        assert!(p.len() > 1, "{p:?}");
        assert!(p.iter().all(|(n, at, _, count)| *n == 8.0 && at.len() == *count));
        assert_eq!(p.iter().map(|x| x.3).sum::<usize>(), 8);
        // with room for them all, one page
        assert_eq!(pages(&sizes, [25.0, 25.0, 900.0, 400.0], 8.0, 8.0, [14.0, 16.0, 24.0]).unwrap().len(), 1);
        // a 7 ft tall at 1:8 is too tall for a letter page: refused, not drawn off the paper
        assert!(pages(&[[600.0, 2133.6]], [25.0, 25.0, 190.0, 180.0], 8.0, 8.0, [14.0, 16.0, 24.0]).is_none());
        // a shop that allows smaller gets one page at a smaller scale
        let one = pages(&sizes, region, 8.0, 96.0, [14.0, 16.0, 24.0]).unwrap();
        assert_eq!(one.len(), 1);
        assert!(one[0].0 > 8.0);
    }

    #[test]
    fn draws_a_sheet_of_sections() {
        let comps: Value = serde_json::from_str(include_str!("../fixtures/components.json")).unwrap();
        let measure: Value = serde_json::from_str(include_str!("../fixtures/measure.json")).unwrap();
        let md: std::collections::BTreeMap<String, Value> =
            serde_json::from_str(include_str!("../fixtures/metadata.json")).unwrap();
        let mut seen: Vec<(String, Value)> = Vec::new();
        let mut letters = 0u8;
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            seen.push((cmd.to_string(), args.clone()));
            Ok(match cmd {
                "component.list" => comps.clone(),
                "inspect.measure" => measure.clone(),
                "component.metadata" => md.get(args["component"].as_str().unwrap()).cloned().unwrap_or(json!({})),
                "drawing.list" => json!({"drawings": [{"id": "d", "open": true}]}),
                "drawing.inspect" => json!({"id": "d", "units": {"fixed": {"unit": "in"}},
                    "sheets": [{"id": "s1", "name": "1.0 PLAN", "size_mm": [914.4, 609.6], "views": [{"id": "p", "kind": "base"}]},
                        {"id": "s2", "name": "1.1 ELEVATIONS", "size_mm": [914.4, 609.6]}]}),
                "drawing.sheet.add" => json!({"sheet": "s3"}),
                "drawing.view.base" => json!({"view": "k"}),
                "drawing.view.inspect" if args["view"] == "p" => json!({"direction": {"named": "top", "direction": [0, 0, -1],
                    "origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 1, 0]}, "settings": {"scale": {"value": "1:12"}},
                    "extents": {"min": [-914.4, -1376.3625], "max": [2590.8, 300.0375]}}),
                "drawing.view.inspect" => json!({"direction": {"origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 0, 1]}}),
                "drawing.symbol.define" => json!({"symbol": "sym"}),
                "drawing.symbol.place" => json!({"placement": "t"}),
                "drawing.view.section" => {
                    letters += 1;
                    json!({"view": format!("v{letters}"), "letter": ((b'A' + letters - 1) as char).to_string()})
                }
                _ => json!({}),
            })
        };
        let out = sections(&json!({}), &shop(), &mut run).unwrap();
        assert_eq!(out["name"], "1.2 SECTIONS");
        // keyed on the plan: the sink's section (D) in front of the back wall, looking right
        let tags: Vec<&Value> = seen.iter().filter(|(c, _)| c == "drawing.symbol.place").map(|(_, a)| a).collect();
        assert_eq!(tags.len(), 10);
        assert_eq!(tags[6]["answers"], json!({"View": "D", "Sheet": "1.2"}));
        assert_eq!(tags[7]["angle"], 0.0);
        // the right wall's section looks along that wall, down the paper
        assert_eq!(tags[9]["angle"], -90.0);
        assert!(seen.iter().any(|(c, a)| c == "drawing.note.add" && a["content"] == "1.2"));
        assert_eq!(out["sections"].as_array().unwrap().len(), 5);
        assert_eq!(out["sections"][3]["cabinets"], "CAB 4, (7)");
        // each section is moved to its place at the section scale, without the app's metric scale
        let edits: Vec<&Value> = seen.iter().filter(|(c, _)| c == "drawing.view.edit").map(|(_, a)| a).collect();
        assert_eq!(edits.len(), 5);
        assert_eq!(edits[0]["set"]["scale"], out["scale"]);
        assert_eq!(edits[0]["set"]["label"]["show_scale"], false);
        // the tall's section hides the rest of the back wall; the sink's keeps the upper over it
        assert_eq!(edits[0]["set"]["hide"], json!([[2], [14], [68], [172], [236], [457]]));
        assert_eq!(edits[3]["set"]["hide"], json!([[2], [297], [14], [68], [236]]));
        // the sections don't overlap on the sheet
        let places: Vec<[f64; 2]> = edits.iter().map(|e| [e["set"]["place"]["at"][0].as_f64().unwrap(), e["set"]["place"]["at"][1].as_f64().unwrap()]).collect();
        for (i, a) in places.iter().enumerate() {
            for b in &places[i + 1..] {
                assert!((a[0] - b[0]).abs() > 30.0 || (a[1] - b[1]).abs() > 100.0, "{a:?} {b:?}");
            }
        }
        // two walls, two key views, the hardware hidden
        let keys: Vec<&Value> = seen.iter().filter(|(c, _)| c == "drawing.view.base").map(|(_, a)| a).collect();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0]["hide"], json!([[2]]));
        assert!(seen.len() < 60, "{} calls", seen.len());
        // a second run is refused rather than doubled
        let mut again = |cmd: &str, args: Value| -> Result<Value, String> {
            Ok(match cmd {
                "component.list" => comps.clone(),
                "inspect.measure" => measure.clone(),
                "component.metadata" => md.get(args["component"].as_str().unwrap()).cloned().unwrap_or(json!({})),
                "drawing.list" => json!({"drawings": [{"id": "d", "open": true}]}),
                "drawing.inspect" => json!({"sheets": [{"id": "s3", "name": "1.2 SECTIONS", "size_mm": [914.4, 609.6]}]}),
                _ => json!({}),
            })
        };
        assert!(sections(&json!({}), &shop(), &mut again).unwrap_err().contains("already has a sheet"));
    }
}

#[cfg(test)]
mod dump {
    /// `DUMP_SECTIONS=1 cargo test sections::dump -- --nocapture` writes the Sections entry's
    /// commands for the test kitchen to /tmp/sections.json, ids as @K<n> (key views) and @S<n>
    /// (sections), to try them through MCP.
    #[test]
    fn dump() {
        use serde_json::{json, Value};
        if std::env::var("DUMP_SECTIONS").is_err() {
            return;
        }
        // DUMP_DIR may hold a live design's components.json and measure.json
        let read = |name: &str, fixture: &str| -> Value {
            match std::env::var("DUMP_DIR") {
                Ok(d) => serde_json::from_str(&std::fs::read_to_string(format!("{d}/{name}")).unwrap()).unwrap(),
                Err(_) => serde_json::from_str(fixture).unwrap(),
            }
        };
        let comps = read("components.json", include_str!("../fixtures/components.json"));
        let measure = read("measure.json", include_str!("../fixtures/measure.json"));
        let md: std::collections::BTreeMap<String, Value> =
            serde_json::from_str(include_str!("../fixtures/metadata.json")).unwrap();
        let (mut steps, mut k, mut s) = (Vec::new(), 0, 0);
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            let reply = match cmd {
                "plugin.preview" => return Ok(json!({"preview": false})),
                "component.list" => return Ok(comps.clone()),
                "inspect.measure" => return Ok(measure.clone()),
                "component.metadata" => return Ok(md.get(args["component"].as_str().unwrap()).cloned().unwrap_or(json!({}))),
                "drawing.list" => return Ok(json!({"drawings": [{"id": "d", "open": true}]})),
                "drawing.inspect" => return Ok(json!({"id": "d", "units": {"fixed": {"unit": "in"}},
                    "sheets": [{"id": "s1", "name": "1.0 PLAN", "size_mm": [914.4, 609.6]}]})),
                "drawing.view.inspect" => return Ok(json!({"direction": {"origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 0, 1]}})),
                "drawing.sheet.add" => json!({"sheet": "@SHEET"}),
                "drawing.view.base" => { k += 1; json!({"view": format!("@K{k}")}) }
                "drawing.view.section" => { s += 1; json!({"view": format!("@S{s}"), "letter": "?"}) }
                _ => json!({}),
            };
            steps.push(json!({"command": cmd, "params": args}));
            Ok(reply)
        };
        let shop = crate::shop::Shop::parse(include_str!("../examples/arch-d/shop.json")).unwrap();
        super::sections(&json!({"cabinets": "all"}), &shop, &mut run).unwrap();
        std::fs::write("/tmp/sections.json", serde_json::to_string_pretty(&steps).unwrap()).unwrap();
    }
}
