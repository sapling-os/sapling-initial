use std::collections::HashSet;

use crate::args::Command;
use crate::config::RuntimeConfig;
use crate::db::Database;

pub fn handle_remove(config: &RuntimeConfig) -> Result<(), String> {
    let targets = match &config.command {
        Command::Remove { targets } => targets,
        _ => return Err("Called handle_remove with non-remove command.".to_string()),
    };

    let db = Database::open(config.root.as_path(), config.db_directory.as_path());

    let removing: HashSet<String> = targets.iter().cloned().collect();

    for target in targets {
        if !db.is_installed(target) {
            return Err(format!("Package '{}' is not installed.", target));
        }

        if !config.force {
            let blockers: Vec<String> = db
                .reverse_deps(target)
                .map_err(|e| {
                    format!(
                        "Couldn't check reverse dependencies for '{}': {}",
                        target, e
                    )
                })?
                .into_iter()
                .filter(|dependent| !removing.contains(dependent))
                .collect();

            if !blockers.is_empty() {
                return Err(format!(
                    "Cannot remove '{}': required by {}. Use --force to override.",
                    target,
                    blockers.join(", ")
                ));
            }
        }
    }

    for target in targets {
        db.uninstall(target)
            .map_err(|e| format!("Couldn't remove '{}': {}", target, e))?;
        println!("Removed {}.", target);
    }

    let orphans = db
        .orphaned_dependencies()
        .map_err(|e| format!("Couldn't find orphaned dependencies: {}", e))?;

    for orphan in orphans {
        db.uninstall(&orphan)
            .map_err(|e| format!("Couldn't remove orphaned dependency '{}': {}", orphan, e))?;
        println!("Removed orphaned dependency {}.", orphan);
    }

    Ok(())
}
