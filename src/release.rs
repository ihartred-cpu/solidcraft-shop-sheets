//! Before release: the area's PDF, named as the shop names them, and the release check, which
//! runs the shop drawing standard's checklist (SHOP-STD section 04) over the open drawing.
//!
//! The check reads what it can from the drawing: the job fields, the sheet numbers, the view
//! keys the plugin placed (kept in the drawing's properties), the dimensions, and SolidCraft's
//! own drawing check. What only a person can judge is listed as CHECK; what the plugin doesn't
//! draw yet (the finish schedule, door marks, appliance call-outs) as TODO. The list goes back
//! as the reply and, as Markdown, into the shop folder's `checks/`.

use crate::sheet::{self, meta, number_of, number_text, pdf_name};
use crate::shop::{self, Shop};
use crate::Run;
use serde_json::{json, Value};

/// A sixteenth of an inch, mm: how close a chain must sum to its overall.
const SIXTEENTH: f64 = 25.4 / 16.0;

/// Texts a title block shows before it is filled in.
const PLACEHOLDERS: &[&str] = &["JOB NO", "AREA", "MM/DD/YYYY", "-", "--", "—", "XX", "TBD"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Pass,
    Fail,
    /// Only a person can tell.
    Check,
    /// Shop Sheets doesn't draw it yet.
    Todo,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Pass => "PASS",
            State::Fail => "FAIL",
            State::Check => "CHECK",
            State::Todo => "TODO",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub group: &'static str,
    pub text: &'static str,
    pub state: State,
    pub why: String,
}

fn item(group: &'static str, text: &'static str, state: State, why: impl Into<String>) -> Item {
    Item { group, text, state, why: why.into() }
}

/// The job as Job info saved it, falling back on the drawing's properties.
pub struct Job {
    pub job: String,
    pub letter: String,
    pub area: String,
    pub client: String,
}

pub fn job(drawing: &Value) -> Job {
    let m = meta(drawing);
    let s = |v: &Value| v.as_str().unwrap_or_default().trim().to_string();
    let props = &drawing["properties"];
    let (j, l) = match s(&m["job"]) {
        j if !j.is_empty() => (j, s(&m["letter"])),
        _ => sheet::split_job(&s(&props["project"]), ""),
    };
    let area = match s(&m["area"]) {
        a if !a.is_empty() => a,
        _ => s(&props["description"]),
    };
    Job { job: j, letter: l, area, client: s(&m["client"]) }
}

fn filled(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty() && !PLACEHOLDERS.iter().any(|p| p.eq_ignore_ascii_case(t))
}

/// The Export PDF entry: the drawing's printed sheets as one PDF in the shop folder's
/// `exports/`, named `1421A_Kitchen.pdf`, or `Butler_Set.pdf` for the whole job.
pub fn export_pdf(params: &Value, _shop: &Shop, run: &mut Run) -> Result<Value, String> {
    let drawing = sheet::open_drawing(run)?;
    let j = job(&drawing);
    if !filled(&j.job) || !filled(&j.area) {
        return Err("the drawing has no job number or area yet: run Job info first".into());
    }
    let whole = params["set"].as_str() == Some("whole job");
    if whole && j.client.is_empty() {
        return Err("a whole-job set is named for the client: give the client's name in Job info".into());
    }
    let file = pdf_name(&j.job, &j.letter, &j.area, &j.client, whole);
    let sheets: Vec<String> = (drawing["sheets"].as_array().into_iter().flatten())
        .filter(|s| s["excluded"]["print"] != true)
        .filter_map(|s| s["id"].as_str().map(String::from))
        .collect();
    if sheets.is_empty() {
        return Err("every sheet is left out of printing".into());
    }
    let path = format!("grant:{}/exports/{file}", shop::GRANT);
    let r = run("drawing.export", json!({"format": "pdf", "sheets": sheets, "path": path}))?;
    Ok(json!({"file": file, "path": r["path"].clone(), "pages": sheets.len(),
        "message": format!("Wrote {file} ({} sheets) to the shop folder's exports.", sheets.len())}))
}

