//! Configuration loader for cake.
//!
//! Reads `~/.config/cake/config.toml` and parses it with `serde` + `toml`.
//! Missing files fall back to defaults.
//!
//! The configuration may be either flat:
//!
//! ```toml
//! calendar_profile = "default"
//! ```
//!
//! or grouped under `[general]`:
//!
//! ```toml
//! [general]
//! calendar_profile = "default"
//! ```

use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};

use crate::error::ConfigError;

#[derive(Clone, Debug, Serialize)]
pub struct Config {
    /// Optional vdirsyncer profile used by the calendar popover.
    pub calendar_profile: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            calendar_profile: "default".to_string(),
        }
    }
}

impl<'de> Deserialize<'de> for Config {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        use serde::de::{self, MapAccess, Visitor};
        use std::fmt;

        struct ConfigVisitor;

        impl<'de> Visitor<'de> for ConfigVisitor {
            type Value = Config;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a TOML config with optional calendar_profile")
            }

            fn visit_map<M>(self, mut map: M) -> Result<Config, M::Error>
            where
                M: MapAccess<'de>,
            {
                let mut profile: Option<String> = None;
                let mut saw_general: Option<Config> = None;

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "calendar_profile" => {
                            if profile.is_some() {
                                return Err(de::Error::duplicate_field("calendar_profile"));
                            }
                            profile = Some(map.next_value()?);
                        }
                        "general" => {
                            if saw_general.is_some() {
                                return Err(de::Error::duplicate_field("general"));
                            }
                            saw_general = Some(map.next_value()?);
                        }
                        _ => {
                            let _: toml::Value = map.next_value()?;
                        }
                    }
                }

                if let Some(general) = saw_general {
                    if profile.is_some() {
                        return Err(de::Error::custom(
                            "calendar_profile cannot be set both at top level and under [general]",
                        ));
                    }
                    Ok(general)
                } else {
                    Ok(Config {
                        calendar_profile: profile.unwrap_or_else(|| "default".to_string()),
                    })
                }
            }
        }

        deserializer.deserialize_map(ConfigVisitor)
    }
}

impl Config {
    /// `~/.config/cake/config.toml`. Missing file => defaults.
    pub fn load() -> Result<Self, ConfigError> {
        let path = path()?;
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(&path)?;
        Self::parse(&raw)
    }

    /// Parse a TOML configuration string.
    pub fn parse(raw: &str) -> Result<Self, ConfigError> {
        toml::from_str(raw).map_err(Into::into)
    }
}

fn path() -> Result<PathBuf, ConfigError> {
    let xdg = xdg::BaseDirectories::with_prefix("cake")?;
    Ok(xdg.get_config_file("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config() {
        let cfg = Config::default();
        assert_eq!(cfg.calendar_profile, "default");
    }

    #[test]
    fn parse_empty() {
        let cfg = Config::parse("").unwrap();
        assert_eq!(cfg.calendar_profile, "default");
    }

    #[test]
    fn parse_calendar_profile() {
        let cfg = Config::parse(r#"calendar_profile = "work""#).unwrap();
        assert_eq!(cfg.calendar_profile, "work");
    }

    #[test]
    fn parse_general_section() {
        let cfg = Config::parse(
            r#"
[general]
calendar_profile = "personal"
"#,
        )
        .unwrap();
        assert_eq!(cfg.calendar_profile, "personal");
    }
}
