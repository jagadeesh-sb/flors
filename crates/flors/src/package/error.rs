//! What can go wrong when building, loading or writing a package.

/// A refused value, a file MODFLOW 6 would reject, or a file-system failure.
#[derive(Debug)]
pub enum Error {
    /// No definition file has this component name.
    UnknownComponent(String),
    /// The component has no variable of this name; `valid` lists the names it has.
    UnknownVariable {
        component: String,
        name: String,
        valid: Vec<String>,
    },
    /// The name is a member of a record and cannot be set alone.
    RecordMember { component: String, name: String },
    /// The value does not fit the variable's type (`kind` in the definition file).
    WrongKind {
        component: String,
        name: String,
        kind: String,
    },
    /// The setter does not suit the variable's block, e.g. `set` for a period list;
    /// `hint` names the one that does.
    WrongBlock {
        component: String,
        name: String,
        block: String,
        hint: &'static str,
    },
    /// An input file MODFLOW 6 would not accept; `line` is one-based, 0 for the whole file.
    Parse {
        file: String,
        line: usize,
        msg: String,
    },
    /// Reading or writing a file failed.
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::UnknownComponent(c) => write!(f, "no MODFLOW 6 component called '{c}'"),
            Error::UnknownVariable {
                component,
                name,
                valid,
            } => {
                write!(
                    f,
                    "'{name}' is not a variable of {component}; valid: {}",
                    valid.join(", ")
                )
            }
            Error::RecordMember { component, name } => {
                write!(
                    f,
                    "'{name}' is part of a record in {component}; set the record instead"
                )
            }
            Error::WrongKind {
                component,
                name,
                kind,
            } => {
                write!(
                    f,
                    "'{name}' in {component} is a {kind}; the value given does not fit"
                )
            }
            Error::WrongBlock {
                component,
                name,
                block,
                hint,
            } => write!(f, "'{name}' in {component} is in block {block}; {hint}"),
            Error::Parse { file, line, msg } => write!(f, "{file}, line {line}: {msg}"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
