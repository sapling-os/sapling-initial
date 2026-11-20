use crate::build::get_scion_file_path_from_name;
use crate::build::get_scion_file_from_name;
use crate::config::RuntimeConfig;
use crate::args::Command;
use crate::pkg_fetch::{NetworkVersionProvider, VersionProvider, resolve_package_version};
use crate::scion::{Dependency, ScionFile};



pub fn handle_inspect(config: &RuntimeConfig) -> Result<(), String> {
    let targets = match &config.command {
        Command::Inspect { targets } => targets,
        _ => return Err("Called handle_remove with non-remove command.".to_string()),
    };
    
    let mut vp = NetworkVersionProvider::new();
    println!("==================================\n");
    for (i, t) in targets.iter().enumerate() {
        let t_s_file = get_scion_file_from_name(config, t)?;
        print_file_to_inspect(config, t_s_file, &mut vp)?;
        print!("\n")
    }
    println!("==================================");

    Ok(())
}

fn print_file_to_inspect(config: &RuntimeConfig, file: ScionFile, vp: &mut dyn VersionProvider) -> Result<(), String> {
    let semver = resolve_package_version(&file.metadata.name, &file, vp)?;
    println!("{} v{}", file.metadata.name, semver);
    print_deps(config, &file.deps, vp)?;
    if file.make_deps.len() > 0 {
        println!("\nBuild Dependencies");
        print_deps(config, &file.make_deps, vp)?;
    }
    if file.bootstrap_deps.len() > 0 {
        println!("\nBootstrap Dependencies");
        print_deps(config, &file.make_deps, vp)?;
    }
    let path = get_scion_file_path_from_name(config, &file.metadata.name)?;
    println!("File located at {:?}", path);
    
        

    Ok(())
}

fn print_deps(config: &RuntimeConfig, deps: &Vec<Dependency>, vp: &mut dyn VersionProvider) -> Result<(), String> {
    for (i, d) in deps.iter().enumerate() {
        if i < deps.len() - 1 {
            print!("├─ ");
        }
        else {
            print!("└─ ");
        }
        let dep_file = get_scion_file_from_name(config, &d.name)?;
        let dep_semver = resolve_package_version(&d.name, &dep_file, vp)?;
        println!("{} v{}", d.name, dep_semver);
    }
    Ok(())
}


