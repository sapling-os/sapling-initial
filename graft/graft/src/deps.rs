use std::collections::{BTreeMap, BTreeSet, VecDeque};
use crate::build::get_graft_file_from_name;
use crate::config::RuntimeConfig;
use crate::db::Database;
use crate::graft::{Dependency, GraftFile, PackageVersion, SemanticVersion, Source};
use crate::pkg_fetch::{VersionProvider, resolve_available_version};
use crate::lockfile::Lockfile;

pub type BuildLayers = Vec<Vec<Dependency>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    Before,
    After,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct MappingKey {
    parent: Option<String>,
    real: String,
    bootstrap: String,
}

struct Mapping {
    key: MappingKey,
    real: String,
    bootstrap: Dependency,
}

struct Node {
    recipe: GraftFile,
    constraint: PackageVersion,
    phase: Phase,
    expanded_phase: Option<Phase>,
    installed: Option<SemanticVersion>,
    selected: Option<SemanticVersion>,
    needed: bool,
}

#[derive(Default)]
struct Graph {
    nodes: BTreeMap<String, Node>,
    edges: BTreeMap<String, BTreeSet<String>>,
    roots: BTreeSet<String>,
    triggers: BTreeMap<Option<String>, BTreeSet<String>>,
    mappings: Vec<Mapping>,
}

struct Visit {
    dep: Dependency,
    phase: Phase,
    parent: Option<String>,
    root: bool,
    edge: bool,
    mapped_real: bool,
}

pub fn resolve(
    config: &RuntimeConfig,
    target: &GraftFile,
    db: &Database,
    lock: &mut Lockfile,
    update: bool,
    versions: &mut dyn VersionProvider,
) -> Result<(BuildLayers, BuildLayers), String> {
    let mut active: BTreeSet<MappingKey> = BTreeSet::new();

    let (graph, build_set) = loop {
        let mut graph = discover(config, target, &active)?;
        resolve_versions(&mut graph, db, lock, update, versions)?;
        let build_set = compute_build_set(&graph);

        let mut changed = false;

        for mapping in &graph.mappings {
            if active.contains(&mapping.key) {
                continue;
            }

            let parent_needed = match &mapping.key.parent {
                Some(parent) => graph
                    .nodes
                    .get(parent)
                    .map(|node| node.needed)
                    .unwrap_or(false),
                None => true,
            };

            let real = graph
                .nodes
                .get(&mapping.real)
                .ok_or_else(|| format!("missing dependency '{}'", mapping.real))?;

            if parent_needed && real.needed && real.phase == Phase::After {
                active.insert(mapping.key.clone());
                changed = true;
            }
        }

        if !changed {
            break (graph, build_set);
        }
    };

    let before = make_layers(&graph, Phase::Before, &build_set)?;
    let after = make_layers(&graph, Phase::After, &build_set)?;

    Ok((before, after))
}

