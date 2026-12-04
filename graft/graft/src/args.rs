use std::env;
use std::path::Path;
use std::path::PathBuf;
use std::process;

#[derive(Debug)]
pub struct Config {
    pub force: bool,
    pub no_deps: bool,
    pub update: bool,
    pub command: Command,
    pub root: Option<PathBuf>,
    pub graft_directory: Option<PathBuf>,
    pub verbose: bool,
    pub quiet: bool,
    pub env_passthrough: Vec<String>
}

#[derive(Debug)]
pub enum Command {
    Sync {
        syncfile: PathBuf,
    },
    /// Fetch and build .graft files; don't install
    Build {
        targets: Vec<String>,
    },
    /// Build (if needed) and install packages
    Install {
        targets: Vec<String>,
    },
    /// Uninstall packages from `root`
    Remove {
        targets: Vec<String>,
    },
    /// Inspect local package database
    Query(QueryKind),
    /// Inspect contents of the graft file asociated with a package name.
    Inspect {
        targets: Vec<String>,
    },
    /// Lists availible uninstalled graft files. Optional substring to substring search on.
    Avail(Option<String>),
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
        Some(name) => name,
    };

    let mut root = None;
    let mut force = false;
    let mut no_deps = false;
    let mut query_flag: Option<&'static str> = None;
    let mut sub_command: Option<String> = None;
    let mut targets: Vec<String> = Vec::new();
    let mut graft_directory: Option<PathBuf> = None;
    let mut verbose: bool = false;
    let mut quiet: bool = false;
    let mut update: bool = false;
    let mut end_of_flags = false;
    let mut env_passthrough: Vec<String> = Vec::new();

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
            "-u" | "--update" => {
                update = true;
            }
            "-q" | "--quiet" => quiet = true,
            "-f" | "--force" => force = true,
            "--no-deps" => no_deps = true,
            "--env-passthrough" => {
                let val = args
                    .next()
                    .ok_or_else(|| format!("Flag '{}' requires a variable name", arg))?;
                env_passthrough.push(val);
            }
            _ if arg.starts_with("--env-passthrough=") => {
                let val = &arg["--env-passthrough=".len()..];
                if val.is_empty() {
                    return Err(
                        "Flag '--env-passthrough=' requires a non-empty variable name".into()
                    );
                }
                env_passthrough.push(val.to_string());
            }
            "--graft-directory" | "-gd" => {
                let val = args
                    .next()
                    .ok_or_else(|| format!("Flag '{}' requires a directory path", arg))?;
                graft_directory = Some(PathBuf::from(val));
            }
            _ if arg.starts_with("--graft-directory=") => {
                let val = &arg["--graft-directory=".len()..];
                if val.is_empty() {
                    return Err("Flag '--graft-directory=' requires a non-empty path".into());
                }
                graft_directory = Some(PathBuf::from(val));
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
                return Err(format!(
                    "Unknown option: '{}'\nRun 'graft --help' for usage.",
                    arg
                ));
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

    let sub = sub_command
        .ok_or_else(|| "No command specified. Run 'graft --help' for usage.".to_string())?;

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
            if targets.len() > 1 {
                return Err(format!(
                    "Provide the `sync` command with no more than one path."
                ));
            }
            let sync_path = PathBuf::from(targets[0].clone());
            Command::Sync {
                syncfile: sync_path,
            }
        }
        "avail" | "a" => {
            let string_opt = if targets.len() > 1 {
                return Err(format!(
                    "Provide the `avail` command with at most one name to search for."
                ));
            } else if targets.len() == 1 {
                Some(targets[0].clone())
            } else {
                None
            };
            Command::Avail(string_opt)
        }
        _ => {
            return Err(format!(
                "Unknown command: '{}'\nRun 'graft --help' for usage.",
                sub
            ));
        }
    };

    Ok(Config {
        root,
        force,
        no_deps,
        update,
        command,
        graft_directory,
        verbose,
        quiet,
        env_passthrough
    })
}

fn require_targets(targets: &[String], cmd: &str) -> Result<(), String> {
    if targets.is_empty() {
        Err(format!(
            "'graft {}' requires at least one package name or .graft path",
            cmd
        ))
    } else {
        Ok(())
    }
}

fn parse_query(flag: Option<&'static str>, mut targets: Vec<String>) -> Result<Command, String> {
    match (flag, targets.len()) {
        (None, 0) => Ok(Command::Query(QueryKind::ListAll)),
        (None, 1) => Ok(Command::Query(QueryKind::Info(targets.remove(0)))),
        (Some("files"), 1) => Ok(Command::Query(QueryKind::Files(targets.remove(0)))),
        (Some("owns"), 1) => Ok(Command::Query(QueryKind::Owns(PathBuf::from(
            targets.remove(0),
        )))),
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
                "    {0} b ./custom/custom_package.graft\n",
                "    {0} build --no-deps ffmpeg\n\n",
                "    {0} install git tmux curl\n",
                "    {0} i -f mesa\n",
                "    {0} install -sd /var/cache/graft --no-deps htop\n\n",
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
    build,   b    Build .graft recipes without installing
    install, i    Build and install packages
    remove,  r    Remove installed packages
    query,   q    Query installed packages (default: list all)
    avail,   a    List information about uninstalled pacakges for which graft files exist.
    inspect, in   List information about a graft file.


QUERY OPTIONS:
    -l, --files <PKG>     List files owned by <PKG>
    -o, --owns <PATH>     Find which package owns <PATH>

GLOBAL OPTIONS:
    -r,  --root <DIR>            Operate on an alternate root (default: /)
    -f,  --force                 Overwrite conflicting files, ignore reverse deps, and allow installation without bubblewrap
    -gd, --graft-directory       Look for graft files in set directory. Defaults to location in /etc/graft.toml
    -q,  --quiet                 Suppress build command stdout and stderr
         --no-deps               Skip dependency resolution
         --env-passthrough <VAR> Pass host env var VAR into package builds (repeatable)
    -h,  --help                  Print help information
    -he, --help-examples         Print help information with examples.
         --completions <shell>   Echo the shell script for the requisite shell to provide graft tab complete.
    -V,  --version               Print version information

{}
    ",
    program_name,
    program_name,
    examples
    );
}

