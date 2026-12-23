//! Typed errors used across the cake crate.

/// Error returned when parsing an unknown sidebar route or popup name from a
/// string.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown route: {0}")]
pub struct ParseRouteError(pub String);

/// Error returned when loading or parsing the user configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The configuration file could not be read.
    #[error("failed to read config file: {0}")]
    Io(#[from] std::io::Error),
    /// The configuration file contains invalid TOML.
    #[error("failed to parse config: {0}")]
    Parse(#[from] toml::de::Error),
    /// The XDG directories could not be determined.
    #[error("failed to determine config directory: {0}")]
    Xdg(#[from] xdg::BaseDirectoriesError),
}
