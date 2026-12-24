/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:52.954173
+ Revised: 	2026/12/24 12:21:52.954173
*/

//! The tree is the approved skeleton: every crate sits in `crates/<layer>/<folder>`, is named
//! `selkar-backend-<folder>` (`selkar-backend-api-<folder>` under `api/`, `selkar-backend` for the app),
//! and depends only the allowed way: `model/` on `model/` and no web or database crate; `api/` on
//! `model/` and `api/shared`; `platform/` on `model/`; `app/` on everything.

use std::fs;
use std::path::{Path, PathBuf};

const LAYERS: [&str; 4] = ["app", "model", "api", "platform"];
/// Crates the rules of `model/` must never see.
const FRAMEWORKS: [&str; 3] = ["axum", "sqlx", "tokio"];

struct Crate {
    layer: String,
    folder: String,
    package: String,
    deps: Vec<String>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn crates() -> Vec<Crate> {
    let mut found = Vec::new();
    for layer in fs::read_dir(root().join("crates")).unwrap() {
        let layer = layer.unwrap().path();
        for folder in fs::read_dir(&layer).unwrap() {
            found.push(read(&layer, &folder.unwrap().path()));
        }
    }
    found
}

fn read(layer: &Path, folder: &Path) -> Crate {
    let text = fs::read_to_string(folder.join("Cargo.toml")).unwrap();
    let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
    let package = text
        .lines()
        .find_map(|line| line.strip_prefix("name = "))
        .unwrap()
        .trim_matches('"')
        .to_owned();
    Crate {
        layer: name(layer),
        folder: name(folder),
        package,
        deps: dependencies(&text),
    }
}

fn dependencies(manifest: &str) -> Vec<String> {
    let mut section = "";
    let mut names = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
        } else if section.contains("dependencies")
            && let Some((name, _)) = line.split_once(['=', '.'])
        {
            names.push(name.trim().to_owned());
        }
    }
    names
}

fn layer_of<'a>(all: &'a [Crate], package: &str) -> Option<&'a str> {
    all.iter()
        .find(|each| each.package == package)
        .map(|each| each.layer.as_str())
}

#[test]
fn boundaries_every_crate_sits_in_a_layer_under_its_name() {
    for each in crates() {
        assert!(LAYERS.contains(&each.layer.as_str()), "{} is in no layer", each.package);
        let expected = match each.layer.as_str() {
            "app" => each.folder.clone(),
            "api" => format!("selkar-backend-api-{}", each.folder),
            _ => format!("selkar-backend-{}", each.folder),
        };
        assert_eq!(each.package, expected);
    }
}

#[test]
fn boundaries_each_layer_depends_only_the_allowed_way() {
    let all = crates();
    for each in &all {
        for dep in &each.deps {
            let allowed = match (each.layer.as_str(), layer_of(&all, dep)) {
                ("app", _) | (_, None) => true,
                (_, Some("model")) => true,
                ("api", Some("api")) => dep == "selkar-backend-api-shared",
                _ => false,
            };
            assert!(allowed, "{} must not depend on {dep}", each.package);
        }
        if each.layer == "model" {
            let framework = each.deps.iter().find(|dep| FRAMEWORKS.contains(&dep.as_str()));
            assert!(framework.is_none(), "{} uses {framework:?}", each.package);
        }
    }
}
