//! View keys: every elevation and section is keyed back to the plan, as the shop's drawing
//! standard asks. On the plan, a tag (a circle with the view's number over the sheet it is drawn
//! on) and an arrow the way the view looks; under each elevation, the same tag beside its title.
//! Elevations are numbered 1, 2, 3 in wall order; sections keep their letters.
//!
//! The tags are two symbols the plugin defines in the drawing once: the circle with its two
//! prompts, and the arrow, which is turned the way the view looks while the circle's text stays
//! upright. What was keyed is kept in the drawing's properties (`sheet::META`), for the release
//! check.

use crate::plan::{dot, union, Box3, Layout};
use crate::sections::Frame;
use crate::Run;
use serde_json::{json, Value};

pub const KEY: &str = "Shop Sheets view key";
pub const ARROW: &str = "Shop Sheets view arrow";
/// The circle's radius, paper mm.
const R: f64 = 7.0;

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"type": "line", "a": a, "b": b})
}

/// The tag: a circle split across, the view's number above and its sheet below.
pub fn key_pieces() -> Value {
    json!([
        {"stroke": {"path": [{"type": "arc", "center": [0.0, 0.0], "radius": R, "start": 0.0, "sweep": std::f64::consts::TAU}], "line": "visible"}},
        {"stroke": {"path": [line([-R, 0.0], [R, 0.0])], "line": "thin"}},
        // a text's `at` is the middle of its letters
        {"text": {"at": [0.0, 3.2], "content": [{"field": {"source": "prompt", "key": "View"}}], "cap_mm": 3.5, "align": "centre"}},
        {"text": {"at": [0.0, -3.0], "content": [{"field": {"source": "prompt", "key": "Sheet"}}], "cap_mm": 2.5, "align": "centre"}},
    ])
}

/// The arrow: a filled point off the circle's right, turned with the placement.
pub fn arrow_pieces() -> Value {
    let (bx, by) = (R * 0.866, R * 0.5);
    let tip = [R + 5.5, 0.0];
    json!([{"fill": {"path": [line(tip, [bx, by]), line([bx, by], [bx, -by]), line([bx, -by], tip)]}}])
}

/// The two symbols' ids, defining those the drawing doesn't have yet.
pub fn symbols(drawing: &Value, run: &mut Run) -> Result<(String, String), String> {
    let have = |name: &str| {
        (drawing["symbols"].as_array().into_iter().flatten())
            .find(|s| s["name"] == name)
            .and_then(|s| s["id"].as_str())
            .map(String::from)
    };
    let mut get = |name: &str, pieces: Value| -> Result<String, String> {
        if let Some(id) = have(name) {
            return Ok(id);
        }
        let r = run("drawing.symbol.define", json!({"name": name, "pieces": pieces}))?;
        r["symbol"].as_str().map(String::from).ok_or(format!("drawing.symbol.define gave no id for {name}"))
    };
    Ok((get(KEY, key_pieces())?, get(ARROW, arrow_pieces())?))
}

/// The plan's view: the first sheet's top view, its scale and where its middle is on its plane.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanView {
    pub view: String,
    pub sheet: String,
    pub number: String,
    pub n: f64,
    pub frame: Frame,
    /// The middle of what it draws, on its plane (model mm): the view's centre on paper.
    pub centre: [f64; 2],
}

impl PlanView {
    /// From `drawing.view.inspect`'s answer.
    pub fn read(view: &str, sheet: &str, number: &str, v: &Value) -> Option<PlanView> {
        if v["direction"]["named"] != "top" && v["direction"]["direction"][2].as_f64().map_or(true, |z| z > -0.99) {
            return None;
        }
        let frame = Frame::read(v)?;
        let scale = v["settings"]["scale"]["value"].as_str().or(v["scale"]["text"].as_str())?;
        let n = crate::fmt::scale_n(scale).ok()?;
        let e = &v["extents"];
        let c = |i: usize| Some((e["min"][i].as_f64()? + e["max"][i].as_f64()?) / 2.0);
        Some(PlanView { view: view.into(), sheet: sheet.into(), number: number.into(), n, frame, centre: [c(0)?, c(1)?] })
    }

    /// A floor point's place on paper, mm from the view's centre.
    pub fn paper(&self, p: [f64; 2]) -> [f64; 2] {
        let q = self.frame.on([p[0], p[1], 0.0]);
        [round((q[0] - self.centre[0]) / self.n), round((q[1] - self.centre[1]) / self.n)]
    }

