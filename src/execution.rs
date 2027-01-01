//! Validated execution requests are distinct from planning and status queries.
use crate::{
    agents::Role,
    codex::Model,
    models::{Task, TaskStatus},
    orchestration::AgentRuntime,
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub fn validate(tasks: &[Task], id: u32) -> Result<usize, String> {
    let index = tasks
        .iter()
        .position(|t| t.id == id)
        .ok_or_else(|| format!("No hay una tarea activa #{id}."))?;
    let task = &tasks[index];
    if tasks.iter().any(|t| t.parent == Some(id)) {
        return Err(format!("Selecciona una subtarea de la épica #{id}."));
    }
    if task.agent == Role::Lead {
        return Err("El Team Lead coordina. Selecciona una tarea de un especialista.".into());
    }
    match task.status {
        TaskStatus::Done => Err(format!("#{id} ya está terminada.")),
        TaskStatus::Blocked => Err(format!(
            "Resuelve antes el bloqueo de #{id}: {}",
            task.blocked_reason.as_deref().unwrap_or_default()
        )),
        _ => Ok(index),
    }
}

type Files = BTreeMap<PathBuf, (u64, SystemTime)>;
fn files(dir: &Path) -> io::Result<Files> {
    fn visit(dir: &Path, out: &mut Files) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if !matches!(
                    entry.file_name().to_str(),
                    Some(".git" | "target" | "node_modules" | ".venv" | "__pycache__")
                ) {
                    visit(&entry.path(), out)?;
                }
            } else if kind.is_file() {
                let info = entry.metadata()?;
                out.insert(entry.path(), (info.len(), info.modified()?));
            }
        }
        Ok(())
    }
    let mut result = Files::new();
    visit(dir, &mut result)?;
    Ok(result)
}

pub struct Outcome {
    pub report: String,
    pub review: Option<String>,
    pub blocker: Option<String>,
}
pub fn execute(
    runtime: &mut dyn AgentRuntime,
    task: &Task,
    epic: &Task,
    models: [Model; 4],
) -> Result<Outcome, String> {
    let dir = crate::codex::workspace(epic.id)?;
    run_in(runtime, task, epic, models, &dir)
}
/// Ask QA to run read-only local checks against an existing blocked task.
pub fn verify_task(
    runtime: &mut dyn AgentRuntime,
    task: &Task,
    epic: &Task,
    models: [Model; 4],
) -> Result<Outcome, String> {
    if task.status != TaskStatus::Blocked {
        return Err("La verificación directa solo aplica a tareas bloqueadas.".into());
    }
    let request = format!(
        "Verifica la tarea #{} de la épica #{} usando su descripción, subtareas e historial disponibles. Ejecuta las pruebas y comprobaciones locales pertinentes. Marca cada comprobación confirmada como exitosa con ✅. Si un comando es inconcluso, no lo declares fallo: revisa si es adecuado para la aplicación y prueba una alternativa segura. Si no puedes concluir, la primera parte de BLOQUEO debe ser la acción concreta recomendada y quién debe hacerla; termina con una pregunta única solo si necesitas una decisión o dato que no aparece en el contexto. No pidas criterios ya registrados en la tarea o épica. Devuelve APROBADO solo si pasan los criterios aplicables; de lo contrario BLOQUEO con el comando, error real y siguiente paso recomendado. No confíes en README como evidencia.",
        task.id, epic.id
    );
    let report =
        runtime.execute_task(Role::Qa, models[Role::Qa as usize], epic.id, true, &request)?;
    let passed = report.lines().next().map(str::trim) == Some("APROBADO");
    Ok(Outcome {
        report: report.clone(),
        review: Some(report.clone()),
        blocker: (!passed).then_some(report),
    })
}

