//! Management queries use the current board, independent of model history.
use crate::{
    agents::Role,
    followup::{normalized, Feedback},
    models::{Task, TaskStatus},
    orchestration::mentions,
};
use std::fmt::Write;

#[derive(Clone, Copy)]
pub enum Report {
    Board,
    People,
    Activity,
}
fn has(s: &str, terms: &[&str]) -> bool {
    s.split_whitespace().any(|w| terms.contains(&w))
}
fn work_request(q: &str) -> bool {
    matches!(
        q.split_whitespace().next(),
        Some(
            "crea"
                | "crear"
                | "agrega"
                | "anade"
                | "implementa"
                | "desarrolla"
                | "construye"
                | "inicia"
                | "programa"
                | "configura"
                | "asigna"
                | "haz"
                | "build"
                | "create"
        )
    )
}
pub fn analysis(text: &str) -> bool {
    let q = normalized(text);
    if work_request(&q) {
        return false;
    }
    has(
        &q,
        &[
            "analiza",
            "analizar",
            "recomiendas",
            "recomienda",
            "prioriza",
            "priorizar",
            "priorizarias",
            "prioridad",
            "prioridades",
            "riesgos",
            "sugieres",
            "propone",
            "compara",
            "estrategia",
            "redistribuir",
            "redistribuye",
            "reorganiza",
            "conviene",
            "deberiamos",
            "mejorar",
            "impacto",
            "planifica",
            "aconsejas",
            "propones",
            "repartir",
            "decisiones",
            "recomiendame",
            "priorizamos",
            "resolver",
            "desbloquear",
            "siguiente",
        ],
    ) || q.contains("como podemos")
        || q.contains("como puedo")
}
pub fn classify(text: &str) -> Option<Report> {
    let q = normalized(text);
    if analysis(text)
        || text.contains('#')
        || q.split_whitespace().any(|w| w.parse::<u32>().is_ok())
    {
        return None;
    }
    if work_request(&q) {
        return None;
    }
    if q.contains("actividad reciente") || q.contains("ultimos cambios") || q == "actividad" {
        return Some(Report::Activity);
    }
    if has(
        &q,
        &[
            "agentes",
            "miembros",
            "especialistas",
            "integrantes",
            "equipo",
            "carga",
        ],
    ) && !has(&q, &["tareas", "backlog", "bloqueos", "bloqueadas"])
    {
        return Some(Report::People);
    }
    if has(
        &q,
        &[
            "backlog",
            "kanban",
            "tareas",
            "pendientes",
            "completadas",
            "hechas",
            "terminadas",
            "finalizadas",
            "bloqueadas",
            "bloqueados",
            "bloqueos",
            "archivadas",
            "asignaciones",
            "archivados",
            "epicas",
            "epica",
            "bloqueado",
            "bloqueada",
            "pendiente",
            "asignadas",
        ],
    ) || q.contains("en progreso")
        || q.contains("en curso")
        || q.contains("por hacer")
        || q.contains("trabajando")
        || q.contains("que tiene asignado")
        || q.contains("que hace ")
        || q.contains("que esta haciendo ")
        || q.contains("que tiene pendiente")
        || q.contains("que falta por hacer")
        || q == "resumen"
    {
        return Some(Report::Board);
    }
    None
}

fn status(s: TaskStatus) -> &'static str {
    match s {
        TaskStatus::Backlog => "Pendiente",
        TaskStatus::InProgress => "En curso",
        TaskStatus::Blocked => "Bloqueada",
        TaskStatus::Done => "Terminada",
    }
}
fn line(task: &Task) -> String {
    let title = if task.title.starts_with(task.agent.name()) {
        task.description.chars().take(120).collect::<String>()
    } else {
        task.title.clone()
    };
    let mut line = format!(
        "#{} · {} · {} · {} ({}%)",
        task.id,
        title,
        task.agent.name(),
        status(task.status),
        task.progress
    );
    if let Some(root) = task.parent {
        let _ = write!(line, " · épica #{root}");
    }
    if let Some(reason) = &task.blocked_reason {
        let _ = write!(line, " — {reason}");
    }
    line
}

