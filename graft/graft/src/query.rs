use std::path::PathBuf;

use crate::args::Command;
use crate::args::QueryKind;
use crate::config::RuntimeConfig;
use crate::db::Database;
use crate::db::DbError;
use crate::db::InstallReason;
use crate::db::InstalledPackage;
use crate::graft::SemanticVersion;

pub fn handle_query(config: &RuntimeConfig) -> Result<(), String> {
    let query_kind = match &config.command {
        Command::Query(kind) => kind,
        _ => return Err("Called handle_query with non_query command.".to_string()),
    };

    let db = Database::open(config.root.as_path(), config.db_directory.as_path());

    match query_kind {
        QueryKind::ListAll => list_all(db),
        QueryKind::Info(pkg_name) => info(db, &pkg_name),
        QueryKind::Files(pkg_name) => files(db, &pkg_name),
        QueryKind::Owns(file_path) => owns(db, config, &file_path),
    }
}

fn list_all(db: Database) -> Result<(), String> {
    let pkgs = match db.list_all() {
        Err(db_err) => return Err(format!("{:?}", db_err)),
        Ok(pkgs) => pkgs,
    };

    let (explicit, dependencies): (Vec<_>, Vec<_>) = pkgs
        .into_iter()
        .partition(|pkg| pkg.reason == InstallReason::Explicit);

    println!("==================================");
    println!("    Pkgs installed with graft:    \n");
    for p in explicit {
        print_installed_pkg(&db, p);
    }
    println!("\n==================================");
    println!("    Deps installed with graft:    \n");
    for p in dependencies {
        print_installed_pkg(&db, p);
    }
    println!("\n==================================");
    Ok(())
}

fn info(db: Database, pkg_name: &String) -> Result<(), String> {
    match db.get(pkg_name) {
        Ok(pkg) => {
            print_installed_pkg(&db, pkg);
            Ok(())
        }
        Err(e) => Err(format!("Couldn't find package '{}': {}", pkg_name, e)),
    }
}

fn files(db: Database, pkg_name: &String) -> Result<(), String> {
    let files = match db.files(pkg_name) {
        Ok(files) => files,
        Err(e) => return Err(format!("Couldn't find package '{}': {}", pkg_name, e)),
    };
    println!("==================================");
    println!("{}:", pkg_name);
    for (i, f) in files.iter().enumerate() {
        let p_string = match f.path.clone().into_os_string().into_string() {
            Err(_) => {
                return Err(format!(
                    "Path {:?} couldn't be coerced to String.",
                    f.path
                ))
            }
            Ok(s) => s,
        };

        let prefix = if i + 1 < files.len() { "├─ " } else { "└─ " };
        let hash = f.sha256.as_deref().unwrap_or("-");

        println!("{}{} | hash: {}", prefix, p_string, hash);
    }
    println!("==================================");
    Ok(())
}

fn owns(db: Database, config: &RuntimeConfig, file_path: &PathBuf) -> Result<(), String> {
    let (pkg_name, _) = db
        .owns(config.root.join(file_path).as_path())
        .map_err(|_| format!("Couldn't find file path '{:?}'.", file_path))?
        .ok_or_else(|| format!("Path {:?} not associated with a graft package.", file_path))?;

    let pkg = db.get(&pkg_name).map_err(|_| {
        format!(
            "Package owning {:?} removed between discovery and searching for it.",
            file_path
        )
    })?;

    let p_string = match file_path.clone().into_os_string().into_string() {
        Err(_) => {
            return Err(format!(
                "Path {:?} couldn't be coerced to String.",
                file_path
            ));
        }
        Ok(s) => s,
    };
    println!("==================================");
    println!("Package owning {}:", p_string);
    print_installed_pkg(&db, pkg);
    println!("==================================");
    Ok(())
}

fn print_installed_pkg(db: &Database, p: InstalledPackage) {
    println!("{} v{}", p.name, p.version);
    if let Some(description) = p.description {
        println!("{}", description);
    }
    if let Some(website) = p.website {
        println!("Website: {}", website);
    }
    if let Some(license) = p.license {
        println!("License: {}", license);
    }
    for (i, d) in p.deps.iter().enumerate() {
        if i < p.deps.len() - 1 {
            print!("├─ ");
        } else {
            print!("└─ ");
        }
        let version = match db.get(&d.name) {
            Ok(package) => package.version,
            Err(_) => SemanticVersion::new(vec![usize::MAX, usize::MAX, usize::MAX]),
        };
        print!("{} v{}", d.name, version);
        if version == SemanticVersion::new(vec![usize::MAX, usize::MAX, usize::MAX]) {
            print!(" <- ERROR: DEPENDENCY NOT INSTALLED");
        }
        print!("\n");
    }
}