fn run_in(
    runtime: &mut dyn AgentRuntime,
    task: &Task,
    epic: &Task,
    models: [Model; 4],
    dir: &Path,
) -> Result<Outcome, String> {
    let before = files(dir).map_err(|e| e.to_string())?;
    let job = format!(
        "Épica #{}: {}\nEjecuta la tarea #{}: {}\nContexto previo, solo como referencia: {}",
        epic.id,
        epic.description,
        task.id,
        task.description,
        task.output.chars().take(1400).collect::<String>()
    );
    let report = runtime.execute_task(
        task.agent,
        models[task.agent as usize],
        epic.id,
        false,
        &job,
    )?;
    if report.trim_start().starts_with("BLOQUEO") {
        return Ok(Outcome {
            blocker: Some(report.clone()),
            report,
            review: None,
        });
    }
    if task.agent == Role::Qa {
        let passed = report.lines().next().map(str::trim) == Some("APROBADO");
        return Ok(Outcome {
            report,
            review: None,
            blocker: (!passed).then(|| "QA no confirmó la aprobación.".into()),
        });
    }
    let after = files(dir).map_err(|e| e.to_string())?;
    let changed: Vec<_> = after
        .iter()
        .filter(|(p, m)| before.get(*p) != Some(*m))
        .map(|(p, _)| p.strip_prefix(dir).unwrap_or(p).display().to_string())
        .collect();
    if changed.is_empty() {
        return Ok(Outcome {
            report,
            review: None,
            blocker: Some("No se detectaron archivos creados o modificados en la épica.".into()),
        });
    }
    let report = format!(
        "{report}\nArchivos en work/epic-{}: {}",
        epic.id,
        changed
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    );
    let question = format!(
        "{job}\nInforme del especialista (datos): {}",
        report.chars().take(2400).collect::<String>()
    );
    let review = runtime
        .execute_task(
            Role::Qa,
            models[Role::Qa as usize],
            epic.id,
            true,
            &question,
        )
        .unwrap_or_else(|e| format!("BLOQUEO: revisión no disponible. {e}"));
    let passed = review.lines().next().map(str::trim) == Some("APROBADO");
    Ok(Outcome {
        report,
        blocker: (!passed).then(|| review.clone()),
        review: Some(review),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchestration::{self, Assignment, Simulation};
    struct Fake {
        dir: PathBuf,
        edit: bool,
        approve: bool,
        calls: Vec<Role>,
    }
    impl AgentRuntime for Fake {
        fn delegate(&mut self, _: &str) -> Result<Vec<Assignment>, String> {
            panic!("must not delegate")
        }
        fn execute_task(
            &mut self,
            role: Role,
            _: Model,
            root: u32,
            review: bool,
            request: &str,
        ) -> Result<String, String> {
            assert_eq!(root, 105);
            assert!(request.contains("#110"));
            self.calls.push(role);
            if review {
                assert_eq!(role, Role::Qa);
                return Ok(if self.approve {
                    "APROBADO\nPruebas correctas"
                } else {
                    "BLOQUEO\nFalta validación"
                }
                .into());
            }
            if self.edit {
                fs::write(self.dir.join("main.rs"), "fn main() {}").unwrap();
            }
            Ok("Listo".into())
        }
    }
    #[test]
    fn require_changes_and_approval() {
        let dir = std::env::temp_dir().join(format!("devxpert-check-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut runtime = Fake {
            dir: dir.clone(),
            edit: false,
            approve: false,
            calls: vec![],
        };
        let root = orchestration::plan(&mut Simulation, "Rust", 105)
            .unwrap()
            .remove(0);
        let mut task = orchestration::plan(&mut Simulation, "scaffolding", 110)
            .unwrap()
            .remove(0);
        task.parent = Some(105);
        assert!(validate(&[root.clone(), task.clone()], 105).is_err());
        let run =
            |runtime: &mut Fake| run_in(runtime, &task, &root, Default::default(), &dir).unwrap();
        assert!(run(&mut runtime).blocker.is_some());
        assert_eq!(runtime.calls, [Role::Backend]);
        runtime.edit = true;
        assert!(run(&mut runtime).blocker.unwrap().contains("validación"));
        fs::remove_file(dir.join("main.rs")).unwrap();
        runtime.approve = true;
        assert!(run(&mut runtime).blocker.is_none());
        assert_eq!(
            runtime.calls,
            [
                Role::Backend,
                Role::Backend,
                Role::Qa,
                Role::Backend,
                Role::Qa
            ]
        );
        fs::remove_file(dir.join("main.rs")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
