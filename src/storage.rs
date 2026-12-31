const ESCAPE: &percent_encoding::AsciiSet = &CONTROLS.add(b'%');
use crate::{agents::Role, models::*};
use percent_encoding::{percent_decode_str, utf8_percent_encode, CONTROLS};
use std::{fs, io, path::Path};

pub const FILE: &str = "devxpert-backlog.tsv";
fn encode(tasks: &[Task], archived: &[Task], epic: Option<u32>) -> String {
    let mut out = format!(
        "devxpert-v3\t{}\t{}\n",
        tasks.len(),
        epic.map(|id| id.to_string()).unwrap_or_default()
    );
    for t in tasks.iter().chain(archived) {
        let row = [
            t.id.to_string(),
            t.title.clone(),
            t.description.clone(),
            t.agent.name().into(),
            t.status.label().into(),
            t.progress.to_string(),
            t.output.clone(),
            t.blocked_reason.clone().unwrap_or_default(),
            t.parent.map(|id| id.to_string()).unwrap_or_default(),
        ];
        out.push_str(
            &row.iter()
                .map(|s| utf8_percent_encode(s, ESCAPE).to_string())
                .collect::<Vec<_>>()
                .join("\t"),
        );
        out.push('\n');
    }
    out
}
pub type Backlog = (Vec<Task>, Vec<Task>, Option<u32>);
fn decode(data: &str) -> Option<Backlog> {
    let mut lines = data.lines();
    let header = lines.next()?;
    let parts: Vec<_> = header.split('\t').collect();
    let (active, epic) = match parts.as_slice() {
        ["devxpert-v1"] => (None, None),
        ["devxpert-v2", count] => (Some(count.parse::<usize>().ok()?), None),
        ["devxpert-v3", count, focus] => (
            Some(count.parse::<usize>().ok()?),
            if focus.is_empty() {
                None
            } else {
                Some(focus.parse().ok()?)
            },
        ),
        _ => return None,
    };
    let mut tasks = vec![];
    let mut ids = std::collections::HashSet::new();
    for line in lines {
        let mut fields = line
            .split('\t')
            .map(|s| {
                percent_decode_str(s)
                    .decode_utf8()
                    .ok()
                    .map(|s| s.into_owned())
            })
            .collect::<Option<Vec<_>>>()?;
        let parent = if parts[0] == "devxpert-v3" {
            let raw = fields.pop()?;
            if raw.is_empty() {
                None
            } else {
                Some(raw.parse().ok()?)
            }
        } else {
            None
        };
        let [id, title, description, role, state, progress, output, reason]: [String; 8] =
            fields.try_into().ok()?;
        let agent = [Role::Lead, Role::Backend, Role::Infra, Role::Qa]
            .into_iter()
            .find(|a| a.name() == role)?;
        use TaskStatus::*;
        let status = [Backlog, InProgress, Blocked, Done]
            .into_iter()
            .find(|s| s.label() == state)?;
        let id = id.parse().ok()?;
        let progress = progress.parse().ok()?;
        if !ids.insert(id)
            || id >= u32::MAX - 4
            || progress > 100
            || (status == Done) != (progress == 100)
            || (status == Blocked) == reason.trim().is_empty()
        {
            return None;
        }
        tasks.push(Task {
            parent,
            id,
            title,
            description,
            agent,
            status,
            progress,
            output,
            blocked_reason: (status == Blocked).then_some(reason),
        });
    }
    let count = active.unwrap_or(tasks.len());
    if count > tasks.len() {
        return None;
    }
    let archived = tasks.split_off(count);
    let roots: std::collections::HashSet<_> = tasks
        .iter()
        .filter(|t| t.parent.is_none())
        .map(|t| t.id)
        .collect();
    if tasks
        .iter()
        .filter_map(|t| t.parent)
        .chain(epic)
        .any(|id| !roots.contains(&id))
    {
        return None;
    }
    if archived.iter().filter_map(|t| t.parent).any(|id| {
        !roots.contains(&id) && !archived.iter().any(|t| t.parent.is_none() && t.id == id)
    }) {
        return None;
    }
    Some((tasks, archived, epic))
}
pub fn load() -> io::Result<Option<Backlog>> {
    match fs::read_to_string(FILE) {
        Ok(data) => decode(&data)
            .map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Invalid backlog")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
pub fn save(tasks: &[Task], archived: &[Task], epic: Option<u32>) -> io::Result<()> {
    let tmp = Path::new(FILE).with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, encode(tasks, archived, epic))?;
    fs::rename(tmp, FILE)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let tasks = crate::orchestration::plan(
            &mut crate::orchestration::Simulation,
            "QA crítica\t100%\n🦀",
            105,
        )
        .unwrap();
        let data = encode(&tasks, &[], None);
        assert_eq!(
            decode(&encode(&[], &tasks, None)).unwrap(),
            (vec![], tasks.clone(), None)
        );
        assert_eq!(decode(&data).unwrap(), (tasks, vec![], None));
        assert!(decode(&(data + "bad")).is_none());
    }
    #[test]
    fn hierarchy_compatibility() {
        let row = "105\tTitle\tText\tBackend Expert\tBacklog\t0\tReport\t";
        for header in ["devxpert-v1", "devxpert-v2\t1"] {
            let (items, _, focus) = decode(&format!("{header}\n{row}\n")).unwrap();
            assert_eq!(items[0].parent, None);
            assert_eq!(focus, None);
        }
        let (mut items, _, _) = decode(&format!("devxpert-v1\n{row}\n")).unwrap();
        let mut child = items[0].clone();
        child.id = 109;
        child.parent = Some(105);
        items.push(child);
        let data = encode(&items, &[], Some(105));
        assert_eq!(decode(&data), Some((items.clone(), vec![], Some(105))));
        assert!(decode(&encode(&items, &[], Some(109))).is_none());
        items[1].parent = Some(999);
        assert!(decode(&encode(&items, &[], Some(105))).is_none());
    }
}