fn discover(
    config: &RuntimeConfig,
    target: &GraftFile,
    active: &BTreeSet<MappingKey>,
) -> Result<Graph, String> {
    let mut graph = Graph::default();
    let mut queue = VecDeque::new();

    enqueue_recipe_deps(&mut graph, &mut queue, active, target, None, Phase::Before)?;

    while let Some(visit) = queue.pop_front() {
        let name = visit.dep.name.clone();

        if !graph.nodes.contains_key(&name) {
            let recipe = get_graft_file_from_name(config, &name)?;
            let constraint = recipe.metadata.version.clone();

            graph.nodes.insert(
                name.clone(),
                Node {
                    recipe,
                    constraint,
                    phase: visit.phase,
                    expanded_phase: None,
                    installed: None,
                    selected: None,
                    needed: false,
                },
            );
        }

        let should_expand = {
            let node = graph.nodes.get_mut(&name).unwrap();

            node.constraint = std::mem::replace(&mut node.constraint, PackageVersion::Any)
                .merge(visit.dep.version.clone())
                .map_err(|_| format!("conflicting version constraints for '{}'", name))?;

            if visit.phase < node.phase {
                node.phase = visit.phase;
            }

            let should_expand = node
                .expanded_phase
                .map(|expanded| node.phase < expanded)
                .unwrap_or(true);

            if should_expand {
                node.expanded_phase = Some(node.phase);
            }

            should_expand
        };

        if visit.root {
            graph.roots.insert(name.clone());
        }

        if visit.edge {
            if let Some(parent) = &visit.parent {
                graph
                    .edges
                    .entry(parent.clone())
                    .or_default()
                    .insert(name.clone());
            }
        }

        if visit.mapped_real {
            graph
                .triggers
                .entry(visit.parent.clone())
                .or_default()
                .insert(name.clone());
        }

        if !should_expand {
            continue;
        }

        let (recipe, phase) = {
            let node = graph.nodes.get(&name).unwrap();
            (node.recipe.clone(), node.phase)
        };

        enqueue_recipe_deps(&mut graph, &mut queue, active, &recipe, Some(name), phase)?;
    }

    Ok(graph)
}

fn enqueue_recipe_deps(
    graph: &mut Graph,
    queue: &mut VecDeque<Visit>,
    active: &BTreeSet<MappingKey>,
    recipe: &GraftFile,
    parent: Option<String>,
    phase: Phase,
) -> Result<(), String> {
    for dep in recipe.deps.iter().chain(recipe.make_deps.iter()) {
        let mapping = recipe
            .bootstrap_deps
            .iter()
            .find(|(target, _)| target.name == dep.name);

        if let Some((target_key, bootstrap)) = mapping {
            let mut real = dep.clone();

            real.version = real
                .version
                .merge(target_key.version.clone())
                .map_err(|_| {
                    format!(
                        "conflicting version constraints for dependency '{}'",
                        dep.name
                    )
                })?;

            let key = MappingKey {
                parent: parent.clone(),
                real: real.name.clone(),
                bootstrap: bootstrap.name.clone(),
            };

            if !graph.mappings.iter().any(|mapping| mapping.key == key) {
                graph.mappings.push(Mapping {
                    key: key.clone(),
                    real: real.name.clone(),
                    bootstrap: bootstrap.clone(),
                });
            }

            queue.push_back(Visit {
                dep: real,
                phase: Phase::After,
                parent: parent.clone(),
                root: parent.is_none(),
                edge: false,
                mapped_real: true,
            });

            if active.contains(&key) {
                queue.push_back(Visit {
                    dep: bootstrap.clone(),
                    phase: Phase::Before,
                    parent: parent.clone(),
                    root: parent.is_none(),
                    edge: parent.is_some(),
                    mapped_real: false,
                });
            }
        } else {
            queue.push_back(Visit {
                dep: dep.clone(),
                phase,
                parent: parent.clone(),
                root: parent.is_none(),
                edge: parent.is_some(),
                mapped_real: false,
            });
        }
    }

    Ok(())
}

fn resolve_versions(
    graph: &mut Graph,
    db: &Database,
    lock: &mut Lockfile,
    update: bool,
    versions: &mut dyn VersionProvider,
) -> Result<(), String> {
    for (name, node) in graph.nodes.iter_mut() {
        let installed = if db.is_installed(name) {
            Some(
                db.get(name)
                    .map_err(|e| format!("failed to read installed package '{}': {}", name, e))?
                    .version,
            )
        } else {
            None
        };

        let chosen = if !update {
            if let Some(locked) = lock.package(name) {
                if !node.constraint.contains(&locked.version) {
                    return Err(format!(
                        "locked version {} of '{}' no longer satisfies {:?}; run `graft --update` to re-resolve",
                        locked.version, name, node.constraint
                    ));
                }
                locked.version.clone()
            } else if let Some(version) = installed
                .as_ref()
                .filter(|version| node.constraint.contains(version))
            {
                version.clone()
            } else {
                resolve_available_version(name, &node.recipe.sources, &node.constraint, versions)?
            }
        } else {
            resolve_available_version(name, &node.recipe.sources, &node.constraint, versions)?
        };

        node.needed = installed.as_ref() != Some(&chosen);
        node.installed = installed;
        node.selected = Some(chosen.clone());

        lock.set_version(name, chosen);
    }

    Ok(())
}

