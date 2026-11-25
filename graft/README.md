# Graft - A Simple Package Manager for a Simple System

TODO:

TOP PRIORITIES (SECURITY & CORRECTNESS)
- [ ] package manager runtime lock so only one instance can be running at a time
- [ ] actually do .graft.lock thing
- [ ] actually do something with gpg keys
- [ ] validate package names to avoid overwriting important directories, etc
- [ ] exit with non-zero error code when failure occurs.
- [ ] install.rs silently overwrites other package's files without removing them from the database or noting conflict
- [X] symlink handling during installation
- [ ] atomic install, rollback, db lock
- [ ] actually record file hashes
- [ ] Config is loaded from CWD-relative 
- [ ] Failures leave the system partially modified.
- [ ] host environment variables all accesible in sandbox

FEATURES
- [X] Add `avail` command to list defined packages that aren't currently installed
- [ ] Implement sync, upgrades all packages not at their latest version.
- [ ] specify version numeber in install command
- [ ] add aditional information about the state of the package manager, source download status, etc.
- [X] supress non-error output of build commands unless verbose option enabled
- [X] add tab complete for available packages to CLI.
- [ ] add $TARGET tripple environment variable to builds set by configuration with CLI and toml config

OTHER
- [ ] Fix documentation examples assuming sources auto-extract
