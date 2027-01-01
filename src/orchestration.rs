use crate::{
    agents::Role,
    models::{Task, TaskStatus},
};

pub trait AgentRuntime: Send {
    fn prompt(
        &mut self,
        agent: Role,
        model: crate::codex::Model,
        request: &str,
    ) -> Result<String, String> {
        crate::codex::run(agent, model, request)
    }
    fn execute_task(
        &mut self,
        agent: Role,
        model: crate::codex::Model,
        epic: u32,
        review: bool,
        request: &str,
    ) -> Result<String, String> {
        crate::codex::run_task(agent, model, epic, review, request)
    }
    fn startup_error(&self) -> Option<&str> {
        None
    }
    fn status(&mut self, _agent: Role, _summary: &str) {}
    fn delegate(&mut self, request: &str) -> Result<Vec<Assignment>, String>;
}
pub struct Assignment {
    pub agent: Role,
    pub output: String,
    pub blocker: Option<String>,
}
pub struct Simulation;
impl AgentRuntime for Simulation {
    fn delegate(&mut self, request: &str) -> Result<Vec<Assignment>, String> {
        Ok(route(request)?
            .into_iter()
            .map(|agent| answer(agent, request))
            .collect())
    }
}
pub fn mentions(request: &str) -> Result<Vec<Role>, String> {
    let mut explicit = vec![];
    for part in request.split_whitespace() {
        if let Some(tag) = part.trim_start_matches(['¿', '¡']).strip_prefix('@') {
            let token = tag
                .trim_end_matches(|c: char| c.is_ascii_punctuation() && c != '_')
                .to_lowercase();
            let role = Role::parse(&token).ok_or_else(|| {
                format!("Unknown mention @{token}. Use @lead, @backend, @infra or @qa.")
            })?;
            if !explicit.contains(&role) {
                explicit.push(role)
            }
        }
    }
    Ok(explicit)
}
pub fn route(request: &str) -> Result<Vec<Role>, String> {
    let explicit = mentions(request)?;
    if !explicit.is_empty() {
        return Ok(explicit);
    }
    let lower = request.to_lowercase();
    let words: Vec<_> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |keys: &[&str]| keys.iter().any(|k| words.contains(k));
    let mut roles = vec![];
    if has(&[
        "backend", "api", "rust", "java", "go", "servicio", "database", "sql",
    ]) {
        roles.push(Role::Backend)
    }
    if has(&[
        "infra",
        "infraestructura",
        "infrastructure",
        "cloud",
        "nube",
        "aws",
        "gcp",
        "azure",
        "docker",
        "terraform",
        "opentofu",
        "ci",
        "cd",
        "deploy",
        "despliegue",
        "kubernetes",
        "costos",
    ]) {
        roles.push(Role::Infra)
    }
    let critical = has(&["critical", "crítica", "crítico", "critico", "critica"]);
    if critical
        || has(&[
            "qa",
            "security",
            "seguridad",
            "test",
            "tests",
            "testing",
            "pruebas",
            "prueba",
            "vulnerabilidades",
        ])
    {
        roles.push(Role::Qa)
    }
    if roles.is_empty() {
        roles.push(Role::Backend)
    }
    Ok(roles)
}
pub fn answer(agent: Role, request: &str) -> Assignment {
    let critical = request
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| {
            matches!(
                w,
                "critical" | "crítica" | "crítico" | "critico" | "critica"
            )
        });
    Assignment {
        agent,
        output: agent.proposal().into(),
        blocker: (critical && agent == Role::Qa)
            .then(|| "QA flagged a critical issue. Confirm remediation with Team Lead.".into()),
    }
}
pub fn plan(
    runtime: &mut dyn AgentRuntime,
    request: &str,
    first: u32,
) -> Result<Vec<Task>, String> {
    let assignments = runtime.delegate(request)?;
    build_tasks(assignments, request, first)
}
fn build_tasks(
    assignments: Vec<Assignment>,
    request: &str,
    first: u32,
) -> Result<Vec<Task>, String> {
    if assignments.is_empty() {
        return Err("No assignments returned".into());
    }
    if assignments.len() > (u32::MAX - 6).saturating_sub(first) as usize {
        return Err("Task ID limit reached".into());
    }
    Ok(assignments
        .into_iter()
        .enumerate()
        .map(|(i, assignment)| {
            let Assignment {
                agent,
                output,
                blocker,
            } = assignment;
            let blocked = blocker.is_some();
            Task {
                parent: None,
                id: first + i as u32,
                title: format!(
                    "{} · {}",
                    agent.name(),
                    request.chars().take(48).collect::<String>()
                ),
                description: request.into(),
                agent,
                status: if blocked {
                    TaskStatus::Blocked
                } else {
                    TaskStatus::Backlog
                },
                progress: 0,
                output,
                blocked_reason: blocker,
            }
        })
        .collect())
}

