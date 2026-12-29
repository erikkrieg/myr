#[cfg(unix)]
mod capture;
#[cfg(unix)]
mod guides;
#[cfg(unix)]
mod journeys;
#[cfg(unix)]
mod measure;
#[cfg(unix)]
mod privacy;
#[cfg(unix)]
mod terminal;

#[cfg(unix)]
fn main() -> anyhow::Result<()> {
    use anyhow::{Context, bail};
    use std::{env, path::PathBuf};

    let bin = env::current_exe()?
        .parent()
        .context("build directory")?
        .to_path_buf();
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("guides") => guides::run(&bin),
        Some("docs") => guides::snippets(&bin),
        Some("consumers") => guides::consumers(&bin),
        Some("privacy") => std::process::exit(privacy::run(args)),
        Some("measure") => measure::run(&bin.join("examples")),
        Some("bench-terminal") => measure::terminal(&bin.join("examples")),
        Some("terminal") => journeys::run(&bin, None, args.collect()),
        Some("capture") => {
            let folder =
                capture::folder(&PathBuf::from(args.next().context("capture directory")?))?;
            let mut cases: Vec<_> = args.collect();
            if cases.is_empty() {
                cases.push("docs".into());
            }
            journeys::run(&bin, Some(&folder), cases)
        }
        Some("demos") => {
            let dir =
                PathBuf::from(args.next().context("installed bin directory")?).canonicalize()?;
            journeys::demos(&dir)
        }
        _ => bail!(
            "usage: myr-checks docs | consumers | guides | measure | bench-terminal | terminal [CASE…] | capture DIR [CASE…] | demos BIN_DIR | privacy --repo DIR --ref NAME=OID --rules FILE --artifact DIR"
        ),
    }
}

#[cfg(not(unix))]
fn main() {
    eprintln!("The terminal checks require a Unix pseudo-terminal.");
    std::process::exit(2);
}
