use crate::models::{Task, TaskStatus::*};
impl Task {
    pub fn change(&mut self, status: crate::models::TaskStatus, note: &str) -> bool {
        let note = note.trim();
        if self.status == status
            || ((self.status == Blocked || status == Blocked) && note.is_empty())
            || (self.status == Blocked && status != InProgress)
        {
            return false;
        }
        self.progress = match status {
            Backlog => 0,
            InProgress => {
                if self.status == Done {
                    10
                } else {
                    self.progress.max(10)
                }
            }
            Blocked => self.progress.min(99),
            Done => 100,
        };
        if self.status == Blocked {
            self.output
                .push_str(&format!("\nTeam Lead resolution: {note}"));
        }
        self.blocked_reason = (status == Blocked).then(|| note.into());
        self.status = status;
        true
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Archive(u32),
    Restore(u32),
    Clarify,
}

pub fn action(text: &str) -> Option<Action> {
    let lower = text.to_lowercase();
    let words: Vec<_> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    let (pos, verb) = words.iter().enumerate().find(|(_, w)| {
        matches!(
            **w,
            "elimina"
                | "eliminar"
                | "borra"
                | "borrar"
                | "archiva"
                | "archivar"
                | "quita"
                | "quitar"
                | "restaura"
                | "restaurar"
                | "recupera"
                | "recuperar"
                | "delete"
                | "archive"
                | "restore"
        )
    })?;
    let prefix = &words[..pos];
    let rest = &words[pos + 1..];
    let task_ref = text.contains('#')
        || words
            .iter()
            .any(|w| matches!(*w, "tarea" | "tareas" | "task" | "duplicada" | "duplicado"))
        || rest.first().is_some_and(|w| {
            w.parse::<u32>().is_ok() || matches!(*w, "la" | "las" | "esa" | "esta")
        });
    if !task_ref {
        return None;
    }
    // Only accept a clear directive and one target after the verb.
    let directive = matches!(
        prefix,
        [] | ["por", "favor"]
            | ["puedes"]
            | ["puedes", "por", "favor"]
            | ["lead"]
            | ["lead", "puedes"]
            | ["team", "lead"]
    ) || (prefix.last() == Some(&"puedes")
        && prefix.iter().any(|w| {
            matches!(
                *w,
                "misma" | "mismo" | "duplicado" | "duplicada" | "duplicadas" | "iguales"
            )
        }));
    if !directive
        || prefix.iter().any(|w| {
            matches!(
                *w,
                "no" | "nunca" | "sin" | "ni" | "excepto" | "si" | "cómo" | "como"
            )
        })
    {
        return Some(Action::Clarify);
    }
    let ids: Vec<_> = rest
        .iter()
        .filter(|w| {
            !matches!(
                **w,
                "la" | "el" | "tarea" | "task" | "numero" | "número" | "por" | "favor" | "id"
            )
        })
        .collect();
    let [target] = ids.as_slice() else {
        return Some(Action::Clarify);
    };
    let Ok(id) = target.parse::<u32>() else {
        return Some(Action::Clarify);
    };
    Some(
        if matches!(
            *verb,
            "restaura" | "restaurar" | "recupera" | "recuperar" | "restore"
        ) {
            Action::Restore(id)
        } else {
            Action::Archive(id)
        },
    )
}