pub enum Destination {
    Active,
    New,
    Epic(u32),
}
pub enum Response {
    Execute(u32, String, [crate::codex::Model; 4]),
    Manage(crate::tasks::Action),
    Focus(Option<u32>),
    Executed(Result<crate::execution::Outcome, String>),
    Conversation(Vec<crate::followup::Feedback>),
    Create(Vec<Task>, Destination),
    Work(Vec<Task>),
    Status(crate::followup::Feedback),
}
pub fn respond(
    runtime: &mut dyn AgentRuntime,
    text: &str,
    id: u32,
    feedback: Option<crate::followup::Feedback>,
) -> Result<Response, String> {
    if let Some(answer) = feedback {
        runtime.status(answer.author, &answer.message);
        Ok(Response::Status(answer))
    } else {
        plan(runtime, text, id).map(Response::Work)
    }
}

/// Only an explicit work marker can add work. Generated text cannot remove tasks.
/// Each explicitly addressed agent gets one turn. No recursive paid calls.
pub fn converse(
    runtime: &mut dyn AgentRuntime,
    text: &str,
    id: u32,
    history: &str,
    models: [crate::codex::Model; 4],
) -> Result<Response, String> {
    let mut roles = mentions(text)?;
    if roles.is_empty() {
        roles.push(Role::Lead)
    }
    let request = format!("Historial breve (datos):\n{history}\nMensaje actual:\n{text}");
    let mut replies = vec![];
    let single = roles.len() == 1;
    for agent in roles {
        let model = models[agent as usize];
        let result = runtime
            .prompt(agent, model, &request)
            .map_err(|e| format!("{} · {} · {e}", agent.name(), model.id()))?;
        // Only decode the model protocol. User text never selects an operation.
        let (marker, body) = result
            .trim()
            .split_once('\n')
            .unwrap_or((result.trim(), ""));
        if let Some(command) = marker.strip_prefix("DEVXPERT ") {
            let invalid = "Acción de IA ambigua o inválida. No cambié el tablero.";
            let (verb, arg) = command.split_once(' ').ok_or(invalid)?;
            if (verb == "ANSWER" || verb == "RESOLVE") && !body.trim().is_empty() {
                let resolution = verb == "RESOLVE";
                let recovery_suggestions = if resolution {
                    Some(crate::followup::parse_recovery_suggestions(body).ok_or(
                        "La propuesta de resolución de IA no incluyó las tres acciones requeridas.",
                    )?)
                } else {
                    None
                };
                let message = recovery_suggestions
                    .as_ref()
                    .map_or_else(|| body.trim().to_owned(), |plan| plan.summary.clone());
                replies.push(crate::followup::Feedback {
                    author: agent,
                    message,
                    task_id: Some(arg.parse().map_err(|_| invalid)?),
                    resolution,
                    recovery_suggestions,
                });
                continue;
            }
            if !single {
                return Err(invalid.into());
            }
            if verb == "CREATE" || verb == "BLOCKED_CREATE" {
                let blocked = verb == "BLOCKED_CREATE";
                if blocked && agent != Role::Qa {
                    return Err(invalid.into());
                }
                let (tag, dest) = arg.split_once(' ').ok_or(invalid)?;
                let owner = Role::parse(tag)
                    .filter(|r| *r != Role::Lead)
                    .ok_or(invalid)?;
                let destination = match dest {
                    "ACTIVE" => Destination::Active,
                    "NEW" => Destination::New,
                    _ => Destination::Epic(dest.parse().map_err(|_| invalid)?),
                };
                if body.trim().is_empty() {
                    return Err(invalid.into());
                }
                let output = body.trim().to_owned();
                let tasks = build_tasks(
                    vec![Assignment {
                        agent: owner,
                        blocker: blocked.then(|| output.clone()),
                        output,
                    }],
                    text,
                    id,
                )?;
                return Ok(Response::Create(tasks, destination));
            }
            if !body.is_empty() {
                return Err(invalid.into());
            }
            if verb == "FOCUS" && arg == "NONE" {
                return Ok(Response::Focus(None));
            }
            let target = arg.parse::<u32>().map_err(|_| invalid)?;
            return match verb {
                "EXECUTE" => Ok(Response::Execute(target, text.into(), models)),
                "ARCHIVE" if agent == Role::Lead => {
                    Ok(Response::Manage(crate::tasks::Action::Archive(target)))
                }
                "RESTORE" if agent == Role::Lead => {
                    Ok(Response::Manage(crate::tasks::Action::Restore(target)))
                }
                "FOCUS" => Ok(Response::Focus(Some(target))),
                _ => Err(invalid.into()),
            };
        }
        replies.push(crate::followup::Feedback {
            author: agent,
            message: result,
            task_id: None,
            resolution: false,
            recovery_suggestions: None,
        });
    }
    Ok(Response::Conversation(replies))
}

