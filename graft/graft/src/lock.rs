use std::io::{self, ErrorKind};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener};
use std::path::Path;

#[derive(Debug)]
pub struct RunLock {
    _listener: UnixListener,
}

impl RunLock {
    pub fn claim() -> Self {
        match Self::try_claim() {
            Ok(lock) => lock,
            Err(e) if e.kind() == ErrorKind::AddrInUse => {
                eprintln!("Another instance is already running.");
                std::process::exit(1);
            }
            Err(e) => {
                eprintln!("Could not acquire lock: {}", e);
                std::process::exit(1);
            }
        }
    }

    pub fn try_claim() -> io::Result<Self> {
        let name = "graft-lock";
        let addr = SocketAddr::from_abstract_name(name.as_bytes())?;
        let listener = UnixListener::bind_addr(&addr)?;
        Ok(RunLock { _listener: listener })
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_path(suffix: &str) -> PathBuf {
        PathBuf::from(format!("/tmp/graft-lock-test-{}-{}", std::process::id(), suffix))
    }

    #[test]
    fn second_claim_fails_until_first_dropped() {
        let first = RunLock::try_claim().expect("first claim should succeed");

        let err = RunLock::try_claim().expect_err("second claim should fail");
        assert_eq!(err.kind(), ErrorKind::AddrInUse);

        drop(first);
        RunLock::try_claim().expect("claim should succeed after drop");
    }

}
