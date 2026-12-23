//! The Herdr versions this koalaty matches, and the check of the core it
//! runs on. The Herdr app's layout document has no published format and
//! carries no version: the app's source is the format. Everything that
//! names a version takes it from here.

use anyhow::{Result, bail};
use serde_json::Value;

/// The Herdr app release whose layout document koalaty reads and writes.
pub const APP: &str = "0.1.21";
/// The newest commit of the app's source the document was compared with.
/// The document is the same from the first release up to it.
///
/// The app keeps the keys it does not read since v0.1.15. An older one
/// drops what koalaty keeps on a space (`koalaty`) when it writes.
pub const APP_CHECKED: &str = "11ca88f";
/// The herdr-core release koalaty is made for and tested with.
pub const CORE: &str = "0.1.23";
/// The newest commit of the core's source the protocol was compared with.
pub const CORE_CHECKED: &str = "0a7e36a";
/// The protocol generation koalaty speaks. The core's API only grows
/// within one generation, so a newer core of the same generation works.
pub const GENERATION: u64 = 1;

/// Every method koalaty calls. A core that lacks one is too old.
pub const METHODS: [&str; 15] = [
    "doc.get",
    "doc.set",
    "events.subscribe",
    "machine.add",
    "machine.connect",
    "machine.exec",
    "machine.list",
    "machine.rm",
    "terminal.attach",
    "terminal.get",
    "terminal.keep",
    "terminal.kill",
    "terminal.label",
    "terminal.list",
    "terminal.run",
];

/// What `--help` and the first lines of `--version` say about the versions.
pub fn matched() -> String {
    format!("Herdr app v{APP} and herdr-core {CORE}")
}

/// What `--version` prints after koalaty's own version.
pub fn version() -> String {
    format!(
        "matches {}\nprotocol generation {GENERATION}, compared with the app's source up to {APP_CHECKED} and the core's up to {CORE_CHECKED}",
        matched()
    )
}

/// What the core said about itself in `hello`, checked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checked {
    /// The core's version, as it gave it.
    pub version: String,
    /// Something the person should know. Koalaty works as usual.
    pub notice: Option<String>,
    /// Why koalaty writes no layout on this core. It still reads and shows them.
    pub read_only: Option<String>,
}