pub fn report(
    kind: Report,
    text: &str,
    tasks: &[Task],
    archive: &[Task],
    activity: &[String],
) -> Result<Feedback, String> {
    let q = normalized(text);
    let roles = mentions(text)?;
    let author = match roles.as_slice() {
        [role] => *role,
        _ => Role::Lead,
    };
    let mut filter: Vec<_> = roles.into_iter().filter(|r| *r != Role::Lead).collect();
    for word in q.split_whitespace() {
        if let Some(role) = Role::parse(word) {
            if role != Role::Lead && !filter.contains(&role) {
                filter.push(role)
            }
        }
    }
    if q.contains("del team lead") || q.contains("del lider") {
        filter.push(Role::Lead)
    }
    let applies = |role| filter.is_empty() || filter.contains(&role);
    let mut message = String::new();
    match kind {
        Report::Activity => {
            message.push_str("Actividad de esta sesión");
            for event in activity {
                let _ = write!(message, "\n• {event}");
            }
            if activity.is_empty() {
                message.push_str("\nSin eventos registrados.")
            }
        }
        Report::People => {
            message.push_str("Equipo · responsabilidades y carga registrada");
            for role in Role::ALL.into_iter().filter(|r| applies(*r)) {
                let count = |state| {
                    tasks
                        .iter()
                        .filter(|t| t.agent == role && t.status == state)
                        .count()
                };
                use TaskStatus::*;
                let _ = write!(
                    message,
                    "\n{} (@{}) · {} pendientes · {} en curso · {} bloqueadas · {} terminadas",
                    role.name(),
                    role.tag(),
                    count(Backlog),
                    count(InProgress),
                    count(Blocked),
                    count(Done)
                );
                for t in tasks
                    .iter()
                    .filter(|t| t.agent == role && matches!(t.status, Blocked | InProgress))
                {
                    let _ = write!(message, "\n  {}", line(t));
                }
            }
        }
        Report::Board => {
            use TaskStatus::*;
            let archived = has(&q, &["archivadas", "archivados", "archivo"]);
            let source = if archived { archive } else { tasks };
            let mut states = vec![];
            if has(&q, &["pendientes", "pendiente"])
                || q.contains("por hacer")
                || q.contains("columna backlog")
            {
                states.push(Backlog)
            }
            if q.contains("en curso") || q.contains("en progreso") || q.contains("trabajando") {
                states.push(InProgress)
            }
            if has(&q, &["bloqueadas", "bloqueados", "bloqueos", "bloqueada"]) {
                states.push(Blocked)
            }
            if has(
                &q,
                &["terminadas", "finalizadas", "completadas", "hechas", "done"],
            ) {
                states.push(Done)
            }
            let rows: Vec<_> = source
                .iter()
                .filter(|t| applies(t.agent) && (states.is_empty() || states.contains(&t.status)))
                .collect();
            let label = if archived { "Archivo" } else { "Backlog" };
            let roots = rows.iter().filter(|t| t.parent.is_none()).count();
            let _ = write!(
                message,
                "{label} · {roots} épicas · {} subtareas",
                rows.len() - roots
            );
            if !archived && filter.is_empty() && states.is_empty() {
                let _ = write!(message, " · {} archivadas aparte", archive.len());
            }
            if states.is_empty() && !rows.is_empty() {
                let count = |s| {
                    rows.iter()
                        .filter(|task| task.parent.is_none() && task.status == s)
                        .count()
                };
                let _ = write!(
                    message,
                    "\nPendientes {} · En curso {} · Bloqueadas {} · Terminadas {}\n",
                    count(Backlog),
                    count(InProgress),
                    count(Blocked),
                    count(Done)
                );
            }
            if rows.is_empty() {
                message.push_str("\nNo hay tareas que coincidan con la consulta.")
            }
            for state in [Blocked, InProgress, Backlog, Done] {
                for t in rows.iter().filter(|t| {
                    t.status == state && !t.parent.is_some_and(|id| rows.iter().any(|p| p.id == id))
                }) {
                    let _ = write!(message, "\n{}", line(t));
                    for child in rows.iter().filter(|c| c.parent == Some(t.id)) {
                        let _ = write!(message, "\n     • {}", line(child));
                    }
                }
            }
        }
    }
    Ok(Feedback {
        author,
        message,
        task_id: None,
        resolution: false,
        recovery_suggestions: None,
    })
}

/// Compact board for reasoning. Keep the full list local for routine reports.
pub fn snapshot(
    text: &str,
    tasks: &[Task],
    archived: &[Task],
    selected: Option<u32>,
    activity: &[String],
) -> String {
    let q = normalized(text);
    let ids: Vec<u32> = q
        .split_whitespace()
        .filter_map(|w| w.parse().ok())
        .collect();
    let next_id = tasks
        .iter()
        .chain(archived)
        .map(|task| task.id)
        .max()
        .unwrap_or(100)
        .saturating_add(1);
    let roots = tasks.iter().filter(|task| task.parent.is_none()).count();
    let mut data=format!("Kanban actual: {} tareas activas, {} épicas raíz (parent=None), {} subtareas, {} tareas archivadas. En este dominio, todo elemento sin padre es una épica y cada elemento con parent=ID es una subtarea de esa épica. Próximo ID disponible: #{next_id}. Equipo: @lead coordina, @backend Rust/Java/Go, @infra nube, @qa calidad y seguridad.",tasks.len(),roots,tasks.len()-roots,archived.len());

    for (t, old) in tasks
        .iter()
        .map(|t| (t, false))
        .chain(archived.iter().map(|t| (t, true)))
    {
        let focus = ids.contains(&t.id) || selected == Some(t.id);

        let kind = if t.parent.is_none() {
            "ÉPICA "
        } else {
            "SUBTAREA "
        };
        let _ = write!(
            data,
            "\n{}{}{}",
            if old { "ARCHIVADA " } else { "" },
            kind,
            line(t)
        );
        if focus || !old {
            let limit = if focus { 1600 } else { 220 };
            let _ = write!(
                data,
                " | {} | informe: {}",
                t.description.chars().take(limit).collect::<String>(),
                t.output.chars().take(limit).collect::<String>()
            );
        }
    }
    if let Some(id) = selected {
        let _ = write!(data, "\nÚltima tarea consultada: #{id}");
    }
    for event in activity.iter().take(3) {
        let _ = write!(
            data,
            "\nEvento: {}",
            event.chars().take(140).collect::<String>()
        );
    }
    data
}
