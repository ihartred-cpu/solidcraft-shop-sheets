//! Bought parts that are components rather than Woodwork hardware bodies: what SolidParts
//! inserted (its component metadata says so) and anything named for a supplier in `shop.json`'s
//! `reports.bought` (default `Rincomatic`). The hardware report counts them with the rest.

use crate::report::{Data, Field, Row};
use crate::shop::Shop;
use crate::{plan::Layout, Run};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// SolidParts' key in a component's metadata.
pub const SOLIDPARTS: &str = "io.solidparts.instance";
/// Metadata reads one run may spend looking for SolidParts parts (the host limits a run's calls).
const READS: usize = 60;

/// (cabinet's name, or empty for a part outside the cabinets; item) and how many.
pub type Counts = BTreeMap<(String, String), i64>;

pub struct Found {
    pub counts: Counts,
    pub reads: usize,
    /// Components not asked about because of the limit.
    pub unread: usize,
}

fn words(shop: &Shop) -> Vec<String> {
    let listed = match shop.reports["bought"].as_array() {
        Some(a) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        None => vec!["Rincomatic".to_string()],
    };
    listed.into_iter().map(|w| w.to_lowercase()).filter(|w| !w.is_empty()).collect()
}

/// A component's name without the " (2)" a second copy gets. (A colon belongs to the name: a
/// gear set's ratio is "4:1".)
fn label(name: &str) -> &str {
    match name.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
        Some((a, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => a,
        _ => name,
    }
}

/// The component id each placement of `id` sits under, up to the root, one chain per instance.
fn chains(id: u64, comps: &BTreeMap<u64, &Value>, depth: usize) -> Vec<Vec<u64>> {
    if id == 0 {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for o in comps.get(&id).and_then(|c| c["occurrences"].as_array()).into_iter().flatten() {
        let Some(parent) = o["parent"].as_u64() else { continue };
        if depth > 16 {
            break;
        }
        for mut chain in chains(parent, comps, depth + 1) {
            chain.insert(0, parent);
            out.push(chain);
        }
    }
    out
}

/// Reads the design's bought parts. An assembly that is bought counts once, not by its pieces.
pub fn read(l: &Layout, shop: &Shop, run: &mut Run) -> Result<Found, String> {
    let tree = run("component.list", json!({}))?;
    let comps: BTreeMap<u64, &Value> = (tree["components"].as_array().into_iter().flatten())
        .filter_map(|c| Some((c["id"].as_u64()?, c)))
        .collect();
    let name = |id: u64| comps.get(&id).and_then(|c| c["name"].as_str()).unwrap_or_default();
    let words = words(shop);
    let cabinets: BTreeSet<&str> = l.cabinets.iter().map(|c| c.name.as_str()).collect();
    // Woodwork's own components (cabinets, their doors and drawers, its hardware) are not asked
    let ours = |n: &str| {
        n.starts_with("HW ") || n == "Woodwork hardware"
            || cabinets.iter().any(|c| n.strip_prefix(c).is_some_and(|r| r.is_empty() || r.starts_with(' ')))
    };
    let mut bought = BTreeSet::new();
    let (mut reads, mut unread) = (0, 0);
    for &id in comps.keys().filter(|&&id| id != 0) {
        let n = name(id);
        let lower = n.to_lowercase();
        if words.iter().any(|w| lower.contains(w)) {
            bought.insert(id);
        } else if !ours(n) {
            if reads == READS {
                unread += 1;
                continue;
            }
            reads += 1;
            let about = run("component.metadata", json!({"component": n}))?;
            if !about["metadata"][SOLIDPARTS].is_null() {
                bought.insert(id);
            }
        }
    }
    let mut counts = Counts::new();
    for &id in &bought {
        for chain in chains(id, &comps, 0) {
            if chain.iter().any(|p| bought.contains(p)) {
                continue;
            }
            let cabinet = chain.iter().map(|&p| name(p)).find(|n| cabinets.contains(n)).unwrap_or_default();
            *counts.entry((cabinet.to_string(), label(name(id)).to_uppercase())).or_insert(0) += 1;
        }
    }
    Ok(Found { counts, reads, unread })
}

/// Adds the bought parts to the hardware table. With cabinets picked, loose parts are left out.
pub fn add(data: &mut Data, l: &Layout, counts: &Counts, picked: bool) {
    let rows = data.tables.entry("hardware").or_default();
    for ((cabinet, item), qty) in counts {
        let number = l.cabinets.iter().position(|c| &c.name == cabinet).map(|i| l.numbers[i] as i64);
        if picked && number.is_none() {
            continue;
        }
        let mut r = Row::new();
        if let Some(n) = number {
            r.insert("cabinet".into(), Field::Count(n));
        }
        r.insert("cabinet_name".into(), Field::Text(cabinet.clone()));
        r.insert("item".into(), Field::Text(item.clone()));
        r.insert("qty".into(), Field::Count(*qty));
        rows.push(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(id: u64, name: &str, parents: &[u64]) -> Value {
        json!({"id": id, "name": name,
            "occurrences": parents.iter().map(|p| json!({"parent": p})).collect::<Vec<_>>()})
    }

    #[test]
    fn counts_solidparts_and_supplier_parts() {
        let tree = json!({"components": [
            {"id": 0, "name": "design", "occurrences": []},
            placed(1, "Base", &[0]),
            placed(2, "Screw · M6", &[0, 0, 3]),
            placed(3, "Gearbox · 4:1", &[0, 0]),
            placed(4, "Rincomatic lift", &[1]),
            placed(5, "Screw · M6 (2)", &[0]),
            placed(6, "Top board", &[0]),
        ]});
        let mut l = crate::plan::layout(Vec::new(), None);
        l.cabinets.push(crate::plan::Cabinet {
            name: "Base".into(), occurrence: 1, entry: "cabinet".into(), params: json!({}), link_to: None,
            bodies: Vec::new(), u: [1.0, 0.0], front: [0.0, -1.0], upper: false,
            materials: Default::default(), children: Vec::new(), own: Default::default(),
        });
        l.numbers = vec![1];
        let mut run = |cmd: &str, args: Value| -> Result<Value, String> {
            let n = args["component"].as_str().unwrap_or_default();
            Ok(match cmd {
                "component.list" => tree.clone(),
                _ if n.starts_with("Screw") || n.starts_with("Gearbox") => json!({"metadata": {SOLIDPARTS: {"part": "x"}}}),
                _ => json!({}),
            })
        };
        let shop = Shop::parse("{}").unwrap();
        let found = read(&l, &shop, &mut run).unwrap();
        let k = |c: &str, i: &str| (c.to_string(), i.to_string());
        // the screws inside the two gearboxes are the gearboxes'
        assert_eq!(found.counts, Counts::from([(k("", "SCREW · M6"), 3), (k("", "GEARBOX · 4:1"), 2),
            (k("Base", "RINCOMATIC LIFT"), 1)]));
        assert_eq!(found.unread, 0);
        let mut data = Data::build(&l, &shop, &json!({}), &[]);
        add(&mut data, &l, &found.counts, false);
        let r = crate::report::system().into_iter().find(|r| r.tag == "HW01").unwrap();
        let text = crate::report::csv(&crate::report::run(&r, &data, &shop, None), None);
        assert!(text.contains("SCREW · M6,3,\n"), "{text}");
        assert!(text.contains("RINCOMATIC LIFT,1,1\n"), "{text}");
    }
}
