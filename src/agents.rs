#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Lead,
    Backend,
    Infra,
    Qa,
}
impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lead => "Team Lead",
            Self::Backend => "Backend Expert",
            Self::Infra => "Infrastructure Expert",
            Self::Qa => "QA & Security",
        }
    }
    pub fn proposal(self) -> &'static str {
        match self {
 Self::Backend=>"Define the API contract, validate inputs and cover success and error paths with integration tests.",
 Self::Infra=>"Compare managed containers against a small VM. Confirm budget and region before provisioning. No resources changed.",
 Self::Qa=>"Check authorization, invalid inputs and regression tests. Critical findings block release.",
 Self::Lead=>"Review specialist outputs and confirm acceptance criteria."
 }
    }
}
impl Role {
    pub const ALL: [Self; 4] = [Self::Lead, Self::Backend, Self::Infra, Self::Qa];
    pub fn tag(self) -> &'static str {
        match self {
            Self::Lead => "lead",
            Self::Backend => "backend",
            Self::Infra => "infra",
            Self::Qa => "qa",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "teamlead" | "team" => Some(Self::Lead),
            "infrastructure" | "infraestructura" => Some(Self::Infra),
            "security" => Some(Self::Qa),
            _ => Self::ALL.into_iter().find(|r| r.tag() == s),
        }
    }
}
