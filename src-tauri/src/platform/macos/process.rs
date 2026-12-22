//! Ends the engines together with Riplet, also when Riplet crashes.
use std::process::{Child, Command, Stdio};

/// macOS does not end a child with its parent. This small helper waits at a pipe. The pipe
/// closes as soon as Riplet is gone, however that happened, and then the helper ends the engine.
pub struct ProcessTree(Child);

impl ProcessTree {
    pub fn attach(child: &Child) -> Result<Self, String> {
        Command::new("/bin/sh")
            .args(["-c", "read -r _; kill -9 \"$1\"", "riplet-engine-guard"])
            .arg(child.id().to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(Self)
            .map_err(|_| "Could not supervise the local model process.".into())
    }
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        // The engine has ended by now. Its number may already belong to another program, so
        // the helper has to go before its pipe closes.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn sleeper() -> Child {
        Command::new("/bin/sleep").arg("30").spawn().unwrap()
    }

    #[test]
    fn an_engine_ends_when_riplet_is_gone_but_not_before() {
        let mut child = sleeper();
        let mut tree = ProcessTree::attach(&child).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(child.try_wait().unwrap().is_none());
        // What happens to the pipe when Riplet crashes.
        drop(tree.0.stdin.take());
        assert!(!child.wait().unwrap().success());
    }

    #[test]
    fn letting_go_of_an_engine_does_not_end_it() {
        let mut child = sleeper();
        drop(ProcessTree::attach(&child).unwrap());
        std::thread::sleep(Duration::from_millis(200));
        assert!(child.try_wait().unwrap().is_none());
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
