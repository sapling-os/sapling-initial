use std::io::{self, ErrorKind};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener};
use std::path::Path;

#[derive(Debug)]
pub struct RunLock {
    _listener: UnixListener,
}

impl RunLock {
    pub fn claim(root: &Path) -> Self {
        match Self::try_claim(root) {
            Ok(lock) => lock,
            Err(e) if e.kind() == ErrorKind::AddrInUse => {
                eprintln!("Another instance is already running for this root.");
                std::process::exit(1);
            }
            Err(e) => {
                eprintln!("Could not acquire lock: {}", e);
                std::process::exit(1);
            }
        }
    }

    pub fn try_claim(root: &Path) -> io::Result<Self> {
        let name = lock_name(root);
        let addr = SocketAddr::from_abstract_name(name.as_bytes())?;
        let listener = UnixListener::bind_addr(&addr)?;
        Ok(RunLock {
            _listener: listener,
        })
    }
}

fn lock_name(root: &Path) -> String {
    let canonical = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    format!(
        "graft-lock-{:016x}",
        fnv1a(canonical.as_os_str().as_encoded_bytes())
    )
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;

    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }

    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn test_root(suffix: &str) -> PathBuf {
        let path = PathBuf::from(format!(
            "/tmp/graft-lock-test-{}-{}",
            std::process::id(),
            suffix
        ));

        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn same_root_contends() {
        let root = test_root("same");

        let first = RunLock::try_claim(root.as_path()).expect("first claim should succeed");
        let err = RunLock::try_claim(root.as_path()).expect_err("second claim should fail");
        assert_eq!(err.kind(), ErrorKind::AddrInUse);

        drop(first);
        RunLock::try_claim(root.as_path()).expect("claim should succeed after drop");

        let _ = fs::remove_dir_all(root.as_path());
    }

    #[test]
    fn different_roots_do_not_contend() {
        let a = test_root("a");
        let b = test_root("b");

        let _first = RunLock::try_claim(a.as_path()).expect("root a should lock");
        let _second = RunLock::try_claim(b.as_path()).expect("root b should lock independently");

        let _ = fs::remove_dir_all(&a);
        let _ = fs::remove_dir_all(&b);
    }
}
