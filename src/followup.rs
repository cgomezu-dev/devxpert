//! Read-only task lookup. A missed lookup never falls through to delegation.
use crate::{
    agents::Role,
    models::{Task, TaskStatus},
    orchestration::mentions,
};

pub struct Feedback {
    pub author: Role,
    pub message: String,
    pub task_id: Option<u32>,
    pub resolution: bool,
}
pub(crate) fn normalized(text: &str) -> String {
    text.split_whitespace()
        .filter(|word| !word.trim_start_matches(['¿', '¡']).starts_with('@'))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn progress_question(s: &str) -> bool {
    let phrase = format!(" {s} ");
    [
        "como va",
        "como vas",
        "como van",
        "como vamos",
        "como sigue",
        "como llevas",
        "como llevamos",
        "como avanza",
        "como estas",
        "como esta",
        "en que vas",
        "en que va",
        "en que vamos",
        "en que andas",
        "en que estas",
        "por donde vas",
        "que haces",
        "que estas haciendo",
        "que falta",
        "que te falta",
        "que paso",
        "que tal",
        "que novedades",
        "cuanto falta",
        "ya terminaste",
        "ya acabaste",
        "ya esta",
        "ya quedo",
        "hay avances",
        "hay novedades",
        "how is",
        "how are",
        "what is the status",
    ]
    .iter()
    .any(|q| phrase.contains(&format!(" {q} ")))
}
fn is_lookup(text: &str, s: &str) -> bool {
    let first = s.split_whitespace().next().unwrap_or_default();
    if matches!(
        first,
        "crea"
            | "crear"
            | "implementa"
            | "desarrolla"
            | "agrega"
            | "construye"
            | "create"
            | "build"
            | "implement"
            | "ejecuta"
            | "ejecutar"
            | "haz"
            | "hacer"
            | "reanuda"
            | "reanudar"
            | "run"
    ) {
        return false;
    }
    progress_question(s)
        || text.contains(['¿', '?', '#'])
        || s.is_empty()
        || s.parse::<u32>().is_ok()
        || s.split_whitespace().any(|w| {
            matches!(
                w,
                "estado"
                    | "avance"
                    | "avances"
                    | "progreso"
                    | "seguimiento"
                    | "status"
                    | "progress"
                    | "feedback"
                    | "novedades"
                    | "terminaste"
                    | "finalizaste"
                    | "bloqueos"
                    | "actualizacion"
            )
        })
        || s.starts_with("tarea ")
            && s.split_whitespace()
                .nth(1)
                .is_some_and(|w| w.parse::<u32>().is_ok())
}

pub fn is_lookup_query(text: &str) -> bool {
    is_lookup(text, &normalized(text))
}
// Keep the subject of the question, ignoring conversational filler.
fn topic(query: &str) -> Vec<&str> {
    const FILLER:&str="a en que como va vas vamos van esta estas estamos estan haciendo haces andas por donde cual con de el la lo los las del un una al y es se te tu tus mi me su sobre para dame dime puedes decir decirme cuentame hay ya tal paso falta cuanto sigue llevas llevamos avanza creacion nuevo nueva tarea tareas este esa ese actual seleccionada trabajo terminaste finalizaste acabaste quedo lista listo terminada bloqueada bloqueado estado avance avances progreso seguimiento status progress feedback novedades actualizacion bloqueos the of is how what are task going on you trabajando tienes tenido has hecho si va favor informe reporte algun alguna hola sigue";
    query
        .split_whitespace()
        .filter(|w| !FILLER.split_whitespace().any(|stop| stop == *w))
        .collect()
}

/// Extract an explicit task number from common chat references such as `#105`,
/// `tarea 105`, or `estado 105`.
pub fn requested_task_id(text: &str) -> Option<u32> {
    let query = normalized(text);
    let words: Vec<_> = query.split_whitespace().collect();
    text.split_once('#')
        .and_then(|(_, tail)| {
            tail.trim_start()
                .split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse::<u32>()
                .ok()
        })
        .or_else(|| query.parse().ok())
        .or_else(|| {
            words.windows(2).find_map(|w| {
                matches!(w[0], "tarea" | "task" | "estado" | "status" | "la")
                    .then(|| w[1].parse().ok())
                    .flatten()
            })
        })
}

pub fn lookup(
    text: &str,
    tasks: &[Task],
    context: Option<u32>,
) -> Result<Option<Feedback>, String> {
    let query = normalized(text);
    if !is_lookup(text, &query) {
        return Ok(None);
    }
    let roles = mentions(text)?;
    let author = match roles.as_slice() {
        [role] => *role,
        _ => Role::Lead,
    };
    let reply = |message: String, task_id| {
        Ok(Some(Feedback {
            author,
            message,
            task_id,
            resolution: false,
        }))
    };
    let words: Vec<_> = query.split_whitespace().collect();
    let number = requested_task_id(text);
    let keys = topic(&query);
    let mut found = vec![];
    for t in tasks {
        if !roles.is_empty() && !roles.contains(&Role::Lead) && !roles.contains(&t.agent) {
            continue;
        }
        if let Some(id) = number {
            if t.id == id {
                found.push(t)
            }
            continue;
        }
        let description = normalized(&t.description);
        // Older versions could persist follow-up questions as new backlog items.
        if progress_question(&description) {
            continue;
        }
        let target = format!("{} {}", normalized(&t.title), description);
        if keys
            .iter()
            .all(|key| target.split_whitespace().any(|w| w == *key))
        {
            found.push(t)
        }
    }
    if keys.is_empty()
        && number.is_none()
        && (roles.is_empty()
            || words
                .iter()
                .any(|w| matches!(*w, "esa" | "esta" | "seleccionada" | "actual")))
        && found.iter().any(|t| Some(t.id) == context)
    {
        found.retain(|t| Some(t.id) == context)
    }
    match found.as_slice() {
        [] => {
            let name = number.map_or("una tarea".into(), |n| format!("la tarea #{n}"));
            let message=format!("No encontré {name} para esta consulta. Indica el número (#ID) o el título. No creé ninguna tarea.");
            reply(message, None)
        }
        [t] => reply(describe(t), Some(t.id)),
        _ => {
            let options = found
                .iter()
                .rev()
                .take(6)
                .map(|t| {
                    format!(
                        "#{} · {} · {} ({}%)",
                        t.id,
                        t.title,
                        t.status.label(),
                        t.progress
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let message = format!(
                "Encontré {} tareas. ¿Cuál quieres consultar? Responde con #ID.\n{options}",
                found.len()
            );
            reply(message, None)
        }
    }
}
fn describe(t: &Task) -> String {
    let state = match t.status {
        TaskStatus::Backlog => "Pendiente. No hay trabajo en curso registrado.",
        TaskStatus::InProgress => "En progreso.",
        TaskStatus::Blocked => "Bloqueada.",
        TaskStatus::Done => "Terminada.",
    };
    let mut message = format!(
        "#{} · {} · {}% · {}\n{}",
        t.id,
        t.agent.name(),
        t.progress,
        state,
        t.description
    );
    if let Some(reason) = &t.blocked_reason {
        message.push_str(&format!("\nMotivo del bloqueo: {reason}"))
    }
    if !t.output.is_empty() {
        let label = if t.status == TaskStatus::Backlog {
            "Propuesta registrada"
        } else {
            "Último informe registrado"
        };
        message.push_str(&format!("\n{label}: {}", t.output));
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_requests_from_questions() {
        for q in [
            "@backend como vas con la creacion del nuevo proyecto",
            "¿@infra cómo va la tarea 102?",
            "@qa en qué estás trabajando",
            "@backend que avances tienes",
            "@lead estado del proyecto",
            "@backend #105",
            "#105",
            "@qa ya terminaste",
            "@backend dime si terminaste la tarea",
            "En que vamos con la tarea 105",
        ] {
            assert!(lookup(q, &[], None).unwrap().is_some(), "{q}");
        }
        for request in [
            "@backend crea una API de estado",
            "@infra configura Docker",
            "@qa revisa los permisos",
            "Vamos a iniciar un proyecto para volvernos expertos en rust",
            "Ejecuta la tarea #105",
        ] {
            assert!(lookup(request, &[], None).unwrap().is_none(), "{request}");
        }
    }
}
