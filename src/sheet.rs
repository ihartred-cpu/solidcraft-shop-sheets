//! Job info: fills in the job on the drawing the user started from the shop's template (by
//! hand: SolidCraft 0.64 lets no plugin read a template or image file).

use crate::shop::Shop;
use crate::Run;
use serde_json::{json, Value};

fn text(params: &Value, key: &str) -> String {
    params[key].as_str().unwrap_or_default().trim().to_string()
}

/// The open drawing, else the design's last one (opened), as `drawing.inspect` answers. A failed
/// command ends the run, so it looks before it opens.
pub fn open_drawing(run: &mut Run) -> Result<Value, String> {
    let list = run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    if drawings.iter().any(|d| d["open"] == true) {
        return run("drawing.inspect", json!({}));
    }
    let last = (drawings.last().and_then(|d| d["id"].as_str()))
        .ok_or("this design has no drawing yet: start one from your shop's template first")?
        .to_string();
    run("drawing.open", json!({"drawing": last}))?;
    run("drawing.inspect", json!({}))
}

/// The plugin's own key in the drawing's properties: the job, its area letter and name, the
/// client, and the view keys it placed (see `keys`).
pub const META: &str = "io.github.ihartred.shop-sheets";

/// The plugin's record on the drawing, as `drawing.inspect` gives the properties.
pub fn meta(drawing: &Value) -> Value {
    match &drawing["properties"][META] {
        Value::Object(o) => Value::Object(o.clone()),
        _ => json!({}),
    }
}

/// Saves `changes` into the plugin's record (other keys kept).
pub fn save_meta(drawing: &Value, changes: Value, run: &mut Run) -> Result<Value, String> {
    let mut m = meta(drawing);
    if let (Some(o), Some(c)) = (m.as_object_mut(), changes.as_object()) {
        for (k, v) in c {
            o.insert(k.clone(), v.clone());
        }
    }
    run("drawing.properties.set", json!({"values": {META: m.clone()}}))?;
    Ok(m)
}

