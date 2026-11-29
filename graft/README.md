# Graft - A Simple Package Manager for a Simple System

TODO:

TOP PRIORITIES (SECURITY & CORRECTNESS)
- [ ] actually do .graft.lock thing
- [ ] actually do something with gpg keys
- [ ] host environment variables all accesible in sandbox

FEATURES
- [ ] Implement sync, upgrades all packages not at their latest version.
- [ ] specify version numeber in install command
- [ ] add aditional information about the state of the package manager, source download status, etc.
- [ ] add $TARGET triple environment variable to builds set by configuration with CLI and toml config
- [ ] merge query, inspect, and avail commands into just one, with sub commands (since query already has sub commands).
- [ ] make .tar.gz and .tar.xz auto extract

- [ ] replace all the &Path function args with AsRef<Path> so that one can &PathBuf instead of PathBuf::as\_path()

DOCS
- [/] Remove local documentation, move to the MDBook.