/// `major.minor.patch`, without what follows a `-` or `+`.
fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let plain = version.split(['-', '+']).next()?;
    let mut parts = plain.split('.').map(|part| part.parse::<u64>().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// Checks the result of the core's `hello`. An error for a core koalaty
/// cannot run on: another protocol generation, or one without a method
/// koalaty calls. A core of a series koalaty does not know is used read-only.
pub fn check(hello: &Value) -> Result<Checked> {
    let version = hello["version"].as_str().unwrap_or("").to_string();
    let named = if version.is_empty() { "this herdr-core".to_string() } else { format!("herdr-core {version}") };
    match hello["generation"].as_u64() {
        Some(GENERATION) => {}
        Some(other) => {
            bail!("{named} speaks protocol generation {other} and this koalaty speaks {GENERATION}. Update koalaty")
        }
        None => {
            bail!("{named} did not say which protocol generation it speaks. Koalaty needs herdr-core {CORE} or newer")
        }
    }
    if let Some(methods) = hello["methods"].as_array() {
        let missing: Vec<&str> =
            METHODS.iter().copied().filter(|method| !methods.iter().any(|known| known == method)).collect();
        if !missing.is_empty() {
            bail!(
                "{named} is too old for koalaty: it has no {}. Koalaty needs herdr-core {CORE} or newer (`hc update`)",
                missing.join(", ")
            );
        }
    }
    let mut checked =
        Checked { version: version.clone(), read_only: read_only(&named, &version), ..Checked::default() };
    if parse(&version).is_some_and(|found| found < parse(CORE).unwrap_or_default()) {
        checked.notice =
            Some(format!("{named} is older than {CORE}, which this koalaty is made for. Update it with `hc update`"));
    }
    Ok(checked)
}

/// Why koalaty writes no layout on a core of `version`: one of a newer
/// series than it knows, or with a version it cannot read. None for a core
/// it knows. `named` is what to call the core in the reason. This machine's
/// core says its version in `hello`, another machine's in `machine.list`.
pub fn read_only(named: &str, version: &str) -> Option<String> {
    let wanted = parse(CORE).unwrap_or_default();
    match parse(version) {
        None => Some(format!(
            "{named} has a version koalaty cannot read. Its layouts are read-only. This koalaty is made for herdr-core {CORE}"
        )),
        Some(found) if (found.0, found.1) > (wanted.0, wanted.1) => Some(format!(
            "{named} is newer than the {}.{} series this koalaty knows. Its layouts are read-only. Update koalaty",
            wanted.0, wanted.1
        )),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hello(version: &str) -> Value {
        json!({"generation": 1, "version": version, "methods": METHODS, "features": ["framed"], "framed": true})
    }

    #[test]
    fn the_matched_core_and_newer_ones_of_its_series_are_used_as_they_are() {
        for version in [CORE, "0.1.24", "0.1.99", "0.1.24-rc.1", "0.1.30+local"] {
            let checked = check(&hello(version)).unwrap();
            assert_eq!(checked, Checked { version: version.into(), notice: None, read_only: None }, "{version}");
        }
        // More methods than koalaty calls are no reason to say anything.
        let mut more = hello(CORE);
        more["methods"].as_array_mut().unwrap().push(json!("stream.open"));
        assert_eq!(check(&more).unwrap().notice, None);
    }

    #[test]
    fn an_older_core_is_named_and_an_unknown_series_is_read_only() {
        let older = check(&hello("0.1.22")).unwrap();
        assert!(older.read_only.is_none());
        assert!(older.notice.unwrap().contains("herdr-core 0.1.22 is older than 0.1.23"));
        for version in ["0.2.0", "1.0.0"] {
            let newer = check(&hello(version)).unwrap();
            assert!(newer.notice.is_none());
            assert!(newer.read_only.unwrap().contains("read-only"), "{version}");
        }
        for version in ["", "nightly", "0.1", "0.1.2.3"] {
            assert!(check(&hello(version)).unwrap().read_only.is_some(), "{version:?}");
        }
    }

    #[test]
    fn a_core_koalaty_cannot_run_on_is_refused_with_the_reason() {
        let mut other = hello(CORE);
        other["generation"] = json!(2);
        let why = check(&other).unwrap_err().to_string();
        assert!(why.contains("generation 2") && why.contains("Update koalaty"), "{why}");
        assert!(check(&json!({"version": "0.0.9"})).is_err());
        let mut old = hello("0.1.3");
        old["methods"] = json!(["doc.get", "terminal.run", "terminal.list"]);
        let why = check(&old).unwrap_err().to_string();
        assert!(
            why.contains("herdr-core 0.1.3 is too old") && why.contains("doc.set") && !why.contains("doc.get,"),
            "{why}"
        );
    }

    /// The list above is what the code calls: a method added to a call and
    /// not to the list would go unchecked.
    #[test]
    fn every_method_the_code_calls_is_checked() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut called = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            // Tests call methods only a made-up core has. They are the modules at the end of a file.
            let tests =
                ["#[cfg(test)]\nmod ", "#[cfg(test)]\npub mod "].iter().filter_map(|start| source.find(start)).min();
            let source = &source[..tests.unwrap_or(source.len())];
            for (at, _) in source.match_indices("call(\"") {
                let rest = &source[at + 6..];
                called.insert(rest[..rest.find('"').unwrap()].to_string());
            }
        }
        let listed: std::collections::BTreeSet<String> = METHODS.iter().map(|method| method.to_string()).collect();
        assert_eq!(called, listed);
    }

    #[test]
    fn versions_parse() {
        assert_eq!(parse(APP), Some((0, 1, 21)));
        assert_eq!(matched(), "Herdr app v0.1.21 and herdr-core 0.1.23");
        assert_eq!(version().lines().next(), Some("matches Herdr app v0.1.21 and herdr-core 0.1.23"));
        assert!(version().contains(APP_CHECKED) && version().contains(CORE_CHECKED));
    }
}
