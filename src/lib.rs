//! Shop Sheets: shop drawing sheets for SolidCraft on your own title block. The modules are plain
//! Rust that turn the dialog's values into app commands, so `cargo test` covers them; only
//! `guest` touches the wasm bindings.

pub mod assembly;
pub mod axo;
pub mod bought;
pub mod elevations;
pub mod exploded;
pub mod fmt;
pub mod general;
pub mod keys;
pub mod plan;
pub mod report;
pub mod release;
pub mod reports;
pub mod sections;
pub mod sheet;
pub mod shop;
pub mod start;

use serde_json::Value;

/// Runs one app command and returns its reply. Two are the plugin's own: `_read_shop` reads a
/// file of the shop folder (`{"path"}`, `shop.json` when none) as text, and `_write_shop` writes
/// one (`{"path", "text"}`). `_has_shop` answers whether a file of it can be read.
pub type Run<'a> = dyn FnMut(&str, Value) -> Result<Value, String> + 'a;

/// The settings a live preview uses: SolidCraft runs a dialog's preview with none of the
/// plugin's folder grants, and a denied read ends the run, so a preview doesn't read the shop
/// folder at all and draws with the 24 x 36 example's layout.
pub const PREVIEW_SHOP: &str = include_str!("../examples/arch-d/shop.json");

/// The shop's settings: the shop folder's `shop.json`, or the example's in a live preview.
pub fn shop(run: &mut Run) -> Result<shop::Shop, String> {
    let preview = run("plugin.preview", serde_json::json!({}))?;
    if preview["preview"] == true {
        return shop::Shop::parse(PREVIEW_SHOP);
    }
    let reply = run("_read_shop", Value::Null).map_err(|e| {
        format!("could not read {} in your shop folder ({e}): copy one from the plugin's examples/ folder", shop::FILE)
    })?;
    shop::Shop::parse(reply.as_str().unwrap_or("{}"))
}

/// One entry of the manifest, by name.
pub fn execute(entry: &str, params: &Value, run: &mut Run) -> Result<Value, String> {
    let shop = shop(run)?;
    match entry {
        "job-info" => sheet::job_info(params, &shop, run),
        "plan" => plan::plan(params, &shop, run),
        "assembly" => assembly::assembly(params, &shop, run),
        "axo" => axo::axo(params, &shop, run),
        "exploded" => exploded::exploded(params, &shop, run),
        "elevations" => elevations::elevations(params, &shop, run),
        "sections" => sections::sections(params, &shop, run),
        "reports" => reports::reports(params, &shop, run),
        "start" => start::start(params, &shop, run),
        "export-pdf" => release::export_pdf(params, &shop, run),
        "release-check" => release::release_check(params, &shop, run),
        other => Err(format!("no entry `{other}`")),
    }
}

#[cfg(target_arch = "wasm32")]
mod guest {
    wit_bindgen::generate!({ path: "wit", world: "shop-sheets" });

    use craft::plugin::types::{FieldFailure, PluginError};

    struct ShopSheets;

    fn invalid(reason: String) -> PluginError {
        PluginError::InvalidInput(FieldFailure { field: "params".into(), reason })
    }

    fn run(command: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
        if command == "_read_shop" {
            let path = args["path"].as_str().unwrap_or(crate::shop::FILE);
            let bytes = craft::plugin::files::read_file(crate::shop::GRANT, path).map_err(|e| format!("{e:?}"))?;
            let text = String::from_utf8(bytes).map_err(|_| format!("{path} is not UTF-8"))?;
            return Ok(serde_json::Value::String(text));
        }
        if command == "_has_shop" {
            let path = args["path"].as_str().ok_or("_has_shop: no path")?;
            return Ok(serde_json::Value::Bool(craft::plugin::files::read_file(crate::shop::GRANT, path).is_ok()));
        }
        if command == "_write_shop" {
            let path = args["path"].as_str().ok_or("_write_shop: no path")?;
            let text = args["text"].as_str().unwrap_or_default();
            craft::plugin::files::write_file(crate::shop::GRANT, path, text.as_bytes()).map_err(|e| format!("{e:?}"))?;
            return Ok(serde_json::Value::Null);
        }
        let reply = craft::plugin::commands::run(command, &args.to_string()).map_err(|e| match e {
            PluginError::CommandFailed(f) => format!("{}: {}", f.command, f.reason),
            other => format!("{command}: {other:?}"),
        })?;
        serde_json::from_str(&reply).map_err(|e| format!("{command}: bad reply: {e}"))
    }

    impl exports::craft::plugin::entry::Guest for ShopSheets {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let params = serde_json::from_str(&params).map_err(|e| invalid(e.to_string()))?;
            let result = crate::execute(&entry, &params, &mut run).map_err(invalid)?;
            Ok(result.to_string())
        }
    }

    export!(ShopSheets);
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    #[test]
    fn a_preview_reads_no_folder() {
        let mut seen = Vec::new();
        let mut preview = |cmd: &str, _: Value| -> Result<Value, String> {
            seen.push(cmd.to_string());
            match cmd {
                "plugin.preview" => Ok(json!({"preview": true})),
                other => Err(format!("{other} ran in a preview")),
            }
        };
        assert_eq!(crate::shop(&mut preview).unwrap().parties.len(), 2);
        assert_eq!(seen, ["plugin.preview"]);
        let mut run = |cmd: &str, _: Value| -> Result<Value, String> {
            match cmd {
                "plugin.preview" => Ok(json!({"preview": false})),
                _ => Ok(json!(r#"{"units": "mm"}"#)),
            }
        };
        assert_eq!(crate::shop(&mut run).unwrap().units, "mm");
        let mut broken = |cmd: &str, _: Value| -> Result<Value, String> {
            match cmd { "plugin.preview" => Ok(json!({"preview": false})), _ => Ok(json!("{ not json")) }
        };
        assert!(crate::shop(&mut broken).is_err());
    }
}
