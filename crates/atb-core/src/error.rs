//! The error the shell-facing core APIs return. One type, so the CLI, the
//! local server and the desktop commands map it the same way.

/// A refusal the user can act on, or a filesystem failure.
#[derive(Debug)]
pub enum CoreError {
    /// An ambiguous row, a path outside `$HOME`, a file this build cannot edit.
    Refused(String),
    /// The filesystem said no.
    Io(std::io::Error),
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CoreError::Refused(message) => f.write_str(message),
            CoreError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<std::io::Error> for CoreError {
    fn from(error: std::io::Error) -> Self {
        CoreError::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use super::CoreError;
    use crate::edit::ShellError;

    /// A refusal stays a readable message; an io failure keeps the shell's one
    /// redacted shape.
    #[test]
    fn a_refusal_is_a_message_and_an_io_error_is_redacted() {
        assert!(matches!(
            ShellError::from(CoreError::Refused("x is outside".into())),
            ShellError::Message { .. }
        ));
        let ShellError::Io { detail } =
            ShellError::from(CoreError::Io(std::io::Error::other("sk-SENTINEL")))
        else {
            panic!("an io error stays an io error");
        };
        assert!(!detail.contains("sk-SENTINEL"), "{detail}");
    }
}
