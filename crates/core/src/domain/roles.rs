//! Roles de los pasos: instrucciones propias de Orchestator, adaptadas de
//! mattpocock/skills (MIT; ver `crates/core/roles/LICENSE-mattpocock-skills.md`).
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::ProjectId;
use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleKey {
    Interview,
    Research,
    Spec,
    Tickets,
    Implement,
    Review,
    Pr,
    Triage,
}

impl RoleKey {
    pub const ALL: [RoleKey; 8] = [
        RoleKey::Interview,
        RoleKey::Research,
        RoleKey::Spec,
        RoleKey::Tickets,
        RoleKey::Implement,
        RoleKey::Review,
        RoleKey::Pr,
        RoleKey::Triage,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RoleKey::Interview => "interview",
            RoleKey::Research => "research",
            RoleKey::Spec => "spec",
            RoleKey::Tickets => "tickets",
            RoleKey::Implement => "implement",
            RoleKey::Review => "review",
            RoleKey::Pr => "pr",
            RoleKey::Triage => "triage",
        }
    }
}

impl FromStr for RoleKey {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        RoleKey::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| CoreError::Validation(format!("rol desconocido: {s}")))
    }
}

/// Un rol del catálogo.
pub struct RoleDef {
    pub key: RoleKey,
    pub title: &'static str,
    /// Skills de mattpocock/skills de las que se adaptó.
    pub source: &'static str,
    /// Primer mensaje por defecto de los pasos con este rol.
    pub initial_prompt: &'static str,
    /// Instrucciones (Markdown); su primera línea es la atribución.
    pub body: &'static str,
}

/// Reglas de todos los roles; van delante de las instrucciones y no se editan.
pub const COMMON_RULES: &str = include_str!("../../roles/common.md");

/// `static` (no `const`): `role_def` devuelve referencias `'static` a sus elementos.
pub static ROLES: [RoleDef; 8] = [
    RoleDef {
        key: RoleKey::Interview,
        title: "Entrevista",
        source: "skills/productivity/grilling + skills/engineering/domain-modeling",
        initial_prompt: "Entrevístame sobre lo que quiero construir en este proyecto.",
        body: include_str!("../../roles/interview.md"),
    },
    RoleDef {
        key: RoleKey::Research,
        title: "Investigación",
        source: "skills/engineering/research",
        initial_prompt: "Investiga lo que haga falta para elegir las herramientas del proyecto. Si no está claro qué investigar, pregúntamelo.",
        body: include_str!("../../roles/research.md"),
    },
    RoleDef {
        key: RoleKey::Spec,
        title: "Spec",
        source: "skills/engineering/to-spec",
        initial_prompt: "Escribe la spec del proyecto a partir de sus documentos y guárdala como documento.",
        body: include_str!("../../roles/spec.md"),
    },
    RoleDef {
        key: RoleKey::Tickets,
        title: "Tickets",
        source: "skills/engineering/to-tickets",
        initial_prompt: "Divide la spec del proyecto en tareas.",
        body: include_str!("../../roles/tickets.md"),
    },
    RoleDef {
        key: RoleKey::Implement,
        title: "Implementar",
        source: "skills/engineering/implement + skills/engineering/tdd",
        initial_prompt: "Implementa la siguiente tarea lista.",
        body: include_str!("../../roles/implement.md"),
    },
    RoleDef {
        key: RoleKey::Review,
        title: "Revisión",
        source: "skills/engineering/code-review",
        initial_prompt: "Revisa la siguiente tarea pendiente de revisión.",
        body: include_str!("../../roles/review.md"),
    },
    RoleDef {
        key: RoleKey::Pr,
        title: "PR",
        source: "skills/engineering/pr",
        initial_prompt: "Abre el PR con el trabajo hecho.",
        body: include_str!("../../roles/pr.md"),
    },
    RoleDef {
        key: RoleKey::Triage,
        title: "Triage",
        source: "skills/engineering/triage",
        initial_prompt: "Haz el triage de las tareas en backlog.",
        body: include_str!("../../roles/triage.md"),
    },
];

