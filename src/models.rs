use crate::agents::Role;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    Backlog,
    InProgress,
    Blocked,
    Done,
}

impl TaskStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Backlog => "Backlog",
            Self::InProgress => "In progress",
            Self::Blocked => "Blocked",
            Self::Done => "Done",
        }
    }

    /// User-facing label for a completed item. Keep `label` plain for storage
    /// and prompt protocols; use this in the UI where success should stand out.
    pub fn ui_label(self) -> &'static str {
        match self {
            Self::Done => "✅ Done",
            _ => self.label(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: u32,
    /// None denotes a top-level epic. Subtasks always reference an epic ID.
    pub parent: Option<u32>,
    pub title: String,
    pub description: String,
    pub agent: Role,
    pub status: TaskStatus,
    pub progress: u8,
    pub output: String,
    pub blocked_reason: Option<String>,
}

impl Task {
    pub fn display_title(&self) -> String {
        let label = if self.title.starts_with(&format!("{} · ", self.agent.name())) {
            &self.description
        } else {
            &self.title
        };
        let mut chars = label.chars();
        let mut title: String = chars.by_ref().take(90).collect();
        if chars.next().is_some() {
            title.push('…')
        }
        title
    }
}
