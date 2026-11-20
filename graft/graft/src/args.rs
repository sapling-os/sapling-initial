use core::option::Option;
use std::env;
use std::path::PathBuf;
use std::process;

#[derive(Debug)]
pub struct Config {
    pub force: bool,
    pub no_deps: bool,
    pub command: Command,
    pub root: Option<PathBuf>,
    pub scion_directory: Option<PathBuf>,
    pub verbose: bool
}

#[derive(Debug)]
pub enum Command {
    Sync { syncfile: PathBuf },
    /// Fetch and build .scion files; don't install
    Build { targets: Vec<String> },
    /// Build (if needed) and install packages
    Install { targets: Vec<String> },
    /// Uninstall packages from `root`
    Remove { targets: Vec<String> },
    /// Inspect local package database
    Query(QueryKind),
    /// Inspect contents of the scion file asociated with a package name.
    Inspect{ targets: Vec<String> },
}

#[derive(Debug)]
pub enum QueryKind {
    ListAll,
    Info(String),
    Files(String),
    Owns(PathBuf),
}

pub fn parse() -> Result<Config, String> {
    let mut args = env::args();
    let program_name = match args.next() {
        None => "graft".to_string(),
        Some(name) => name
    };

    let mut root = None;
    let mut force = false;
    let mut no_deps = false;
    let mut query_flag: Option<&'static str> = None;
    let mut sub_command: Option<String> = None;
    let mut targets: Vec<String> = Vec::new();
    let mut scion_directory: Option<PathBuf> = None; 
    let mut verbose: bool = false;
    let mut end_of_flags = false;

    while let Some(arg) = args.next() {
        if end_of_flags {
            targets.push(arg);
            continue;
        }

        match arg.as_str() {
            "--" => end_of_flags = true,
            "-h" | "--help" => {
                print_help(program_name, false);
                process::exit(0);
            }
            "-he" | "--help-examples" => {
                print_help(program_name, true);
                process::exit(0);
            }
            "-V" | "--version" => {
                println!("graft {}", env!("CARGO_PKG_VERSION"));
                process::exit(0);
            }
            "-v" | "--verbose" => {
                verbose = true;
            }
            "-f" | "--force" => force = true,
            "--no-deps" => no_deps = true,
            "--scion-directory" | "-sd" => {
                let val = args
                    .next()
                    .ok_or_else(|| format!("Flag '{}' requires a directory path", arg))?;
                scion_directory = Some(PathBuf::from(val));
            }
            _ if arg.starts_with("--scion-directory=") => {
                let val = &arg["--scion-directory=".len()..];
                if val.is_empty() {
                    return Err("Flag '--scion-directory=' requires a non-empty path".into());
                }
                scion_directory = Some(PathBuf::from(val));
            }
            "-r" | "--root" => {
                let val = args
                    .next()
                    .ok_or_else(|| format!("Flag '{}' requires a directory path", arg))?;
                root = Some(PathBuf::from(val));
            }
            _ if arg.starts_with("--root=") => {
                let val = &arg["--root=".len()..];
                if val.is_empty() {
                    return Err("Flag '--root=' requires a non-empty path".into());
                }
                root = Some(PathBuf::from(val));
            }
            // Query-specific sub-flags
            "-l" | "--files" => query_flag = Some("files"),
            "-o" | "--owns" => query_flag = Some("owns"),
            _ if arg.starts_with('-') => {
                return Err(format!("Unknown option: '{}'\nRun 'graft --help' for usage.", arg));
            }
            _ => {
                if sub_command.is_none() {
                    sub_command = Some(arg);
                } else {
                    targets.push(arg);
                }
            }
        }
    }

    let sub = sub_command.ok_or_else(|| "No command specified. Run 'graft --help' for usage.".to_string())?;

    let command = match sub.as_str() {
        "build" | "b" => {
            require_targets(&targets, "build")?;
            Command::Build { targets }
        }
        "install" | "i" => {
            require_targets(&targets, "install")?;
            Command::Install { targets }
        }
        "remove" | "r" => {
            require_targets(&targets, "remove")?;
            Command::Remove { targets }
        }
        "inspect" | "in" => {
            require_targets(&targets, "inspect")?;
            Command::Inspect { targets }
        }
        "query" | "q" => parse_query(query_flag, targets)?,
        "sync" | "s" => {
            if targets.len() != 1 {return Err(format!("Provide the `sync` command with exactly one path."))}
            let sync_path = PathBuf::from(targets[0].clone());
            Command::Sync { syncfile: sync_path }
        }
        _ => return Err(format!("Unknown command: '{}'\nRun 'graft --help' for usage.", sub)),
    };

    Ok(Config {
        root,
        force,
        no_deps,
        command,
        scion_directory,
        verbose
    })
}

fn require_targets(targets: &[String], cmd: &str) -> Result<(), String> {
    if targets.is_empty() {
        Err(format!("'graft {}' requires at least one package name or .scion path", cmd))
    } else {
        Ok(())
    }
}

fn parse_query(flag: Option<&'static str>, mut targets: Vec<String>) -> Result<Command, String> {
    match (flag, targets.len()) {
        (None, 0) => Ok(Command::Query(QueryKind::ListAll)),
        (None, 1) => Ok(Command::Query(QueryKind::Info(targets.remove(0)))),
        (Some("files"), 1) => Ok(Command::Query(QueryKind::Files(targets.remove(0)))),
        (Some("owns"), 1) => Ok(Command::Query(QueryKind::Owns(PathBuf::from(targets.remove(0))))),
        (Some(f), 0) => Err(format!("'graft query --{}' requires an argument", f)),
        _ => Err("Invalid arguments for 'graft query'. Run 'graft --help' for usage.".into()),
    }
}


pub fn print_help(program_name: String, examples: bool) {
    let examples = if examples {
        format!(
            concat!(
                "EXAMPLES:\n",
                "    {0} build neovim\n",
                "    {0} b ./custom/custom_package.scion\n",
                "    {0} build --no-deps ffmpeg\n\n",
                "    {0} install git tmux curl\n",
                "    {0} i -f mesa\n",
                "    {0} install -sd /var/cache/scions --no-deps htop\n\n",
                "    {0} remove neovim tmux\n",
                "    {0} r --force openssl\n\n",
                "    {0} query\n",
                "    {0} q neovim\n",
                "    {0} query --files neovim\n",
                "    {0} q query --owns /usr/bin/nvim"
            ),
            program_name
        )
    } else {
        String::new()
    };

    println!(
        "\
{} - a source-based package manager

USAGE:
    {} [OPTIONS] <COMMAND> [TARGETS...]

COMMANDS:
    sync,    s    Sync system packages to the latest discoverable versions that meets all criteria.
    build,   b    Build .scion recipes without installing
    install, i    Build and install packages
    remove,  r    Remove installed packages
    query,   q    Query installed packages (default: list all)


QUERY OPTIONS:
    -l, --files <PKG>     List files owned by <PKG>
    -o, --owns <PATH>     Find which package owns <PATH>

GLOBAL OPTIONS:
    -r,  --root <DIR>       Operate on an alternate root (default: /)
    -f,  --force            Overwrite conflicting files, ignore reverse deps, and allow installation without bubblewrap
    -sd, --scion-directory  Look for scion files in set directory. Defaults to location in /etc/graft.toml
         --no-deps          Skip dependency resolution
    -h,  --help             Print help information
    -he, --help-examples    Print help information with examples.
    -V,  --version          Print version information

{}
    ",
    program_name,
    program_name,
    examples
    );
}


