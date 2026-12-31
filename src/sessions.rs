//! One private tmux server per application. Only fixed process arguments reach tmux.
use percent_encoding::{percent_decode_str, utf8_percent_encode, CONTROLS};
const ESCAPE: &percent_encoding::AsciiSet = &CONTROLS.add(b'%');
use crate::{
    agents::Role,
    diagnostics::record,
    orchestration::{self, AgentRuntime, Assignment},
};
use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{
        fs::DirBuilderExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};
pub const IDLE: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(3);
type Channel = BufReader<UnixStream>;

pub fn worker(tag: &str, path: &str) -> io::Result<()> {
    let role = Role::parse(tag).ok_or(io::ErrorKind::InvalidInput)?;
    use std::os::fd::AsFd;
    let socket = if path == "-" {
        UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?)
    } else {
        UnixStream::connect(path)?
    };
    serve(role, socket, IDLE)
}
fn serve(role: Role, socket: UnixStream, idle: Duration) -> io::Result<()> {
    let mut stream = BufReader::new(socket);
    println!(
        "Devxpert | {} | worker | pid {}",
        role.name(),
        std::process::id()
    );
    println!("[ready] Waiting for work");
    // On macOS reconfiguring a socket after the peer closed may yield EINVAL.
    stream.get_ref().set_read_timeout(Some(idle))?;
    loop {
        let mut line = String::new();
        let n = match stream.read_line(&mut line) {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                // Cooperative pause. No polling, timers or computation until a new request.
                println!("[paused] Waiting for the next request");
                stream.get_ref().set_read_timeout(None)?;
                let bytes = stream.read_line(&mut line)?;
                if bytes > 0 {
                    stream.get_ref().set_read_timeout(Some(idle))?;
                    println!("[resumed] Request received")
                }
                bytes
            }
            result => result?,
        };
        if n == 0 {
            return Ok(());
        }
        let Some((op, text)) = line.trim_end().split_once(' ') else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        if matches!(op, "codex" | "execute" | "review") {
            let Some((model_id, text)) = text.split_once(' ') else {
                return Err(io::ErrorKind::InvalidData.into());
            };
            use crate::codex::Model;
            let model = [Model::Luna, Model::Sol]
                .into_iter()
                .find(|m| m.id() == model_id)
                .ok_or(io::ErrorKind::InvalidData)?;
            let (epic, text) = if op == "codex" {
                (None, text)
            } else {
                let (root, input) = text.split_once(' ').ok_or(io::ErrorKind::InvalidData)?;
                (
                    Some(
                        root.parse::<u32>()
                            .map_err(|_| io::ErrorKind::InvalidData)?,
                    ),
                    input,
                )
            };
            let request = percent_decode_str(text)
                .decode_utf8()
                .map_err(|_| io::ErrorKind::InvalidData)?;
            println!("[codex] {} · {} · running", role.name(), model.id());
            let result = match epic {
                Some(root) => {
                    println!("[{op}] work/epic-{root}");
                    crate::codex::run_task(role, model, root, op == "review", &request)
                }
                None => crate::codex::run(role, model, &request),
            };
            match result {
                Ok(answer) => {
                    let visible: String = answer
                        .chars()
                        .filter(|c| !c.is_control() || *c == '\n')
                        .collect();
                    println!("[output] {visible}");
                    writeln!(
                        stream.get_mut(),
                        "ok {}",
                        utf8_percent_encode(&answer, ESCAPE)
                    )?;
                }
                Err(error) => {
                    println!("[error] {error}");
                    writeln!(stream.get_mut(), "!{error}")?
                }
            }
            println!("[ready] Waiting for work");
            continue;
        }
        let preview: String = text.chars().filter(|c| !c.is_control()).take(160).collect();
        if op == "status" {
            println!("[status] {preview}");
            println!("[ready] Waiting for work");
            writeln!(stream.get_mut(), "ok")?;
            continue;
        }
        println!("[request] {preview}");
        let reply = if op == "route" && role == Role::Lead {
            match orchestration::route(text) {
                Ok(roles) => roles.iter().map(|r| r.tag()).collect::<Vec<_>>().join(","),
                Err(e) => format!("!{e}"),
            }
        } else {
            let a = orchestration::answer(role, text);
            format!("{}\t{}", a.output, a.blocker.unwrap_or_default())
        };
        if op == "route" {
            if reply.starts_with('!') {
                println!("[error] Invalid mention")
            } else {
                println!("[delegated] {reply}")
            }
        } else if let Some((output, reason)) = reply.split_once('\t') {
            println!("[output] {output}");
            if !reason.is_empty() {
                println!("[blocked] {reason}")
            }
        }
        println!("[ready] Waiting for work");
        writeln!(stream.get_mut(), "{reply}")?;
    }
}