/// What the check reads, gathered once from the app, so the checks themselves are plain.
#[derive(Debug, Default, Clone)]
pub struct Facts {
    pub drawing: Value,
    /// Each sheet's notes anchored to the sheet: (sheet id, at, text).
    pub notes: Vec<(String, [f64; 2], String)>,
    /// Each dimension of the plan and the elevations: (view, inspect's answer).
    pub dims: Vec<(String, Value)>,
    pub check: Value,
}

pub fn gather(run: &mut Run) -> Result<Facts, String> {
    let drawing = sheet::open_drawing(run)?;
    let mut f = Facts { drawing: drawing.clone(), ..Default::default() };
    let sheets = drawing["sheets"].as_array().cloned().unwrap_or_default();
    // the numbered sheets' own notes (not the report sheets', whose tables are notes too): a run
    // may send only so many app commands
    let mut budget = 180;
    for s in sheets.iter().filter(|s| s["name"].as_str().and_then(number_of).is_some()) {
        let sid = s["id"].as_str().unwrap_or_default().to_string();
        for n in s["notes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let it = run("drawing.note.inspect", json!({"note": n}))?;
            let at = [it["record"]["at"][0].as_f64().unwrap_or(-1e9), it["record"]["at"][1].as_f64().unwrap_or(-1e9)];
            let text = match it["text"].as_str() {
                Some(t) => t.to_string(),
                None => it["record"]["content"].as_str().unwrap_or_default().to_string(),
            };
            f.notes.push((sid.clone(), at, text));
        }
    }
    // the plan's and the elevations' dimensions: the first sheet's views and those keyed
    let m = meta(&drawing);
    let mut views: Vec<String> = (sheets.first().map(|s| s["views"].clone()).unwrap_or_default().as_array().into_iter().flatten())
        .filter_map(|v| v["id"].as_str().map(String::from))
        .collect();
    views.extend(m["elevations"].as_array().into_iter().flatten().filter_map(|e| e["view"].as_str().map(String::from)));
    for s in &sheets {
        for v in s["views"].as_array().into_iter().flatten() {
            let Some(id) = v["id"].as_str() else { continue };
            if !views.iter().any(|w| w == id) {
                continue;
            }
            for d in v["dimensions"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                f.dims.push((id.to_string(), run("drawing.dimension.inspect", json!({"dimension": d}))?));
            }
        }
    }
    f.check = run("drawing.check", json!({}))?;
    Ok(f)
}

/// Every view of the drawing: (sheet index, view).
fn all_views(d: &Value) -> Vec<(usize, Value)> {
    (d["sheets"].as_array().into_iter().flatten().enumerate())
        .flat_map(|(i, s)| s["views"].as_array().cloned().unwrap_or_default().into_iter().map(move |v| (i, v)))
        .collect()
}

