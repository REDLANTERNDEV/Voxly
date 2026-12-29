//! Which crate may depend on which, read from `Cargo.lock`.
//!
//! The lock file lists every system's dependencies, optional ones and those of tests,
//! so nothing hides behind a target or a feature.

use std::collections::{BTreeMap, HashSet, VecDeque};

use toml::{Table, Value};

/// The one crate that may draw.
const APP: &str = "voxly-app";

struct Package {
    name: String,
    version: String,
    /// Has no source of its own, so it is one of this workspace's.
    ours: bool,
    needs: Vec<String>,
}

fn packages(lock: &str) -> Vec<Package> {
    let lock: Table = lock.parse().expect("Cargo.lock is not TOML");
    let text = |package: &Value, key: &str| package[key].as_str().unwrap().to_owned();
    lock["package"]
        .as_array()
        .unwrap()
        .iter()
        .map(|package| Package {
            name: text(package, "name"),
            version: text(package, "version"),
            ours: package.get("source").is_none(),
            needs: package
                .get("dependencies")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|need| need.as_str().unwrap().to_owned())
                .collect(),
        })
        .collect()
}

/// The shortest way from each crate of this workspace to one that is `forbidden`.
fn ways_to(lock: &str, forbidden: impl Fn(&str) -> bool) -> BTreeMap<String, String> {
    let all = packages(lock);
    // "name", or "name version" where the lock file holds more than one.
    let find = |need: &str| {
        let mut words = need.split(' ');
        let (name, version) = (words.next(), words.next());
        all.iter()
            .position(|package| {
                Some(package.name.as_str()) == name
                    && version.is_none_or(|version| package.version == version)
            })
            .unwrap_or_else(|| panic!("Cargo.lock does not list {need}"))
    };
    let mut ways = BTreeMap::new();
    for start in (0..all.len()).filter(|index| all[*index].ours) {
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([vec![start]]);
        while let Some(way) = queue.pop_front() {
            let here = *way.last().unwrap();
            if here != start && forbidden(&all[here].name) {
                let names: Vec<_> = way.iter().map(|index| all[*index].name.as_str()).collect();
                ways.insert(all[start].name.clone(), names.join(" -> "));
                break;
            }
            for next in all[here].needs.iter().map(|need| find(need)) {
                if seen.insert(next) {
                    queue.push_back([way.as_slice(), &[next]].concat());
                }
            }
        }
    }
    ways
}

fn is_gpui(name: &str) -> bool {
    name.starts_with("gpui")
}

fn ours() -> String {
    let lock = concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.lock");
    std::fs::read_to_string(lock).expect("Cargo.lock could not be read")
}

#[test]
fn only_the_app_depends_on_gpui() {
    let mut ways = ways_to(&ours(), is_gpui);
    assert!(
        ways.remove(APP).is_some(),
        "{APP} no longer reaches GPUI, so this check sees nothing"
    );
    assert!(
        ways.is_empty(),
        "Only {APP} may depend on GPUI (ADR-0049): {:?}",
        ways.values().collect::<Vec<_>>()
    );
}

#[test]
fn the_contract_depends_on_no_other_crate_of_ours() {
    let ways = ways_to(&ours(), |name| name.starts_with("voxly-"));
    assert_eq!(ways.get("voxly-contract"), None);
}

#[test]
fn a_crate_that_adds_gpui_is_named_with_the_way_there() {
    let lock = r#"
        [[package]]
        name = "voxly-client"
        version = "0.0.0"
        dependencies = ["voxly-media"]

        [[package]]
        name = "voxly-contract"
        version = "0.0.0"
        dependencies = ["widgets 1.0.0"]

        [[package]]
        name = "voxly-media"
        version = "0.0.0"
        dependencies = ["widgets 2.0.0"]

        [[package]]
        name = "voxly-platform"
        version = "0.0.0"
        dependencies = ["gpui_util"]

        [[package]]
        name = "widgets"
        version = "1.0.0"
        source = "registry"

        [[package]]
        name = "widgets"
        version = "2.0.0"
        source = "registry"
        dependencies = ["gpui"]

        [[package]]
        name = "gpui"
        version = "0.3.0"
        source = "registry"

        [[package]]
        name = "gpui_util"
        version = "0.3.0"
        source = "registry"
    "#;
    let ways = ways_to(lock, is_gpui);
    assert_eq!(
        ways.into_values().collect::<Vec<_>>(),
        [
            "voxly-client -> voxly-media -> widgets -> gpui",
            "voxly-media -> widgets -> gpui",
            "voxly-platform -> gpui_util",
        ]
    );
}