pub fn handle_completion_if_requested() {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("--completions") => {
            let shell = args.next().unwrap_or_default();
            print_shell_script(&shell);
            process::exit(0);
        }
        Some("--complete") => {
            let words: Vec<String> = args.collect();
            run_completion(&words);
            process::exit(0);
        }
        _ => {}
    }
}

fn run_completion(words: &[String]) {
    let (completed_words, current) = match words.split_last() {
        Some((last, rest)) => (rest, last.as_str()),
        None => (&[][..], ""),
    };

    let mut root: Option<PathBuf> = None;
    let mut graft_directory: Option<PathBuf> = None;
    let mut query_owns = false;
    let mut sub_command: Option<&str> = None;
    let mut expect_value = false;

    for arg in completed_words {
        if expect_value {
            expect_value = false;
            continue;
        }
        match arg.as_str() {
            "--env-passthrough" => expect_value = true,
            "-gd" | "--graft-directory" => expect_value = true,
            _ if arg.starts_with("--graft-directory=") => {
                graft_directory = Some(PathBuf::from(&arg["--graft-directory=".len()..]));
            }
            "-r" | "--root" => expect_value = true,
            _ if arg.starts_with("--root=") => {
                root = Some(PathBuf::from(&arg["--root=".len()..]));
            }
            "-o" | "--owns" => query_owns = true,
            _ if arg.starts_with('-') => {}
            _ if sub_command.is_none() => sub_command = Some(arg.as_str()),
            _ => {}
        }
    }

    if let Some(prev) = completed_words.last() {
        match prev.as_str() {
            "-gd" | "--graft-directory" | "-r" | "--root" => {
                println!("__DIR__");
                return;
            }
            "--env-passthrough" => return,
            _ => {}
        }
    }
    for pair in completed_words.windows(2) {
        match pair[0].as_str() {
            "-gd" | "--graft-directory" => graft_directory = Some(PathBuf::from(&pair[1])),
            "-r" | "--root" => root = Some(PathBuf::from(&pair[1])),
            _ => {}
        }
    }

    if current.starts_with('-') {
        let flags = [
            "--root",
            "--force",
            "--graft-directory",
            "--no-deps",
            "--verbose",
            "--quiet",
            "--files",
            "--owns",
            "--help",
            "--version",
            "-r",
            "-f",
            "-gd",
            "-v",
            "-q",
            "-l",
            "-o",
            "-h",
            "-V",
        ];
        for flag in flags {
            if flag.starts_with(current) {
                println!("{flag}");
            }
        }
        return;
    }

    let Some(sub) = sub_command else {
        let commands = [
            "sync", "build", "install", "remove", "query", "avail", "inspect",
        ];
        for cmd in commands {
            if cmd.starts_with(current) {
                println!("{cmd}");
            }
        }
        return;
    };

    match sub {
        "build" | "b" | "install" | "i" | "inspect" | "in" => {
            let graft_dir = graft_directory
                .as_deref()
                .unwrap_or_else(|| Path::new("/var/cache/graft/"));

            if let Ok(pkgs) = crate::inspect::get_file_stems(graft_dir, ".graft") {
                for pkg in pkgs {
                    if pkg.starts_with(current) {
                        println!("{pkg}");
                    }
                }
            }
        }
        "remove" | "r" | "query" | "q" => {
            if query_owns {
                println!("__FILE__");
                return;
            }
            let root_path = root.as_deref().unwrap_or_else(|| Path::new("/"));
            let db_path = Path::new("/var/cache/graft/db");
            let db = crate::db::Database::open(root_path, db_path);
            if let Ok(installed) = db.list_all() {
                for pkg in installed {
                    if pkg.name.starts_with(current) {
                        println!("{}", pkg.name);
                    }
                }
            }
        }
        "sync" | "s" => println!("__FILE__"),
        _ => {}
    }
}

fn print_shell_script(shell: &str) {
    let script = match shell {
        "bash" => include_str!("../completions/graft.bash"),
        "zsh" => include_str!("../completions/graft.zsh"),
        "fish" => include_str!("../completions/graft.fish"),
        _ => {
            eprintln!("Unsupported shell '{}'. Supported: bash, zsh, fish", shell);
            process::exit(1);
        }
    };
    print!("{script}");
}
