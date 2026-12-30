use std::path::{Path, PathBuf};

use overworld_core::model::Provider;

/// Where any provider may be named, besides the paths that have its name.
const REGISTRY: [&str; 2] = ["core/src/model.rs", "agent/src/providers/"];

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn a_provider_is_only_named_in_its_own_folder() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    sources(crates, &mut files);
    assert!(files.len() > 100, "only {} files found", files.len());

    let names = Provider::ALL.iter().map(|provider| provider.name().to_lowercase());
    let names: Vec<_> = names.chain(["anthropic".into()]).collect();
    let mut wrong = Vec::new();
    for file in files {
        let path = file.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/");
        if REGISTRY.iter().any(|allowed| path.starts_with(allowed)) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap().to_lowercase();
        for (number, line) in text.lines().enumerate() {
            if names.iter().any(|name| line.contains(name) && !path.contains(name)) {
                wrong.push(format!("{path}:{}: {}", number + 1, line.trim()));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