/// The checklist, in the standard's order.
pub fn checks(f: &Facts, shop: &Shop) -> Vec<Item> {
    let d = &f.drawing;
    let m = meta(d);
    let j = job(d);
    let sheets = d["sheets"].as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();

    // Title block & sheet
    const TB: &str = "Title block & sheet";
    let numbered: Vec<&Value> = sheets.iter().filter(|s| s["name"].as_str().and_then(number_of).is_some()).collect();
    let mut problems = Vec::new();
    if !filled(&j.job) {
        problems.push("no job number (Job info)".to_string());
    }
    if j.letter.is_empty() {
        problems.push("no area letter (Job info)".to_string());
    }
    if !filled(&j.area) {
        problems.push("no area name (Job info)".to_string());
    }
    for s in &numbered {
        let name = s["name"].as_str().unwrap_or_default();
        let want = number_of(name).map(number_text).unwrap_or_default();
        let sid = s["id"].as_str().unwrap_or_default();
        let shown = (f.notes.iter())
            .filter(|(id, at, _)| id == sid && (at[0] - shop.sheet_number_at[0]).hypot(at[1] - shop.sheet_number_at[1]) < 5.0)
            .map(|(_, _, t)| t.trim().to_string())
            .next();
        match shown {
            Some(t) if t == want => {}
            Some(t) => problems.push(format!("`{name}` shows sheet number {t}")),
            None => problems.push(format!("`{name}` shows no sheet number")),
        }
    }
    let loose: Vec<&str> = (sheets.iter())
        .filter(|s| s["excluded"]["print"] != true)
        .filter_map(|s| s["name"].as_str())
        .filter(|n| number_of(n).is_none())
        .collect();
    let file = pdf_name(&j.job, &j.letter, &j.area, &j.client, false);
    let state = match (problems.is_empty(), loose.is_empty()) {
        (false, _) => State::Fail,
        (true, false) => State::Check,
        (true, true) => State::Pass,
    };
    let mut why = if problems.is_empty() { format!("{}-{} {} prints as {file}", j.job, j.letter, j.area) } else { problems.join("; ") };
    if !loose.is_empty() {
        why += &format!("; printed sheets with no number: {}", loose.join(", "));
    }
    out.push(item(TB, "Job No., Area, and Sheet No. filled and match the file name", state, why));

    let mut blanks: Vec<String> = (f.notes.iter())
        .filter(|(_, _, t)| !filled(t) && !t.trim().is_empty())
        .map(|(sid, _, t)| format!("`{t}` on {}", sheet_name(d, sid)))
        .collect();
    for p in d["placed_symbols"].as_array().into_iter().flatten() {
        for (k, v) in p["answers"].as_object().into_iter().flatten() {
            let v = v.as_str().unwrap_or_default();
            let placeholder = shop.parties.iter().any(|party| shop::placeholders(&party.label).iter().any(|(pk, pv)| pk == k && pv == v));
            if placeholder {
                blanks.push(format!("{k} `{v}` on a party block"));
            }
        }
    }
    for x in findings(f, &["empty_field"]) {
        blanks.push(x);
    }
    out.push(item(TB, "Date, Scale, Sheet Size, and Drawn-by initials filled, no blank dashes",
        if blanks.is_empty() { State::Check } else { State::Fail },
        if blanks.is_empty() { "no placeholder text found: read the title block once".to_string() } else { blanks.join("; ") }));

    let rows = d["revisions"]["rows"].as_array().cloned().unwrap_or_default();
    let (state, why) = match rows.last() {
        None => (State::Check, "no revision rows: right for a first issue; a reissue needs a dated row (Add Drawing Revision)".to_string()),
        Some(r) if r["date"].as_str().is_some_and(|t| !t.trim().is_empty()) => {
            (State::Pass, format!("revision {} dated {}", r["revision"].as_str().unwrap_or("?"), r["date"].as_str().unwrap_or("")))
        }
        Some(r) => (State::Fail, format!("revision {} has no date", r["revision"].as_str().unwrap_or("?"))),
    };
    out.push(item(TB, "Revision table has a dated row for this issue; prior rows untouched", state, why));
    out.push(item(TB, "Approval signature line left blank for client sign-off", State::Check, "left to the client"));
    out.push(item(TB, "Finish schedule present and positioned above the title block", State::Todo, "Shop Sheets draws no finish schedule yet"));

    // Finish schedule
    const FS: &str = "Finish schedule";
    for t in [
        "Every code in the schedule (WD/INT/DB/PL) appears at least once on the sheet",
        "Every material shown on the sheet has a matching schedule code",
        "Grain direction called out for any WD code where it's visible",
        "Any TBD finish has an owner and a resolve-by note",
    ] {
        out.push(item(FS, t, State::Todo, "no finish schedule yet"));
    }

    // Views & dimensions
    const VD: &str = "Views & dimensions";
    let views = all_views(d);
    let view_ids: Vec<&str> = views.iter().filter_map(|(_, v)| v["id"].as_str()).collect();
    let placed: Vec<&str> = (d["placed_symbols"].as_array().into_iter().flatten()).filter_map(|p| p["id"].as_str()).collect();
    let keyed: Vec<Value> = (m["elevations"].as_array().into_iter().flatten())
        .chain(m["sections"].as_array().into_iter().flatten())
        .cloned()
        .collect();
    let orphans: Vec<String> = (keyed.iter())
        .filter(|k| k["plan"].as_array().is_some_and(|p| !p.is_empty()))
        .filter(|k| !view_ids.contains(&k["view"].as_str().unwrap_or_default()))
        .map(|k| format!("tag {} ({})", k["key"].as_str().unwrap_or("?"), k["wall"].as_str().unwrap_or("?")))
        .collect();
    out.push(item(VD, "Every elevation/section tag on the plan has a matching drawn view",
        if orphans.is_empty() { State::Pass } else { State::Fail },
        if orphans.is_empty() { format!("{} tags, each with its view", keyed.iter().filter(|k| k["plan"].as_array().is_some_and(|p| !p.is_empty())).count()) }
        else { format!("no view for {}", orphans.join(", ")) }));

    // the drawn elevations and sections: views on numbered sheets after the plan, but the
    // sections sheets' small key elevations
    let section_sheets: Vec<usize> = (views.iter()).filter(|(_, v)| v["kind"] == "section").map(|(i, _)| *i).collect();
    let mut unkeyed = Vec::new();
    for (i, v) in &views {
        let numbered = sheets[*i]["name"].as_str().and_then(number_of).is_some_and(|n| n.1 > 0);
        if !numbered || (v["kind"] == "base" && section_sheets.contains(i)) {
            continue;
        }
        let id = v["id"].as_str().unwrap_or_default();
        let k = keyed.iter().find(|k| k["view"] == id);
        let on_plan = k.and_then(|k| k["plan"].as_array()).is_some_and(|p| !p.is_empty() && p.iter().all(|x| placed.contains(&x.as_str().unwrap_or_default())));
        if !on_plan {
            unkeyed.push(format!("{} on {}", v["label"].as_str().unwrap_or(id), sheets[*i]["name"].as_str().unwrap_or("?")));
        }
    }
    out.push(item(VD, "Every drawn elevation/section is keyed back to the plan",
        if unkeyed.is_empty() { State::Pass } else { State::Fail },
        if unkeyed.is_empty() { "each has its tag on the plan".to_string() }
        else { format!("not keyed: {} (draw the plan before the elevations and sections)", unkeyed.join(", ")) }));

    let empty: Vec<&str> = (sheets.iter())
        .filter(|s| s["excluded"]["print"] != true)
        .filter(|s| {
            let n = |k: &str| s[k].as_array().map_or(0, |a| a.len());
            n("views") + n("tables") + n("images") == 0 && n("notes") <= 1
        })
        .filter_map(|s| s["name"].as_str())
        .collect();
    out.push(item(VD, "No blank or placeholder sheet in the set", if empty.is_empty() { State::Pass } else { State::Fail },
        if empty.is_empty() { format!("{} sheets, none blank", sheets.len()) } else { format!("blank: {}", empty.join(", ")) }));

    let chain = |v: &Value| v["record"]["kind"]["chain"].is_object();
    let value = |v: &Value| v["value"].as_f64();
    // an elevation's height chain (toe kick, case, gap) has no overall: only widths are bays
    let heights = |view: &str, v: &Value| {
        v["record"]["kind"]["chain"]["direction"] == "vertical"
            && m["elevations"].as_array().into_iter().flatten().any(|e| e["view"] == view)
    };
    let mut short = Vec::new();
    let mut chains = 0;
    for (view, c) in f.dims.iter().filter(|(w, v)| chain(v) && !heights(w, v)) {
        chains += 1;
        let Some(total) = value(c) else { continue };
        let overall = (f.dims.iter())
            .filter(|(w, v)| w == view && !chain(v))
            .filter_map(|(_, v)| value(v))
            .any(|o| (o - total).abs() <= SIXTEENTH);
        if !overall {
            short.push(format!("{:.0} mm chain on {view}", total));
        }
    }
    out.push(item(VD, "Bay dimensions sum to the stated overall, to the nearest 1/16\"",
        if short.is_empty() { State::Pass } else { State::Fail },
        if short.is_empty() { format!("{chains} chains, each with its overall") } else { format!("no overall that matches: {}", short.join(", ")) }));

    let ec = &m["elevation_checks"];
    let (state, why) = match (m["elevations"].as_array().is_some_and(|e| !e.is_empty()), ec["toe_kick"] == true, ec["ceiling"].is_number()) {
        (false, _, _) => (State::Fail, "no elevations drawn by Shop Sheets".to_string()),
        (true, false, _) => (State::Fail, "the elevations were drawn without dimensions".to_string()),
        (true, true, false) => (State::Fail, "toe kick dimensioned; no ceiling height given (Elevations' Ceiling, or shop.json elevations.ceiling)".to_string()),
        (true, true, true) => (State::Pass, "toe kick in the height chain; ceiling and gap called out".to_string()),
    };
    out.push(item(VD, "Toe kick height and soffit/ceiling gap dimensioned separately from the case height", state, why));

    let flagged = (f.dims.iter())
        .filter(|(_, v)| v["record"]["override_text"].as_str().is_some_and(|t| t.contains("VERIFY")))
        .count();
    let flagged_notes = f.notes.iter().filter(|(_, _, t)| t.contains("VERIFY")).count();
    out.push(item(VD, "Field-dependent dimensions flagged VERIFY",
        if flagged > 0 { State::Pass } else { State::Fail },
        if flagged > 0 { format!("{flagged} dimensions read VERIFY{}; check none is missed", if flagged_notes > 0 { format!(", {flagged_notes} notes") } else { String::new() }) }
        else { "no dimension reads VERIFY".to_string() }));
    out.push(item(VD, "Door/drawer count shown on the elevation matches the actual box count", State::Todo,
        "door swing and drawer marks are not drawn yet"));

    // Appliances & hardware
    const AH: &str = "Appliances & hardware";
    out.push(item(AH, "Every built-in appliance called out with full make, model, and nominal size", State::Todo,
        "the model holds no appliances yet"));
    out.push(item(AH, "Appliance opening dimensions checked against the manufacturer cut sheet", State::Check,
        "openings are flagged OPENING VERIFY on the elevations"));
    out.push(item(AH, "Venting, make-up air, or steam chase noted for any appliance that needs one", State::Check, ""));
    out.push(item(AH, "Non-stock hardware (organizers, roll-outs, lighting) called out with vendor and model", State::Check, ""));

    // SolidCraft's own check of the drawing
    let bad = findings(f, &["lost", "ambiguous", "unmeasurable", "suppressed", "failed", "out_of_date", "outside_sheet", "overlapping_views"]);
    out.push(item("Drawing", "SolidCraft's drawing check: nothing lost, failed, off the sheet or overlapping",
        if bad.is_empty() { State::Pass } else { State::Fail },
        if bad.is_empty() { "no findings".to_string() } else { bad.join("; ") }));
    out
}