fn exact_version(version: &PackageVersion) -> Option<SemanticVersion> {
    match version {
        PackageVersion::Exact(version) => Some(version.clone()),
        PackageVersion::Auto(inner) => exact_version(inner),
        _ => None,
    }
}

fn compute_build_set(graph: &Graph) -> BTreeSet<String> {
    let mut build = BTreeSet::new();
    let mut stack: Vec<String> = graph.roots.iter().cloned().collect();

    if let Some(reals) = graph.triggers.get(&None) {
        stack.extend(reals.iter().cloned());
    }

    while let Some(name) = stack.pop() {
        let Some(node) = graph.nodes.get(&name) else {
            continue;
        };

        if !node.needed || !build.insert(name.clone()) {
            continue;
        }

        if let Some(children) = graph.edges.get(&name) {
            for child in children {
                if graph
                    .nodes
                    .get(child)
                    .map(|child| child.needed)
                    .unwrap_or(false)
                {
                    stack.push(child.clone());
                }
            }
        }

        if let Some(reals) = graph.triggers.get(&Some(name.clone())) {
            for real in reals {
                if graph
                    .nodes
                    .get(real)
                    .map(|real| real.needed)
                    .unwrap_or(false)
                {
                    stack.push(real.clone());
                }
            }
        }
    }

    build
}

fn make_layers(
    graph: &Graph,
    phase: Phase,
    build_set: &BTreeSet<String>,
) -> Result<BuildLayers, String> {
    let members: BTreeSet<String> = build_set
        .iter()
        .filter(|name| {
            graph
                .nodes
                .get(*name)
                .map(|node| node.phase == phase)
                .unwrap_or(false)
        })
        .cloned()
        .collect();

    let mut indegree: BTreeMap<String, usize> =
        members.iter().map(|name| (name.clone(), 0)).collect();
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for parent in &members {
        if let Some(children) = graph.edges.get(parent) {
            for child in children {
                if members.contains(child) {
                    *indegree.get_mut(parent).unwrap() += 1;
                    dependents
                        .entry(child.clone())
                        .or_default()
                        .push(parent.clone());
                }
            }
        }
    }

    let mut ready: BTreeSet<String> = indegree
        .iter()
        .filter(|(_, degree)| **degree == 0)
        .map(|(name, _)| name.clone())
        .collect();

    let mut layers = Vec::new();
    let mut built = 0;

    while !ready.is_empty() {
        let layer: Vec<String> = ready.iter().cloned().collect();
        let mut next = BTreeSet::new();

        for name in &layer {
            built += 1;

            if let Some(parents) = dependents.get(name) {
                for parent in parents {
                    let degree = indegree.get_mut(parent).unwrap();
                    *degree -= 1;

                    if *degree == 0 {
                        next.insert(parent.clone());
                    }
                }
            }
        }

        layers.push(
            layer
                .into_iter()
                .map(|name| {
                    let version = graph.nodes[&name]
                        .selected
                        .clone()
                        .expect("versions are resolved before layering");
                    Dependency {
                        name,
                        version: PackageVersion::Exact(version),
                    }
                })
                .collect(),
        );

        ready = next;
    }

    if built != members.len() {
        let cycle: Vec<String> = members
            .iter()
            .filter(|name| indegree.get(*name).copied().unwrap_or(0) > 0)
            .cloned()
            .collect();
        return Err(format!(
            "dependency cycle in {:?} phase involving {:?}",
            phase, cycle
        ));
    }

    Ok(layers)
}
