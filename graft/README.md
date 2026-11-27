# Graft - A Simple Package Manager for a Simple System

TODO:

TOP PRIORITIES (SECURITY & CORRECTNESS)
- [ ] actually do .graft.lock thing
- [ ] actually do something with gpg keys
- [ ] validate package contents to avoid overwriting important directories, other packages 
- [ ] atomic install, rollback, db lock
- [ ] actually record file hashes
- [ ] Failures leave the system partially modified.
- [ ] host environment variables all accesible in sandbox

FEATURES
- [ ] Implement sync, upgrades all packages not at their latest version.
- [ ] specify version numeber in install command
- [ ] add aditional information about the state of the package manager, source download status, etc.
- [ ] add $TARGET tripple environment variable to builds set by configuration with CLI and toml config
- [ ] merge query, inspect, and avail commands into just one, with sub commands (since query already has sub commands).
- [ ] make .tar.gz and .tar.xz auto extract

DOCS
- [ ] Remove local documentation, move to the MDBook.