fn sheet_name(d: &Value, id: &str) -> String {
    (d["sheets"].as_array().into_iter().flatten())
        .find(|s| s["id"] == id)
        .and_then(|s| s["name"].as_str())
        .unwrap_or(id)
        .to_string()
}

/// SolidCraft's findings of these kinds, as text.
fn findings(f: &Facts, kinds: &[&str]) -> Vec<String> {
    (f.check["findings"].as_array().into_iter().flatten())
        .filter(|x| x["kind"].as_str().is_some_and(|k| kinds.contains(&k)))
        .map(|x| {
            format!("{} {} {} on {}: {}", x["kind"].as_str().unwrap_or("?"), x["object"]["kind"].as_str().unwrap_or("?"),
                x["object"]["id"].as_str().unwrap_or("?"), sheet_name(&f.drawing, x["sheet"].as_str().unwrap_or("?")),
                x["why"].as_str().unwrap_or(""))
        })
        .collect()
}

/// The checklist as Markdown, for the shop folder.
pub fn markdown(title: &str, items: &[Item]) -> String {
    let mut s = format!("# Release check: {title}\n\n");
    let count = |st: State| items.iter().filter(|i| i.state == st).count();
    s += &format!("{} pass, {} fail, {} for a person to check, {} not drawn yet\n", count(State::Pass), count(State::Fail),
        count(State::Check), count(State::Todo));
    let mut group = "";
    for i in items {
        if i.group != group {
            group = i.group;
            s += &format!("\n## {group}\n\n");
        }
        let mark = if i.state == State::Pass { "x" } else { " " };
        s += &format!("- [{mark}] **{}** {}", i.state.word(), i.text);
        if !i.why.is_empty() {
            s += &format!(": {}", i.why);
        }
        s += "\n";
    }
    s
}