    /// A floor direction's angle on paper, degrees counter-clockwise from paper's right.
    pub fn angle(&self, d: [f64; 2]) -> f64 {
        let x = d[0] * self.frame.x[0] + d[1] * self.frame.x[1];
        let y = d[0] * self.frame.y[0] + d[1] * self.frame.y[1];
        (y.atan2(x).to_degrees() * 100.0).round() / 100.0
    }
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The plan view, when the plan is drawn: the first sheet's first view that looks down.
pub fn plan_view(drawing: &Value, run: &mut Run) -> Result<Option<PlanView>, String> {
    let Some(sheet) = drawing["sheets"].as_array().and_then(|s| s.first()) else { return Ok(None) };
    let sid = sheet["id"].as_str().unwrap_or_default();
    let number = sheet["name"].as_str().and_then(crate::sheet::number_of).map(crate::sheet::number_text).unwrap_or_default();
    for v in sheet["views"].as_array().into_iter().flatten().filter(|v| v["kind"] == "base") {
        let Some(id) = v["id"].as_str() else { continue };
        let it = run("drawing.view.inspect", json!({"view": id}))?;
        if let Some(p) = PlanView::read(id, sid, &number, &it) {
            return Ok(Some(p));
        }
    }
    Ok(None)
}

/// Where a wall's tags stand on the floor: `d` along its fronts (from the farthest front of its
/// cabinets), at `along` on the wall (model mm along `right`).
pub fn spot(l: &Layout, occurrences: &[u64], front: [f64; 2], right: [f64; 2], along: f64, d: f64) -> [f64; 2] {
    let all: Option<Box3> = union((l.cabinets.iter())
        .filter(|c| occurrences.contains(&c.occurrence))
        .flat_map(|c| c.bodies.iter().map(|(_, b)| *b)));
    let reach = all.map_or(0.0, |b| {
        [b[0][0], b[1][0]].iter().flat_map(|&x| [b[0][1], b[1][1]].map(|y| dot([x, y], front))).fold(f64::MIN, f64::max)
    });
    let k = reach + d;
    [right[0] * along + front[0] * k, right[1] * along + front[1] * k]
}

/// The commands that key one view on the plan: its tag at `at` (floor mm) and its arrow looking
/// `look` (a floor direction).
pub fn on_plan(p: &PlanView, key: &str, arrow: &str, at: [f64; 2], look: [f64; 2], label: &str, sheet: &str) -> Vec<Value> {
    let paper = p.paper(at);
    vec![
        json!({"symbol": key, "anchor": {"view": p.view}, "at": paper, "answers": {"View": label, "Sheet": sheet}}),
        json!({"symbol": arrow, "anchor": {"view": p.view}, "at": paper, "angle": p.angle(look)}),
    ]
}

/// Places the plan's tags (the `on_plan` commands) and gives the placements' ids.
pub fn place(run: &mut Run, steps: Vec<Value>) -> Result<Vec<String>, String> {
    let mut ids = Vec::new();
    for s in steps {
        let r = run("drawing.symbol.place", s)?;
        if let Some(id) = r["placement"].as_str() {
            ids.push(id.to_string());
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top() -> Value {
        json!({"direction": {"named": "top", "direction": [0, 0, -1], "origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 1, 0]},
            "settings": {"scale": {"value": "1:12"}},
            "extents": {"min": [-914.4, -1376.3625], "max": [2590.8, 300.0375]}})
    }

    #[test]
    fn reads_the_plan_view() {
        let p = PlanView::read("v", "s", "1.0", &top()).unwrap();
        assert_eq!(p.n, 12.0);
        // the view's middle is the middle of what it draws
        assert_eq!(p.paper([838.2, -538.1625]), [0.0, 0.0]);
        assert_eq!(p.paper([838.2 + 120.0, -538.1625]), [10.0, 0.0]);
        // looking at the back wall (+y) points up the paper
        assert_eq!(p.angle([0.0, 1.0]), 90.0);
        assert_eq!(p.angle([-1.0, 0.0]), 180.0);
        // a front view is no plan
        let mut front = top();
        front["direction"] = json!({"named": "front", "direction": [0, 1, 0], "origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 0, 1]});
        assert!(PlanView::read("v", "s", "1.0", &front).is_none());
    }

    #[test]
    fn tags_stand_in_front_of_the_wall() {
        let l = crate::plan::tests::kitchen_pub();
        let ws = crate::elevations::walls(&l);
        let w = &ws[0];
        let r = crate::elevations::right_of(w.front);
        let at = spot(&l, &w.occurrences, w.front, r, 500.0, 300.0);
        // the back wall's cabinets face -y; 24 in deep from y = 0, so 300 mm past their fronts
        assert!((at[0] - 500.0).abs() < 0.01, "{at:?}");
        assert!(at[1] < -600.0 - 290.0 && at[1] > -1000.0, "{at:?}");
        let p = PlanView::read("v", "s", "1.0", &top()).unwrap();
        let steps = on_plan(&p, "K", "A", at, [-w.front[0], -w.front[1]], "1", "1.1");
        assert_eq!(steps[0]["answers"], json!({"View": "1", "Sheet": "1.1"}));
        assert_eq!(steps[1]["angle"], 90.0);
        assert_eq!(steps[0]["at"], steps[1]["at"]);
    }

    #[test]
    fn defines_the_symbols_once() {
        let mut seen = Vec::new();
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            seen.push(args["name"].clone());
            assert_eq!(cmd, "drawing.symbol.define");
            Ok(json!({"symbol": "new"}))
        };
        let d = json!({"symbols": [{"id": "k1", "name": KEY}]});
        assert_eq!(symbols(&d, &mut run).unwrap(), ("k1".to_string(), "new".to_string()));
        assert_eq!(seen, vec![json!(ARROW)]);
    }
}
