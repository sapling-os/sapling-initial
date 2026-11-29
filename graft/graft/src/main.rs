use crate::args::{Command, QueryKind};

mod args;
mod config;
mod lock;
mod ui;

mod graft;

mod db;
mod recover;

mod inspect;
mod query;

mod deps;
mod pkg_fetch;

mod build;
mod install;
mod remove;
mod journal;

unsafe extern "C" {
    fn geteuid() -> u32;
}
fn is_root() -> bool {
    unsafe { geteuid() == 0 }
}

fn main() {
    args::handle_completion_if_requested();
    let cli_config = match args::parse() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error parsing command line args: {}", e);
            std::process::exit(1);
        }
    };

    if !is_root() {
        eprintln!("Error: graft not running with root privileges.");
        std::process::exit(1);
    }

    let mut config = match config::load(cli_config) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error parsing config file: {}", e);
            std::process::exit(1);
        }
    };

    ui::init(config.verbose, config.quiet);

    let _lock = crate::lock::RunLock::claim(config.root.as_path());

    let db = db::Database::open(
        config.root.as_path(),
        config.db_directory.as_path(),
    );

    if let Err(e) = recover::recover_interrupted_installs(&db) {
        ui::error(format!("Recovery failed: {}", e));
        std::process::exit(1);
    }

    let result = match config.command {
        Command::Query(_) => query::handle_query(&config),
        Command::Build { .. } => build::handle_build_and_install_all_targets(&config, false, false),
        Command::Install { .. } => build::handle_build_and_install_all_targets(&config, true, true),
        Command::Remove { .. } => remove::handle_remove(&config),
        Command::Inspect { .. } => inspect::handle_inspect(&config),
        Command::Avail(_) => inspect::handle_avail(&config),
        _ => Err("Command not handled yet.".to_string()),
    };

    match result {
        Ok(()) => {}
        Err(msg) => {
            ui::error(msg);
            std::process::exit(1)
        }
    }
}
