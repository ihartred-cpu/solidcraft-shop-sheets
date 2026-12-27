//! Start drawing: a new drawing from the shop's own template, with the logo placed. SolidCraft
//! lets a plugin with the `file` group read the shop folder's files through `grant:shop/<file>`,
//! so no hand work is left. A shop with only a title block SVG gets its template made from it.

use crate::shop::{Shop, GRANT};
use crate::Run;
use serde_json::{json, Value};

fn grant(name: &str) -> String {
    format!("grant:{GRANT}/{name}")
}

fn has(name: &str, run: &mut Run) -> Result<bool, String> {
    Ok(run("_has_shop", json!({"path": name}))? == true)
}

pub fn start(params: &Value, shop: &Shop, run: &mut Run) -> Result<Value, String> {
    let mut made = Vec::new();
    let template = if has(&shop.template, run)? {
        grant(&shop.template)
    } else if has(&shop.titleblock, run)? {
        let out = shop.imported();
        run("drawing.template.import", json!({"file": grant(&shop.titleblock), "path": grant(&out)}))?;
        made.push(out.clone());
        grant(&out)
    } else {
        return Err(format!(
            "the shop folder has neither {} (your drawing template) nor {} (your title block): copy them from the plugin's examples/ folder",
            shop.template, shop.titleblock
        ));
    };
    let mut create = json!({"template": template, "reply": "short"});
    if let Some(name) = params["name"].as_str().map(str::trim).filter(|n| !n.is_empty()) {
        create["name"] = json!(name);
    }
    let drawing = run("drawing.create", create)?;
    let mut logo = false;
    if let Some((file, rect)) = &shop.logo {
        if has(file, run)? {
            if let Some(sheet) = drawing["sheets"][0]["id"].as_str() {
                run("drawing.image.add", json!({"sheet": sheet, "file": grant(file), "rect_mm": rect}))?;
                logo = true;
            }
        }
    }
    Ok(json!({
        "drawing": drawing["id"].clone(),
        "template_made": made,
        "logo": logo,
        "message": format!("Started a drawing from {}{}. Run Job info next.",
            template.rsplit('/').next().unwrap_or(&template), if logo { " with your logo" } else { "" }),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shop() -> Shop {
        Shop::parse(include_str!("../examples/arch-d/shop.json")).unwrap()
    }

    fn drive(files: &[&str], p: Value) -> (Result<Value, String>, Vec<(String, Value)>) {
        let mut seen = Vec::new();
        let r = {
            let mut run = |c: &str, a: Value| -> Result<Value, String> {
                seen.push((c.to_string(), a.clone()));
                match c {
                    "_has_shop" => Ok(json!(files.contains(&a["path"].as_str().unwrap()))),
                    "drawing.create" => Ok(json!({"id": "d1", "sheets": [{"id": "s1"}]})),
                    _ => Ok(json!({})),
                }
            };
            start(&p, &shop(), &mut run)
        };
        (r, seen)
    }

    #[test]
    fn uses_the_saved_template_and_places_the_logo() {
        let s = shop();
        let (r, seen) = drive(&[&s.template, &s.logo.clone().unwrap().0], json!({"name": "1421 A"}));
        assert_eq!(r.unwrap()["logo"], true);
        let create = seen.iter().find(|(c, _)| c == "drawing.create").unwrap();
        assert_eq!(create.1["template"], format!("grant:shop/{}", s.template));
        assert_eq!(create.1["name"], "1421 A");
        assert!(seen.iter().any(|(c, a)| c == "drawing.image.add" && a["sheet"] == "s1"));
        assert!(!seen.iter().any(|(c, _)| c == "drawing.template.import"));
    }

    #[test]
    fn makes_the_template_from_the_title_block() {
        let s = shop();
        let (r, seen) = drive(&[&s.titleblock], json!({}));
        let r = r.unwrap();
        assert_eq!(r["logo"], false);
        assert_eq!(r["template_made"][0], s.imported());
        let imp = seen.iter().find(|(c, _)| c == "drawing.template.import").unwrap();
        assert_eq!(imp.1["file"], format!("grant:shop/{}", s.titleblock));
        let create = seen.iter().find(|(c, _)| c == "drawing.create").unwrap();
        assert_eq!(create.1["template"], format!("grant:shop/{}", s.imported()));
    }

    #[test]
    fn says_what_is_missing() {
        let (r, seen) = drive(&[], json!({}));
        assert!(r.unwrap_err().contains("neither"));
        assert!(!seen.iter().any(|(c, _)| c.starts_with("drawing.")));
    }
}