pub struct Sessions {
    startup_error: Option<String>,
    pub(crate) executable: PathBuf,
    channels: Vec<(Role, Channel)>,
}
impl Sessions {
    pub fn detect() -> Option<Self> {
        let executable = ["tmux", "/opt/homebrew/bin/tmux", "/usr/local/bin/tmux"]
            .into_iter()
            .find(|p| {
                Command::new(p)
                    .arg("-V")
                    .output()
                    .is_ok_and(|o| o.status.success())
            })?;
        Some(Self {
            executable: executable.into(),
            channels: vec![],
            startup_error: None,
        })
    }
    fn start(&self, role: Role) -> io::Result<Channel> {
        let pid = std::process::id();
        let dir = PathBuf::from(format!("/tmp/devxpert-{pid}-{}", role.tag()));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let path = dir.join("ipc");
        let result = (|| {
            let listener = UnixListener::bind(&path)?;
            listener.set_nonblocking(true)?;
            let output = Command::new(&self.executable)
                .args([
                    "-L",
                    &format!("devxpert-{pid}"),
                    "-f",
                    "/dev/null",
                    "new-session",
                    "-d",
                    "-s",
                    role.tag(),
                ])
                .arg("-c")
                .arg(std::env::current_dir()?)
                .arg(std::env::current_exe()?)
                .args(["--agent-worker", role.tag()])
                .arg(&path)
                .output()?;
            if !output.status.success() {
                return Err(io::Error::other(format!(
                    "tmux new-session {}: {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr).trim()
                )));
            }
            let start = Instant::now();
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // The listener is nonblocking. A reply can arrive after accept returns.
                        stream.set_nonblocking(false)?;
                        stream.set_read_timeout(Some(TIMEOUT))?;
                        stream.set_write_timeout(Some(TIMEOUT))?;
                        return Ok(BufReader::new(stream));
                    }
                    Err(e)
                        if e.kind() == io::ErrorKind::WouldBlock && start.elapsed() < TIMEOUT =>
                    {
                        std::thread::sleep(Duration::from_millis(15))
                    }
                    Err(e) => return Err(e),
                }
            }
        })();
        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(dir);
        result
    }
    fn call(&mut self, role: Role, op: &str, text: &str) -> Result<String, String> {
        let index = match self.channels.iter().position(|(r, _)| *r == role) {
            Some(i) => i,
            None => {
                record(&format!("tmux starting @{}", role.tag()));
                let channel = self.start(role).map_err(|e| {
                    let message = format!("tmux @{}: {e}", role.tag());
                    record(&message);
                    self.startup_error = Some(message.clone());
                    message
                })?;
                record(&format!("tmux connected @{}", role.tag()));
                self.channels.push((role, channel));
                self.channels.len() - 1
            }
        };
        let stream = &mut self.channels[index].1;
        let timeout = if matches!(op, "codex" | "execute" | "review") {
            crate::codex::LIMIT + Duration::from_secs(10)
        } else {
            TIMEOUT
        };
        let mut reply = String::new();
        let result = stream
            .get_ref()
            .set_read_timeout(Some(timeout))
            .and_then(|_| writeln!(stream.get_mut(), "{op} {}", text.replace(['\r', '\n'], " ")))
            .and_then(|_| stream.read_line(&mut reply));
        let failure = match result {
            Ok(_) if reply.ends_with('\n') => None,
            Ok(_) => Some("incomplete reply or closed socket".to_owned()),
            Err(e) => Some(e.to_string()),
        };
        if let Some(reason) = failure {
            self.channels.swap_remove(index);
            let message = format!("tmux @{} {op} failed: {reason}", role.tag());
            record(&message);
            self.startup_error = Some(message.clone());
            return Err(message);
        }
        reply.pop();
        if let Some(e) = reply.strip_prefix('!') {
            record(&format!("tmux @{} {op} failed", role.tag()));
            return Err(e.into());
        }
        record(&format!("tmux @{} {op} complete", role.tag()));
        Ok(reply)
    }
}
impl AgentRuntime for Sessions {
    fn prompt(
        &mut self,
        agent: Role,
        model: crate::codex::Model,
        request: &str,
    ) -> Result<String, String> {
        let reply = self.call(
            agent,
            "codex",
            &format!("{} {}", model.id(), utf8_percent_encode(request, ESCAPE)),
        )?;
        let data = reply
            .strip_prefix("ok ")
            .ok_or("Respuesta inválida del agente")?;
        percent_decode_str(data)
            .decode_utf8()
            .map(|s| s.into_owned())
            .map_err(|e| e.to_string())
    }
    fn execute_task(
        &mut self,
        agent: Role,
        model: crate::codex::Model,
        epic: u32,
        review: bool,
        request: &str,
    ) -> Result<String, String> {
        let reply = self.call(
            agent,
            if review { "review" } else { "execute" },
            &format!(
                "{} {epic} {}",
                model.id(),
                utf8_percent_encode(request, ESCAPE)
            ),
        )?;
        let data = reply
            .strip_prefix("ok ")
            .ok_or("Respuesta inválida del agente")?;
        percent_decode_str(data)
            .decode_utf8()
            .map(|s| s.into_owned())
            .map_err(|e| e.to_string())
    }
    fn startup_error(&self) -> Option<&str> {
        self.startup_error.as_deref()
    }
    fn status(&mut self, agent: Role, summary: &str) {
        // A failed notification must not discard the local backlog response.
        let preview: String = summary.chars().take(160).collect();
        let _ = self.call(agent, "status", &preview);
    }
    fn delegate(&mut self, request: &str) -> Result<Vec<Assignment>, String> {
        let tags = match self.call(Role::Lead, "route", request) {
            Err(_) if self.startup_error.is_some() => {
                return orchestration::Simulation.delegate(request)
            }
            result => result?,
        };
        tags.split(',')
            .map(|tag| {
                let agent = Role::parse(tag).ok_or("Invalid delegation")?;
                let reply = match self.call(agent, "work", request) {
                    Err(_) if self.startup_error.is_some() => {
                        return Ok(orchestration::answer(agent, request))
                    }
                    result => result?,
                };
                let (output, reason) = reply.split_once('\t').ok_or("Invalid worker reply")?;
                Ok(Assignment {
                    agent,
                    output: output.into(),
                    blocker: (!reason.is_empty()).then(|| reason.into()),
                })
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_server_preserves_request() {
        let mut runtime = Sessions {
            executable: "/usr/bin/false".into(),
            channels: vec![],
            startup_error: None,
        };
        let result = runtime.delegate("@infra Docker").unwrap();
        assert!(runtime.startup_error().is_some());
        assert_eq!(result[0].agent, Role::Infra);
    }
    #[test]
    fn disconnected_lead_preserves_request() {
        let (client, worker) = UnixStream::pair().unwrap();
        drop(worker);
        let mut sessions = Sessions {
            channels: vec![(Role::Lead, BufReader::new(client))],
            executable: "/usr/bin/false".into(),
            startup_error: None,
        };
        let result = sessions.delegate("@qa crítica").unwrap();
        assert!(sessions.startup_error().is_some());
        assert_eq!(result.len(), 1);
        assert!(result[0].blocker.is_some());
        assert!(sessions.channels.is_empty());
    }
    #[test]
    fn resume_after_idle() {
        let (mut client, server) = UnixStream::pair().unwrap();
        let thread = std::thread::spawn(move || serve(Role::Qa, server, Duration::from_millis(10)));
        client.set_read_timeout(Some(TIMEOUT)).unwrap();
        for _ in 0..2 {
            writeln!(client, "work @qa crítica").unwrap();
            let mut line = String::new();
            BufReader::new(&client).read_line(&mut line).unwrap();
            assert!(line.contains("QA flagged"));
            std::thread::sleep(Duration::from_millis(40));
        }
        drop(client);
        thread.join().unwrap().unwrap();
    }
}