/// A sheet's number, from its name: "1.2 SECTIONS" is (1, 2).
pub fn number_of(name: &str) -> Option<(u32, u32)> {
    let first = name.split_whitespace().next()?;
    let (a, b) = first.split_once('.')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// A sheet name's words, after its number: "1.2 SECTIONS" is "SECTIONS".
pub fn words(name: &str) -> &str {
    let name = name.trim();
    match number_of(name) {
        Some(_) => name.split_once(char::is_whitespace).map_or("", |(_, r)| r.trim()),
        None => name,
    }
}

/// The area's number: the first sheet's (its plan, X.0), else 1.
pub fn area_number(sheets: &[Value]) -> u32 {
    (sheets.first().and_then(|s| s["name"].as_str()).and_then(number_of)).map_or(1, |n| n.0)
}

/// The next sheet number of the area, after the highest it has: the plan is X.0, the sheets
/// drawn after it X.1, X.2...
pub fn next_number(sheets: &[Value]) -> (u32, u32) {
    let area = area_number(sheets);
    let top = (sheets.iter())
        .filter_map(|s| s["name"].as_str().and_then(number_of))
        .filter(|n| n.0 == area)
        .map(|n| n.1)
        .max();
    (area, top.map_or(0, |m| m + 1))
}

pub fn number_text(n: (u32, u32)) -> String {
    format!("{}.{}", n.0, n.1)
}

/// Whether the drawing has a sheet of these words already ("ELEVATIONS"), whatever its number.
pub fn has_sheet(sheets: &[Value], name: &str) -> Option<String> {
    let want = words(name);
    (sheets.iter())
        .filter_map(|s| s["name"].as_str())
        .find(|n| words(n).eq_ignore_ascii_case(want))
        .map(String::from)
}

/// The sheet number on a sheet, where the shop's title block has it.
pub fn number_note(shop: &Shop, sheet: &str, number: &str) -> Value {
    json!({"anchor": {"sheet": sheet}, "at": shop.sheet_number_at, "cap_mm": shop.sheet_number_cap,
        "align": "centre", "content": number})
}

/// The job number and its area letter: "1421" and "A", from the form's two fields, or from a
/// job typed as "1421-A" with no letter.
pub fn split_job(job: &str, letter: &str) -> (String, String) {
    let (job, letter) = (job.trim(), letter.trim());
    if !letter.is_empty() {
        return (job.trim_end_matches(&format!("-{letter}")[..]).to_string(), letter.to_string());
    }
    match job.rsplit_once('-') {
        Some((j, l)) if !j.is_empty() && !l.is_empty() && l.len() <= 2 && l.chars().all(|c| c.is_ascii_alphabetic()) => {
            (j.trim().to_string(), l.to_string())
        }
        _ => (job.to_string(), String::new()),
    }
}

/// The PDF's file name, as the shop names them: `1421A_Kitchen.pdf` for an area, the client's
/// last name for the whole job (`Butler_Set.pdf`).
pub fn pdf_name(job: &str, letter: &str, area: &str, client: &str, whole: bool) -> String {
    let title = |s: &str| {
        (s.split(|c: char| !c.is_alphanumeric()))
            .filter(|w| !w.is_empty())
            .map(|w| {
                let mut c = w.chars();
                let first = c.next().map(|f| f.to_uppercase().collect::<String>()).unwrap_or_default();
                first + &c.as_str().to_lowercase()
            })
            .collect::<Vec<_>>()
            .join("_")
    };
    if whole {
        let last = client.split_whitespace().last().unwrap_or("Job");
        return format!("{}_Set.pdf", title(last));
    }
    let job: String = job.chars().filter(|c| c.is_alphanumeric()).collect();
    format!("{job}{}_{}.pdf", letter.to_uppercase(), title(area))
}

/// Job info: the job number and area (the drawing's properties, which the title block and the
/// title along the bottom read), the client and contractor blocks, and the sheet number, which
/// also numbers the first sheet's name (1.0 PLAN): the sheets drawn after it follow on.
pub fn job_info(params: &Value, shop: &Shop, run: &mut Run) -> Result<Value, String> {
    let text = |params: &Value, key: &str| match shop.uppercase {
        true => text(params, key).to_uppercase(),
        false => text(params, key),
    };
    let (job, letter) = split_job(&text(params, "job"), &text(params, "letter"));
    let area = text(params, "area");
    if job.is_empty() {
        return Err("job: the job number".into());
    }
    let job_no = if letter.is_empty() { job.clone() } else { format!("{job}-{letter}") };
    let drawing = open_drawing(run)?;
    let client = text(params, "client_name");
    let mut record = json!({"job": job, "letter": letter, "area": area});
    if !client.is_empty() {
        record["client"] = json!(client);
    }
    let mut m = meta(&drawing);
    if let (Some(o), Some(c)) = (m.as_object_mut(), record.as_object()) {
        for (k, v) in c {
            o.insert(k.clone(), v.clone());
        }
    }
    run("drawing.properties.set", json!({"values": {"project": job_no, "description": area, META: m}}))?;
    let name = [job_no.as_str(), area.as_str()].join(" ").trim().to_string();
    run("drawing.set", json!({"name": name}))?;
    // each party block is the placement nearest where the shop's settings put it
    let placed = drawing["placed_symbols"].as_array().cloned().unwrap_or_default();
    let mut filled = Vec::new();
    for p in &shop.parties {
        let key = p.label.to_lowercase();
        let answers = json!({
            "Name": text(params, &format!("{key}_name")),
            "Street": text(params, &format!("{key}_street")),
            "City": text(params, &format!("{key}_city")),
        });
        if answers.as_object().unwrap().values().all(|v| v == "") {
            continue;
        }
        let dist = |s: &Value| {
            let (x, y) = (s["at"][0].as_f64().unwrap_or(1e9), s["at"][1].as_f64().unwrap_or(1e9));
            (x - p.at[0]).hypot(y - p.at[1])
        };
        let Some(s) = placed.iter().min_by(|a, b| dist(a).total_cmp(&dist(b))) else { continue };
        if dist(s) > 5.0 {
            continue;
        }
        let id = s["id"].as_str().unwrap_or_default();
        run("drawing.symbol.placed.edit", json!({"placement": id, "set": {"answers": answers}}))?;
        filled.push(p.label.clone());
    }
    let number = text(params, "sheet_number");
    let sheet = &drawing["sheets"][0];
    let mut numbered = false;
    if !number.is_empty() {
        for n in sheet["notes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let it = run("drawing.note.inspect", json!({"note": n}))?;
            let at = &it["record"]["at"];
            let (x, y) = (at[0].as_f64().unwrap_or(1e9), at[1].as_f64().unwrap_or(1e9));
            let near = (x - shop.sheet_number_at[0]).hypot(y - shop.sheet_number_at[1]) < 5.0;
            if near && it["record"]["anchor"]["sheet"].is_string() {
                run("drawing.note.edit", json!({"note": n, "set": {"content": number}}))?;
                numbered = true;
                break;
            }
        }
        // the first sheet's name carries its number: "1.0 PLAN"
        if let (Some(id), Some(_)) = (sheet["id"].as_str(), number_of(&number)) {
            let old = sheet["name"].as_str().unwrap_or(&shop.first_sheet);
            let w = match words(old) { "" => words(&shop.first_sheet), w => w };
            let renamed = format!("{number} {w}");
            if renamed != old {
                run("drawing.sheet.set", json!({"sheet": id, "name": renamed}))?;
            }
        }
    }
    let file = pdf_name(&job, &letter, &area, &client, false);
    Ok(json!({"drawing": drawing["id"], "name": name, "sheet": sheet["id"], "parties_filled": filled,
        "sheet_number": numbered, "pdf": file}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing(client_at: [f64; 2]) -> Value {
        json!({"id": "d", "sheets": [{"id": "s", "notes": ["n1"]}],
               "placed_symbols": [{"id": "far", "at": [0, 0]}, {"id": "near", "at": [client_at[0] + 0.01, client_at[1]]}]})
    }

    #[test]
    fn fills_the_open_drawing() {
        let shop = Shop::parse(include_str!("../examples/arch-d/shop.json")).unwrap();
        let client = shop.parties[0].at;
        let number_at = shop.sheet_number_at;
        let mut seen = Vec::new();
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            seen.push((cmd.to_string(), args.clone()));
            Ok(match cmd {
                "drawing.list" => json!({"drawings": [{"id": "d", "open": true}]}),
                "drawing.inspect" => drawing(client),
                "drawing.note.inspect" => json!({"record": {"at": number_at, "anchor": {"sheet": "s"}}}),
                _ => json!({}),
            })
        };
        let params = json!({"job": "1421-a", "area": "Kitchen", "client_name": "Smith", "sheet_number": "2.0"});
        let out = job_info(&params, &shop, &mut run).unwrap();
        assert_eq!(out["name"], "1421-A KITCHEN");
        assert_eq!(out["parties_filled"], json!(["Client"]));
        assert_eq!(out["sheet_number"], true);
        let edit = seen.iter().find(|(c, _)| c == "drawing.symbol.placed.edit").unwrap();
        assert_eq!(edit.1["placement"], "near");
        assert_eq!(edit.1["set"]["answers"]["Name"], "SMITH");
        assert!(!seen.iter().any(|(c, _)| c == "drawing.create" || c == "drawing.image.add"));
        // the job and its area letter are kept for the later entries
        let props = seen.iter().find(|(c, _)| c == "drawing.properties.set").unwrap();
        assert_eq!(props.1["values"]["project"], "1421-A");
        assert_eq!(props.1["values"][META]["letter"], "A");
        assert_eq!(props.1["values"][META]["job"], "1421");
        assert_eq!(out["pdf"], "1421A_Kitchen.pdf");
        // the first sheet's name takes the number
        let renamed = seen.iter().find(|(c, _)| c == "drawing.sheet.set").unwrap();
        assert_eq!(renamed.1["name"], "2.0 PLAN");
    }

    #[test]
    fn numbers_sheets_by_area() {
        let s = |names: &[&str]| names.iter().map(|n| json!({"name": n})).collect::<Vec<_>>();
        assert_eq!(number_of("1.2 SECTIONS"), Some((1, 2)));
        assert_eq!(number_of("SECTIONS"), None);
        assert_eq!(words("1.2 SECTIONS"), "SECTIONS");
        assert_eq!(words("3.0 SECTIONS 2"), "SECTIONS 2");
        assert_eq!(next_number(&s(&["1.0 PLAN"])), (1, 1));
        assert_eq!(next_number(&s(&["2.0 PLAN", "2.1 ELEVATIONS", "AS01 REPORT"])), (2, 2));
        assert_eq!(next_number(&s(&["PLAN"])), (1, 0));
        assert_eq!(has_sheet(&s(&["1.0 PLAN", "1.1 ELEVATIONS"]), "2.0 ELEVATIONS").as_deref(), Some("1.1 ELEVATIONS"));
        assert_eq!(has_sheet(&s(&["1.0 PLAN"]), "ELEVATIONS"), None);
    }

    #[test]
    fn names_jobs_and_files() {
        assert_eq!(split_job("1421-A", ""), ("1421".into(), "A".into()));
        assert_eq!(split_job("1421", "D"), ("1421".into(), "D".into()));
        assert_eq!(split_job("1421-D", "D"), ("1421".into(), "D".into()));
        assert_eq!(split_job("1421", ""), ("1421".into(), "".into()));
        assert_eq!(pdf_name("1421", "D", "WINE BAR", "", false), "1421D_Wine_Bar.pdf");
        assert_eq!(pdf_name("1421", "a", "Kitchen", "", false), "1421A_Kitchen.pdf");
        assert_eq!(pdf_name("1421", "A", "KITCHEN", "JOHN BUTLER", true), "Butler_Set.pdf");
    }

    #[test]
    fn opens_the_last_drawing_when_none_is_open() {
        let mut seen = Vec::new();
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            seen.push((cmd.to_string(), args.clone()));
            Ok(match cmd {
                "drawing.list" => json!({"drawings": [{"id": "a", "open": false}, {"id": "b", "open": false}]}),
                _ => json!({"id": "b"}),
            })
        };
        open_drawing(&mut run).unwrap();
        assert_eq!(seen[1], ("drawing.open".to_string(), json!({"drawing": "b"})));
    }

    #[test]
    fn needs_a_job_and_a_drawing() {
        let shop = Shop::parse("{}").unwrap();
        let mut run = |_: &str, _: Value| -> Result<Value, String> { Ok(json!({"drawings": []})) };
        assert!(job_info(&json!({}), &shop, &mut run).is_err());
        let e = job_info(&json!({"job": "1"}), &shop, &mut run).unwrap_err();
        assert!(e.contains("template"), "{e}");
    }
}
