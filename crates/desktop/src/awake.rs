//! Keeps the computer from falling asleep while a theorycraft run goes (a long one is left
//! overnight). Windows asks the system directly for the run's thread; macOS and Linux run a small
//! helper (`caffeinate`, `systemd-inhibit`) for as long as the guard lives. Where none of that works
//! nothing happens, and the run carries on once the computer wakes. Only idle sleep is held off:
//! closing a laptop lid or choosing Sleep still sleeps.

use std::process::{Child, Command, Stdio};

/// Hold one while the run goes; dropping it lets the computer sleep again.
pub struct KeepAwake {
    child: Option<Child>,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn SetThreadExecutionState(flags: u32) -> u32;
}
#[cfg(windows)]
const ES_CONTINUOUS: u32 = 0x8000_0000;
#[cfg(windows)]
const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

/// The helper and its arguments: it runs `cat`, which waits on a pipe only we hold, so the helper
/// ends when the guard drops or the app closes (even if it crashes).
fn helper() -> Option<(&'static str, Vec<&'static str>)> {
    if cfg!(target_os = "macos") {
        Some(("caffeinate", vec!["-i", "cat"]))
    } else if cfg!(all(unix, not(target_os = "macos"))) {
        Some((
            "systemd-inhibit",
            vec!["--what=idle:sleep", "--who=Riftbound", "--why=Theorycraft run", "--mode=block", "cat"],
        ))
    } else {
        None
    }
}

impl KeepAwake {
    /// Call on the thread doing the work (Windows ties the request to that thread).
    pub fn new() -> KeepAwake {
        // tests start runs all the time: leave the machine alone
        if cfg!(test) || std::env::var_os("RB_NO_KEEP_AWAKE").is_some() {
            return KeepAwake { child: None };
        }
        #[cfg(windows)]
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        }
        match helper() {
            Some((cmd, args)) => KeepAwake::with(cmd, &args),
            None => KeepAwake { child: None },
        }
    }
    fn with(cmd: &str, args: &[&str]) -> KeepAwake {
        KeepAwake {
            child: Command::new(cmd)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok(),
        }
    }
    /// Whether anything is holding sleep off (a helper is running, or this is Windows).
    #[allow(dead_code)]
    pub fn active(&mut self) -> bool {
        cfg!(windows) || self.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS);
        }
        if let Some(mut c) = self.child.take() {
            // closing the pipe ends `cat`, and with it the helper; give it a moment, then make sure
            drop(c.stdin.take());
            for _ in 0..20 {
                if matches!(c.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_helper_ends_with_the_guard() {
        assert!(KeepAwake::new().child.is_none(), "tests never hold sleep off");
        if !cfg!(unix) {
            return;
        }
        let mut g = KeepAwake::with("cat", &[]);
        assert!(g.active(), "the helper runs while the guard lives");
        let pid = g.child.as_ref().unwrap().id();
        let t = std::time::Instant::now();
        drop(g);
        assert!(t.elapsed().as_millis() < 400, "dropping is quick: {:?}", t.elapsed());
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists(), "the helper is gone");
    }
}
