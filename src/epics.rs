//! A request starts an epic or adds work to the current epic. Two levels only.
use crate::{
    agents::Role,
    models::{Task, TaskStatus::*},
};

pub fn group(mut work: Vec<Task>, focus: Option<u32>) -> (u32, Vec<Task>) {
    let root = focus.unwrap_or(work[0].id);
    if focus.is_none() && work.len() == 1 {
        return (root, work);
    }
    for child in &mut work {
        child.parent = Some(root);
        if focus.is_none() {
            child.id += 1
        }
    }
    if focus.is_none() {
        let description = work[0].description.clone();
        work.insert(
            0,
            Task {
                id: root,
                parent: None,
                title: description.chars().take(70).collect(),
                description,
                agent: Role::Lead,
                status: Backlog,
                progress: 0,
                output: "Trabajo distribuido entre especialistas.".into(),
                blocked_reason: None,
            },
        );
    }
    (root, work)
}

pub fn refresh(tasks: &mut [Task], root: u32) {
    let children: Vec<_> = tasks.iter().filter(|t| t.parent == Some(root)).collect();
    if children.is_empty() {
        return;
    }
    let progress = children
        .iter()
        .map(|t| usize::from(t.progress))
        .sum::<usize>()
        .checked_div(children.len())
        .unwrap_or_default() as u8;
    let blockers: Vec<_> = children
        .iter()
        .filter_map(|t| {
            t.blocked_reason
                .as_ref()
                .map(|reason| format!("#{} · {reason}", t.id))
        })
        .collect();
    let all_done = children.iter().all(|task| task.status == Done);
    let status = if !blockers.is_empty() {
        Blocked
    } else if all_done {
        Done
    } else if progress > 0 || children.iter().any(|t| t.status == InProgress) {
        InProgress
    } else {
        Backlog
    };
    let finished = children.iter().filter(|task| task.status == Done).count();
    let mut output = vec![format!(
        "{} · {finished}/{} subtareas terminadas.",
        if status == Done {
            "✅ Resultado de la épica"
        } else {
            "Estado de la épica"
        },
        children.len()
    )];
    for child in &children {
        let result = if child.output.trim().is_empty() {
            "Sin informe registrado."
        } else {
            child.output.trim()
        };
        output.push(format!(
            "#{} · {} · {} ({}%)\n{}",
            child.id,
            child.display_title(),
            child.status.label(),
            child.progress,
            result
        ));
    }
    if let Some(parent) = tasks.iter_mut().find(|t| t.id == root) {
        parent.progress = progress;
        parent.status = status;
        parent.blocked_reason = (!blockers.is_empty()).then(|| blockers.join("\n"));
        parent.output = output.join("\n\n");
    }
}

pub fn summary(tasks: &[Task], id: u32) -> Option<String> {
    let parent = tasks.iter().find(|t| t.id == id && t.parent.is_none())?;
    let mut lines = vec![format!(
        "Épica #{} · {} · {} ({}%)",
        id,
        parent.display_title(),
        parent.status.label(),
        parent.progress
    )];
    for t in tasks.iter().filter(|t| t.parent == Some(id)) {
        lines.push(format!(
            "  • #{} · {} · {} · {} ({}%)",
            t.id,
            t.display_title(),
            t.agent.name(),
            t.status.label(),
            t.progress
        ));
        if let Some(reason) = &t.blocked_reason {
            lines.push(format!("     Bloqueo: {reason}"))
        }
    }
    if lines.len() == 1 {
        lines.push("Sin subtareas.".into())
    }
    Some(lines.join("\n"))
}

/// Never allow a group to become its own child or create a third level.
pub fn move_task(
    tasks: &mut [Task],
    archived: &[Task],
    index: usize,
    destination: Option<u32>,
) -> bool {
    let Some(t) = tasks.get(index) else {
        return false;
    };
    let old = t.parent;
    if old == destination
        || tasks
            .iter()
            .chain(archived)
            .any(|child| child.parent == Some(t.id))
    {
        return false;
    }
    if let Some(id) = destination {
        if id == t.id
            || !tasks
                .iter()
                .any(|other| other.id == id && other.parent.is_none())
        {
            return false;
        }
    }
    tasks[index].parent = destination;
    for id in old.into_iter().chain(destination) {
        refresh(tasks, id);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregate_and_reparent() {
        let work =
            crate::orchestration::plan(&mut crate::orchestration::Simulation, "API y QA", 105)
                .unwrap();
        let (id, mut tasks) = group(work, None);
        assert_eq!(id, 105);
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[1].parent, Some(105));
        assert!(!move_task(&mut tasks, &[], 0, Some(106)));
        assert!(!move_task(&mut tasks, &[], 1, Some(107)));
        tasks[1].progress = 100;
        tasks[2].progress = 100;
        refresh(&mut tasks, id);
        assert_eq!(tasks[0].status, InProgress);
        tasks[1].progress = 0;
        tasks[2].progress = 0;
        tasks[1].change(Done, "");
        tasks[1].output = "Scaffolding and cargo test passed.".into();
        refresh(&mut tasks, id);
        assert_eq!((tasks[0].status, tasks[0].progress), (InProgress, 50));
        tasks[2].change(Blocked, "Revisión pendiente");
        refresh(&mut tasks, id);
        assert_eq!(tasks[0].status, Blocked);
        assert!(tasks[0].blocked_reason.as_ref().unwrap().contains("#107"));
        tasks[2].change(InProgress, "Resuelto");
        tasks[2].change(Done, "");
        tasks[2].output = "Clippy and smoke test passed.".into();
        refresh(&mut tasks, id);
        assert_eq!((tasks[0].status, tasks[0].progress), (Done, 100));
        assert!(tasks[0].blocked_reason.is_none());
        assert!(tasks[0]
            .output
            .contains("Scaffolding and cargo test passed."));
        assert!(tasks[0].output.contains("Clippy and smoke test passed."));
        assert!(move_task(&mut tasks, &[], 2, None));
        assert!(move_task(&mut tasks, &[], 1, Some(107)));
        assert_eq!(tasks[1].parent, Some(107));
    }
}
