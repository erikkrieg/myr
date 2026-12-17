//! Check and format `.myr` files or explain settings against an application catalog.

use myr_language::{catalog::Catalog, diagnostics, read};
use std::error::Error;
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
fn run() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    if command == "--version" {
        println!("myr-config {}", myr_language::identity::version());
        return Ok(());
    }
    if matches!(command.as_str(), "" | "--help") {
        println!(
            "myr-config check FILE [--catalog CATALOG]\nmyr-config format FILE [--check]\nmyr-config explain FILE --catalog CATALOG --screen SCREEN --pane PANE --setting /path/to/key\nmyr-config explain FILE --catalog CATALOG --app --setting /path/to/key"
        );
        return Ok(());
    }
    let path = args.next().ok_or("Expected a .myr file")?;
    if command == "format" {
        let check = match args.next().as_deref() {
            None => false,
            Some("--check") => true,
            Some(_) => {
                return Err("Expected --check or no option (formatted source to stdout)".into());
            }
        };
        if args.next().is_some() {
            return Err("Unexpected formatting argument".into());
        }
        let document = read(&path)?;
        let formatted = myr_language::format(&path, &document.text)?;
        if check {
            if formatted != document.text {
                return Err("File needs formatting".into());
            }
        } else {
            print!("{formatted}");
        }
        return Ok(());
    }
    let (mut catalog, mut screen, mut pane, mut setting) = (None, None, None, None);
    let mut application = false;
    while let Some(flag) = args.next() {
        if flag == "--app" {
            application = true;
            continue;
        }
        let value = args.next().ok_or("Expected option value")?;
        match flag.as_str() {
            "--catalog" => catalog = Some(Catalog::read(value)?),
            "--screen" => screen = Some(value),
            "--pane" => pane = Some(value),
            "--setting" => setting = Some(value),
            _ => return Err(format!("Unknown option {flag}").into()),
        }
    }
    if application && (command != "explain" || screen.is_some() || pane.is_some()) {
        return Err("--app is for explain and cannot be combined with --screen or --pane".into());
    }
    let document = read(&path)?;
    match command.as_str() {
        "check" => {
            for warning in diagnostics::warnings(&document, catalog.as_ref()) {
                eprintln!("{warning}");
            }
            let validation = match &catalog {
                Some(catalog) => catalog.resolve(&document).map(drop),
                None => diagnostics::validate_local(&document),
            };
            validation.map_err(|error| diagnostics::editable_error(&document, error))?;
            if let Some(catalog) = catalog {
                println!(
                    "Valid syntax and declared catalog constraints for {}",
                    catalog.application
                );
            } else {
                println!("Valid syntax and local checks (no application catalog supplied)");
            }
        }
        "explain" => {
            let catalog = catalog.ok_or("explain requires --catalog")?;
            let setting = setting.ok_or("explain requires --setting /path/to/key")?;
            let keys = setting
                .strip_prefix('/')
                .ok_or("Setting path must start with /")?
                .split('/')
                .map(|s| s.replace("~1", "/").replace("~0", "~"))
                .collect::<Vec<_>>();
            if application {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&catalog.explain_app(&document, &keys)?)?
                );
            } else {
                let explanation = catalog.explain(
                    &document,
                    &screen.ok_or("explain requires --screen or --app")?,
                    &pane.ok_or("explain requires --pane")?,
                    &keys,
                )?;
                println!("{}", serde_json::to_string_pretty(&explanation)?);
            }
        }
        _ => return Err(format!("Unknown command {command}").into()),
    }
    Ok(())
}