pub fn role_def(key: RoleKey) -> &'static RoleDef {
    ROLES
        .iter()
        .find(|r| r.key == key)
        .expect("todos los roles están en ROLES")
}

/// Prompt de sistema de una sesión: las reglas comunes y, después, las instrucciones del rol.
pub fn compose_system_prompt(body: &str) -> String {
    format!("{}\n\n{body}", COMMON_RULES.trim_end())
}

/// Máximo de caracteres de unas instrucciones editadas.
pub const MAX_ROLE_CHARS: usize = 100_000;

/// Recorta las instrucciones editadas; vacías o de más de 100 000 caracteres es un error.
pub fn clean_role_body(raw: &str) -> CoreResult<String> {
    let body = raw.trim();
    if body.is_empty() {
        return Err(CoreError::Validation(
            "las instrucciones del rol no pueden estar vacías".into(),
        ));
    }
    if body.chars().count() > MAX_ROLE_CHARS {
        return Err(CoreError::Validation(format!(
            "las instrucciones del rol son demasiado largas (máx. {MAX_ROLE_CHARS} caracteres)"
        )));
    }
    Ok(body.to_string())
}

/// Un rol tal como lo ve un proyecto (para la UI).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleView {
    pub key: RoleKey,
    pub title: String,
    pub source: String,
    pub initial_prompt: String,
    /// Las del proyecto si las editó; si no, las del catálogo.
    pub body: String,
    pub customized: bool,
}

/// Instrucciones de un rol editadas en un proyecto.
#[derive(Debug, Clone, PartialEq)]
pub struct RolePrompt {
    pub project_id: ProjectId,
    pub role: RoleKey,
    pub body: String,
    pub updated_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_roundtrip_and_unknown_is_rejected() {
        for k in RoleKey::ALL {
            assert_eq!(k.as_str().parse::<RoleKey>().unwrap(), k);
            assert_eq!(
                serde_json::to_value(k).unwrap(),
                serde_json::Value::String(k.as_str().into())
            );
        }
        assert_eq!(
            "grill".parse::<RoleKey>(),
            Err(CoreError::Validation("rol desconocido: grill".into()))
        );
    }

    #[test]
    fn the_catalog_has_the_eight_roles_with_attribution() {
        let keys: Vec<RoleKey> = ROLES.iter().map(|r| r.key).collect();
        assert_eq!(keys, RoleKey::ALL.to_vec());
        for r in &ROLES {
            assert_eq!(
                r.body.lines().next().unwrap(),
                format!("Adaptado de mattpocock/skills (MIT): {}", r.source)
            );
            assert!(
                r.body.contains(&format!("# Rol: {}", r.title)),
                "{}",
                r.title
            );
            assert!(!r.initial_prompt.trim().is_empty());
            assert!(r.body.chars().count() <= MAX_ROLE_CHARS);
            for banned in ["Skill tool", "setup-matt-pocock-skills", "ready-for-agent"] {
                assert!(!r.body.contains(banned), "{} menciona {banned}", r.title);
            }
            assert_eq!(role_def(r.key).title, r.title);
        }
        assert!(COMMON_RULES.contains("get_context"));
        assert!(COMMON_RULES.contains("Tarea: <id>"));
    }

    #[test]
    fn the_system_prompt_puts_the_common_rules_first() {
        let p = compose_system_prompt("# Rol: X");
        assert!(p.starts_with(COMMON_RULES.trim_end()));
        assert!(p.ends_with("\n\n# Rol: X"));
    }

    #[test]
    fn role_bodies_are_trimmed_required_and_bounded() {
        assert_eq!(clean_role_body("  hola \n").unwrap(), "hola");
        assert_eq!(
            clean_role_body(" \n "),
            Err(CoreError::Validation(
                "las instrucciones del rol no pueden estar vacías".into()
            ))
        );
        assert!(clean_role_body(&"a".repeat(MAX_ROLE_CHARS)).is_ok());
        assert_eq!(
            clean_role_body(&"a".repeat(MAX_ROLE_CHARS + 1)),
            Err(CoreError::Validation(
                "las instrucciones del rol son demasiado largas (máx. 100000 caracteres)".into()
            ))
        );
    }
}
