//! Read-only snapshots. Watching a pane never sends input to its worker.
use crate::agents::Role;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

const REFRESH: Duration = Duration::from_secs(1);
fn server() -> String {
    format!("devxpert-{}", std::process::id())
}
pub fn attach(role: Role) -> String {
    format!("tmux -L {} attach-session -r -t {}", server(), role.tag())
}
fn capture(binary: PathBuf, role: Role) -> Result<String, String> {
    let out = Command::new(binary)
        .args([
            "-L",
            &server(),
            "capture-pane",
            "-p",
            "-J",
            "-S",
            "-200",
            "-t",
            &format!("{}:", role.tag()),
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
}
type Snapshot = Result<String, String>;
#[derive(Default)]
pub struct Monitor {
    pub executable: Option<PathBuf>,
    pub snapshot: Option<Snapshot>,
    selected: Option<Role>,
    pending: Option<(Role, thread::JoinHandle<Snapshot>)>,
    refreshed: Option<Instant>,
    launcher: Option<PathBuf>,
    pub launch_error: Option<String>,
}
impl Monitor {
    pub fn update(&mut self, role: Role, ctx: &egui::Context) {
        if self.selected != Some(role) {
            self.selected = Some(role);
            self.snapshot = None;
            self.refreshed = None;
            self.launch_error = None;
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, job)| job.is_finished())
        {
            let (target, job) = self.pending.take().unwrap();
            let result = job
                .join()
                .unwrap_or_else(|_| Err("Could not read pane".into()));
            if role == target {
                self.snapshot = Some(result);
                self.refreshed = Some(Instant::now())
            }
        }
        if self.pending.is_none() && self.refreshed.is_none_or(|at| at.elapsed() >= REFRESH) {
            if let Some(binary) = self.executable.clone() {
                let repaint = ctx.clone();
                self.pending = Some((
                    role,
                    thread::spawn(move || {
                        let result = capture(binary, role);
                        repaint.request_repaint();
                        result
                    }),
                ));
            }
        }
        ctx.request_repaint_after(if self.pending.is_some() {
            Duration::from_millis(100)
        } else {
            REFRESH
        });
    }
    pub fn open(&mut self, role: Role) {
        self.launch_error = self.open_terminal(role).err().map(|e| e.to_string());
    }
    fn open_terminal(&mut self, role: Role) -> io::Result<()> {
        // Terminal opens .command files. Only the process ID and a fixed role tag
        // enter this launcher. No chat or pane text is ever interpreted by a shell.
        let dir = std::env::temp_dir().join(format!("{}-terminal", server()));
        if self.launcher.is_none() {
            fs::DirBuilder::new().mode(0o700).create(&dir)?;
            self.launcher = Some(dir.clone());
        }
        let path = dir.join(format!("{}.command", role.tag()));
        if !path.exists() {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o700)
                .open(&path)?;
            writeln!(
                f,
                "#!/bin/sh\nPATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH\nexec {}",
                attach(role)
            )?;
        }
        let result = Command::new("/usr/bin/open")
            .args(["-a", "Terminal"])
            .arg(path)
            .output()?;
        if result.status.success() {
            Ok(())
        } else {
            Err(io::Error::other(String::from_utf8_lossy(&result.stderr)))
        }
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        if let Some(dir) = &self.launcher {
            for role in Role::ALL {
                let _ = fs::remove_file(dir.join(format!("{}.command", role.tag())));
            }
            let _ = fs::remove_dir(dir);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switched_role_discards_previous_output() {
        let mut monitor = Monitor::default();
        monitor.update(Role::Backend, &egui::Context::default());
        monitor.snapshot = Some(Ok("old".into()));
        monitor.update(Role::Qa, &egui::Context::default());
        assert!(monitor.snapshot.is_none());
        assert_eq!(
            attach(Role::Qa),
            format!(
                "tmux -L devxpert-{} attach-session -r -t qa",
                std::process::id()
            )
        );
    }
}
