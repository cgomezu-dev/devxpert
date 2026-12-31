use std::{
    io::{BufRead, BufReader, Write},
    os::fd::OwnedFd,
    os::unix::net::UnixStream,
    process::Command,
    time::Duration,
};
#[test]
fn real_workers() {
    for (tag, request, expected) in [
        ("lead", "route @qa @infra @qa API", "qa,infra"),
        ("backend", "work @backend $HOME", "API contract"),
        ("infra", "work @infra", "No resources changed"),
        ("qa", "work @qa crítica", "QA flagged"),
    ] {
        let (mut stream, worker) = UnixStream::pair().unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_devxpert"))
            .args(["--agent-worker", tag, "-"])
            .stdin(OwnedFd::from(worker))
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        writeln!(stream, "{request}").unwrap();
        let mut reply = String::new();
        BufReader::new(&stream).read_line(&mut reply).unwrap();
        assert!(reply.contains(expected), "{reply}");
        drop(stream);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let pane = String::from_utf8(output.stdout).unwrap();
        assert!(pane.contains(expected));
        assert!(pane.contains("[request]"));
        assert!(pane.contains("[ready]"));
        if tag == "qa" {
            assert!(pane.contains("[blocked]"))
        }
    }
}

#[test]
fn status_does_not_run_work() {
    let (mut stream, worker) = UnixStream::pair().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_devxpert"))
        .args(["--agent-worker", "backend", "-"])
        .stdin(OwnedFd::from(worker))
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    writeln!(stream, "status #105 · 0% · Pendiente").unwrap();
    let mut ack = String::new();
    BufReader::new(&stream).read_line(&mut ack).unwrap();
    assert_eq!(ack, "ok\n");
    drop(stream);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let pane = String::from_utf8(output.stdout).unwrap();
    assert!(pane.contains("[status] #105 · 0% · Pendiente"));
    assert!(!pane.contains("[output]") && !pane.contains("[delegated]"));
}

#[test]
fn codex_worker_passes_model_and_prompt_without_shell_interpolation() {
    use std::fs;
    use std::os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::UnixStream,
    };
    let dir = std::env::temp_dir().join(format!("devxpert-cli-test-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let stub = dir.join("codex");
    fs::write(
        &stub,
        r#"#!/bin/sh
[ "$1" = "exec" ] && [ "$2" = "--model" ] && [ "$3" = "gpt-6-luna" ] || exit 2
input=$(/bin/cat)
case "$input" in
  *"Backend Expert"*'literal $HOME'*) printf 'Respuesta\nsegunda línea\n';;
  *) exit 3;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o700)).unwrap();
    let (mut client, server) = UnixStream::pair().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_devxpert"))
        .args(["--agent-worker", "backend", "-"])
        .env("PATH", &dir)
        .stdin(OwnedFd::from(server))
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    writeln!(client, "codex gpt-6-luna literal $HOME").unwrap();
    let mut line = String::new();
    BufReader::new(&client).read_line(&mut line).unwrap();
    drop(client);
    let out = child.wait_with_output().unwrap();
    fs::remove_file(stub).unwrap();
    fs::remove_dir(dir).unwrap();
    assert!(out.status.success());
    assert_eq!(
        percent_encoding::percent_decode_str(&line)
            .decode_utf8()
            .unwrap(),
        "ok Respuesta\nsegunda línea\n"
    );
}

#[test]
fn execution_and_review_can_write_the_repository() {
    use std::{
        fs,
        os::unix::fs::{DirBuilderExt, PermissionsExt},
    };
    let dir = std::env::temp_dir().join(format!("devxpert-permissions-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let stub = dir.join("codex");
    fs::write(
        &stub,
        r#"#!/bin/sh
case "$PWD" in *devxpert-permissions-*) ;; *) exit 7;; esac
input=$(/bin/cat)
case " $* " in
 *" --sandbox workspace-write "*)
 case "$input" in
 *"Backend Expert"*) printf 'fn main() {}' > main.rs; printf 'Implementado';;
 *"QA & Security"*) [ -f main.rs ] || exit 3; printf 'APROBADO';;
 *"Team Lead"*) printf 'Implementado';;
 *) exit 2;;
 esac;;
 *" --sandbox workspace-write "*) printf 'APROBADO';;
 *) exit 4;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o700)).unwrap();
    for (role, op, expected) in [
        ("backend", "execute", "ok Implementado"),
        ("qa", "review", "ok APROBADO"),
        ("lead", "execute", "ok Implementado"),
    ] {
        let (mut client, server) = UnixStream::pair().unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_devxpert"))
            .args(["--agent-worker", role, "-"])
            .current_dir(&dir)
            .env("PATH", &dir)
            .stdin(OwnedFd::from(server))
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        writeln!(client, "{op} gpt-6-luna 105 tarea #110").unwrap();
        let mut line = String::new();
        BufReader::new(&client).read_line(&mut line).unwrap();
        drop(client);
        assert!(child.wait_with_output().unwrap().status.success());
        assert!(line.starts_with(expected), "{line}");
    }
    assert!(dir.join("main.rs").exists());
    fs::remove_file(dir.join("main.rs")).unwrap();
    fs::remove_file(stub).unwrap();
    fs::remove_dir(dir).unwrap();
}