/// The Release check entry.
pub fn release_check(_params: &Value, shop: &Shop, run: &mut Run) -> Result<Value, String> {
    let f = gather(run)?;
    let items = checks(&f, shop);
    let j = job(&f.drawing);
    let base = pdf_name(&j.job, &j.letter, &j.area, &j.client, false).trim_end_matches(".pdf").to_string();
    let title = format!("{}-{} {}", j.job, j.letter, j.area);
    let text = markdown(&title, &items);
    let file = format!("checks/{base}_release_check.md");
    // the list is the reply; the file is a copy, when the shop folder can be written
    let written = run("_write_shop", json!({"path": file, "text": text})).is_ok();
    let count = |st: State| items.iter().filter(|i| i.state == st).count();
    let fails: Vec<String> = items.iter().filter(|i| i.state == State::Fail).map(|i| format!("{}: {}", i.text, i.why)).collect();
    Ok(json!({
        "pass": count(State::Pass), "fail": count(State::Fail), "check": count(State::Check), "todo": count(State::Todo),
        "fails": fails,
        "file": if written { json!(file) } else { Value::Null },
        "items": items.iter().map(|i| json!({"group": i.group, "item": i.text, "state": i.state.word(), "why": i.why})).collect::<Vec<_>>(),
        "message": format!("{} pass, {} fail, {} to check by eye, {} not drawn yet{}", count(State::Pass), count(State::Fail),
            count(State::Check), count(State::Todo), if written { format!(" (written to {file})") } else { String::new() }),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shop() -> Shop {
        Shop::parse(include_str!("../examples/arch-d/shop.json")).unwrap()
    }

    /// A drawing as the entries leave it: plan, elevations keyed, a sections sheet.
    fn facts() -> Facts {
        let at = shop().sheet_number_at;
        let drawing = json!({
            "properties": {"project": "1421-A", "description": "KITCHEN",
                sheet::META: {"job": "1421", "letter": "A", "area": "KITCHEN", "client": "JOHN BUTLER",
                    "elevations": [{"view": "e1", "key": "1", "sheet": "1.1", "wall": "BACK WALL", "plan": ["t1", "t2"]}],
                    "sections": [{"view": "x1", "key": "A", "sheet": "1.2", "wall": "BACK WALL", "plan": ["t3", "t4"]}],
                    "elevation_checks": {"toe_kick": true, "verify": true, "ceiling": 2438.4}}},
            "revisions": {"rows": []},
            "placed_symbols": [{"id": "t1"}, {"id": "t2"}, {"id": "t3"}, {"id": "t4"},
                {"id": "c", "answers": {"Name": "JOHN BUTLER", "Street": "1 MAIN ST", "City": "TOWN"}}],
            "sheets": [
                {"id": "s0", "name": "1.0 PLAN", "notes": ["n0", "n1"], "views": [{"id": "p", "kind": "base", "dimensions": ["d1", "d2"]}]},
                {"id": "s1", "name": "1.1 ELEVATIONS", "notes": ["n2"], "views": [{"id": "e1", "kind": "base", "label": "Front", "dimensions": []}]},
                {"id": "s2", "name": "1.2 SECTIONS", "notes": ["n3"], "views": [{"id": "k", "kind": "base"}, {"id": "x1", "kind": "section", "label": "A-A"}]},
            ]});
        Facts {
            drawing,
            notes: vec![("s0".into(), at, "1.0".into()), ("s0".into(), [10.0, 10.0], "PLAN".into()),
                ("s1".into(), at, "1.1".into()), ("s2".into(), at, "1.2".into())],
            dims: vec![
                ("p".into(), json!({"value": 3505.2, "record": {"kind": {"chain": {}}}})),
                ("p".into(), json!({"value": 3505.2, "record": {"kind": {"linear": {}}, "override_text": "{value} VERIFY"}})),
            ],
            check: json!({"findings": []}),
        }
    }

    fn state(items: &[Item], start: &str) -> State {
        items.iter().find(|i| i.text.starts_with(start)).unwrap_or_else(|| panic!("no item {start}")).state
    }

    #[test]
    fn a_finished_set_passes_what_it_can() {
        let items = checks(&facts(), &shop());
        assert_eq!(items.len(), 21);
        let fails: Vec<_> = items.iter().filter(|i| i.state == State::Fail).collect();
        assert!(fails.is_empty(), "{fails:#?}");
        assert_eq!(state(&items, "Job No."), State::Pass);
        assert!(items[0].why.contains("1421A_Kitchen.pdf"), "{}", items[0].why);
        assert_eq!(state(&items, "Every elevation/section tag"), State::Pass);
        assert_eq!(state(&items, "Every drawn elevation"), State::Pass);
        assert_eq!(state(&items, "Bay dimensions"), State::Pass);
        assert_eq!(state(&items, "Field-dependent"), State::Pass);
        assert_eq!(state(&items, "Toe kick"), State::Pass);
        assert_eq!(state(&items, "Finish schedule present"), State::Todo);
    }

    #[test]
    fn height_chains_need_no_overall() {
        let mut f = facts();
        let up = json!({"value": 876.3, "record": {"kind": {"chain": {"direction": "vertical"}}}});
        f.dims.push(("e1".into(), up.clone()));
        f.drawing["properties"][sheet::META]["elevations"] = json!([{"view": "e1", "key": "1"}]);
        assert_eq!(state(&checks(&f, &shop()), "Bay dimensions"), State::Pass);
        // the plan's side wall runs up the paper too, and does need one
        f.dims.push(("p".into(), up));
        assert_eq!(state(&checks(&f, &shop()), "Bay dimensions"), State::Fail);
    }

    #[test]
    fn finds_what_is_missing() {
        let mut f = facts();
        // the elevations sheet lost its number, the plan its overall, a tag its view
        f.notes.retain(|n| n.2 != "1.1");
        f.dims.pop();
        f.drawing["sheets"][1]["views"] = json!([{"id": "e2", "kind": "base", "label": "Front"}]);
        f.drawing["properties"][sheet::META]["elevation_checks"]["ceiling"] = Value::Null;
        f.drawing["placed_symbols"][4]["answers"]["Street"] = json!("STREET");
        f.drawing["sheets"].as_array_mut().unwrap().push(json!({"id": "s3", "name": "1.3 ISLAND", "notes": ["n9"]}));
        f.drawing["revisions"]["rows"] = json!([{"revision": "1", "date": ""}]);
        let items = checks(&f, &shop());
        let failed = |start: &str| assert_eq!(state(&items, start), State::Fail, "{start}");
        failed("Job No.");
        failed("Date, Scale");
        failed("Revision table");
        failed("Every elevation/section tag");
        failed("Every drawn elevation");
        failed("No blank");
        failed("Bay dimensions");
        failed("Toe kick");
        failed("Field-dependent");
        let md = markdown("1421-A KITCHEN", &items);
        assert!(md.contains("## Views & dimensions") && md.contains("- [ ] **FAIL** No blank or placeholder sheet in the set: blank: 1.3 ISLAND"), "{md}");
    }

    #[test]
    fn exports_the_area_pdf() {
        let mut seen = Vec::new();
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            seen.push((cmd.to_string(), args.clone()));
            Ok(match cmd {
                "drawing.list" => json!({"drawings": [{"id": "d", "open": true}]}),
                "drawing.inspect" => {
                    let mut d = facts().drawing;
                    d["sheets"][2]["excluded"] = json!({"print": true});
                    d
                }
                _ => json!({"path": "C:/shop/exports/1421A_Kitchen.pdf"}),
            })
        };
        let out = export_pdf(&json!({}), &shop(), &mut run).unwrap();
        assert_eq!(out["file"], "1421A_Kitchen.pdf");
        let whole = export_pdf(&json!({"set": "whole job"}), &shop(), &mut run).unwrap();
        assert_eq!(whole["file"], "Butler_Set.pdf");
        let e = &seen.iter().find(|(c, _)| c == "drawing.export").unwrap().1;
        assert_eq!(e["path"], "grant:shop/exports/1421A_Kitchen.pdf");
        assert_eq!(e["sheets"], json!(["s0", "s1"]));
    }
}
