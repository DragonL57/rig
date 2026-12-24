use std::fmt;

#[derive(Debug)]
pub enum RigError {
    Config(String),
    Io {
        context: String,
        source: std::io::Error,
    },
    Json {
        context: String,
        source: serde_json::Error,
    },
    Model(String),
    Workflow(String),
    Observe(String),
    Role(String),
}

pub type Result<T> = std::result::Result<T, RigError>;

impl RigError {
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        RigError::Io {
            context: context.into(),
            source,
        }
    }

    pub fn json(context: impl Into<String>, source: serde_json::Error) -> Self {
        RigError::Json {
            context: context.into(),
            source,
        }
    }

    /// Workflow vetoes exit 2 so a rejected mark is distinct from a plain failure.
    pub fn exit_code(&self) -> i32 {
        match self {
            RigError::Workflow(_) => 2,
            _ => 1,
        }
    }
}

impl fmt::Display for RigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RigError::Config(message) => write!(f, "{message}"),
            RigError::Io { context, source } => write!(f, "{context}: {source}"),
            RigError::Json { context, source } => write!(f, "{context}: {source}"),
            RigError::Model(message) => write!(f, "model: {message}"),
            RigError::Workflow(message) => write!(f, "workflow: {message}"),
            RigError::Observe(message) => write!(f, "observe: {message}"),
            RigError::Role(message) => write!(f, "role: {message}"),

        }
    }
}

impl std::error::Error for RigError {}