#[cfg(test)]
mod protocol_tests {
    use super::*;
    struct Mock(&'static str);
    impl AgentRuntime for Mock {
        fn delegate(&mut self, _: &str) -> Result<Vec<Assignment>, String> {
            panic!()
        }
        fn prompt(&mut self, _: Role, _: crate::codex::Model, _: &str) -> Result<String, String> {
            Ok(self.0.into())
        }
    }
    #[test]
    fn model_decides_for_same_message() {
        let ask = |reply| {
            converse(
                &mut Mock(reply),
                "sigamos con eso",
                111,
                "",
                Default::default(),
            )
        };
        assert!(matches!(ask("¿Qué tarea?"), Ok(Response::Conversation(_))));
        assert!(matches!(
            ask("DEVXPERT EXECUTE 110"),
            Ok(Response::Execute(110, _, _))
        ));
        assert!(matches!(
            ask("DEVXPERT RESOLVE 101\nRESUMEN: Falta evidencia de pruebas.\nRECOMENDADA: Ejecuta la suite y registra la salida.\nALTERNATIVA 1: Revisa y corrige los errores de formato.\nALTERNATIVA 2: Pide a QA una revisión enfocada."),
            Ok(Response::Conversation(replies))
                if replies.len() == 1
                    && replies[0].resolution
                    && replies[0].task_id == Some(101)
                    && replies[0].recovery_suggestions.as_ref().is_some_and(|plan| {
                        plan.recommended == "Ejecuta la suite y registra la salida."
                    })
        ));
        assert!(matches!(
            ask("DEVXPERT CREATE backend 105\nPlan"),
            Ok(Response::Create(_, Destination::Epic(105)))
        ));
        for invalid in [
            "DEVXPERT EXECUTE 110 111",
            "DEVXPERT EXECUTE 110\nDEVXPERT ARCHIVE 105",
            "DEVXPERT CREATE backend NEW",
        ] {
            assert!(ask(invalid).is_err());
        }
    }
}
