//! Never pass chat text, task contents or worker responses here.
#[cfg(not(test))]
pub fn record(event: &str) {
    use std::{fs::OpenOptions, io::Write, os::unix::fs::OpenOptionsExt, time::SystemTime};
    let ts = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let line = format!(
        "{ts} pid={} {}",
        std::process::id(),
        event.replace(['\n', '\r'], " ")
    );
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open("devxpert.log")
    {
        let _ = writeln!(file, "{line}");
    } else {
        eprintln!("{line}")
    }
}
#[cfg(test)]
pub fn record(_: &str) {}
