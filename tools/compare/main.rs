//! Prints what `tj` detects in each verification file, for `compare.ts`.

use std::{env, error::Error, path::Path};

use tj::{config::Config, language::Language, parallel, verify};

fn main() -> Result<(), Box<dyn Error>> {
    let config = env::args().nth(1).ok_or("pass the path of a config file")?;
    let config = Config::load(Some(Path::new(&config)))?;
    let basedir = env::current_dir()?;

    let files = verify::find_files(&config, Path::new("."))?;
    let results = parallel::map(&files, parallel::default_jobs(), |path| {
        let attributes = Language::detect(&config, path).and_then(|language| {
            let targets = language.targets(path, &basedir)?;
            Ok(targets.first().map(|target| target.attributes.clone()))
        });
        let result = match attributes {
            Err(_) => serde_json::json!("error"),
            Ok(None) => serde_json::json!("ignored"),
            Ok(Some(a)) => serde_json::json!([a.get("PROBLEM"), a.get("ERROR")]),
        };
        let path = path.strip_prefix(".").unwrap_or(path);
        (path.display().to_string(), result)
    });
    println!("{}", serde_json::to_string(&results)?);
    Ok(())
}
