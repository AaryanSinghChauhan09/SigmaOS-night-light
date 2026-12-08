#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-night-light: real night-light control via `gsettings`.
//!
//! Drives the GNOME SettingsDaemon color plugin schema
//! `org.gnome.settings-daemon.plugins.color` — the same backend
//! GNOME Control Center's Night Light panel writes to:
//! `night-light-enabled`, `night-light-schedule-automatic`,
//! `night-light-temperature` (1000–6500 K),
//! `night-light-schedule-from`/`-to` (`HH:MM`). The gsettings binary
//! is env-overridable (`SIGMAOS_GSETTINGS`) for tests.

use std::fmt;
use std::process::Command;

#[derive(Debug)]
pub enum NightLightError {
    Backend { tool: &'static str, stderr: String },
    InvalidTemperature(u32),
    InvalidTime(String),
    SchemaMissing,
}

impl fmt::Display for NightLightError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Backend { stderr, .. } => write!(f, "gsettings: {}", stderr.trim()),
            Self::InvalidTemperature(t) => {
                write!(f, "temperature {t}K outside 1000–6500")
            }
            Self::InvalidTime(t) => write!(f, "invalid time {t:?} (want HH:MM)"),
            Self::SchemaMissing => write!(f, "GNOME color schema not installed"),
        }
    }
}

impl std::error::Error for NightLightError {}

/// GNOME SettingsDaemon color plugin schema.
pub const SCHEMA: &str = "org.gnome.settings-daemon.plugins.color";

/// Snapshot of night-light settings.
#[derive(Debug, Clone, PartialEq)]
pub struct NightLightStatus {
    /// `night-light-enabled`.
    pub enabled: bool,
    /// `night-light-schedule-automatic` (sunrise/sunset schedule).
    pub automatic: bool,
    /// `night-light-temperature` in kelvin.
    pub temperature: u32,
    /// `night-light-schedule-from` (`HH:MM`).
    pub schedule_from: String,
    /// `night-light-schedule-to` (`HH:MM`).
    pub schedule_to: String,
}

/// Validate `HH:MM` 24-hour time.
pub fn validate_time(t: &str) -> Result<(), NightLightError> {
    let parts: Vec<&str> = t.split(':').collect();
    if parts.len() != 2 {
        return Err(NightLightError::InvalidTime(t.to_string()));
    }
    let h: u32 = parts[0]
        .parse()
        .map_err(|_| NightLightError::InvalidTime(t.to_string()))?;
    let m: u32 = parts[1]
        .parse()
        .map_err(|_| NightLightError::InvalidTime(t.to_string()))?;
    if h > 23 || m > 59 || parts[0].len() != 2 || parts[1].len() != 2 {
        return Err(NightLightError::InvalidTime(t.to_string()));
    }
    Ok(())
}

/// Validate color temperature (GNOME allows 1000–6500 K).
pub fn validate_temperature(k: u32) -> Result<(), NightLightError> {
    if (1000..=6500).contains(&k) {
        Ok(())
    } else {
        Err(NightLightError::InvalidTemperature(k))
    }
}

/// Night-light backend over gsettings.
pub struct NightLight {
    gsettings: String,
}

impl NightLight {
    pub fn new() -> Self {
        Self {
            gsettings: std::env::var("SIGMAOS_GSETTINGS").unwrap_or_else(|_| "gsettings".into()),
        }
    }

    /// Run `gsettings <verb> SCHEMA [KEY] [VALUE]`.
    fn gs(&self, verb: &str, rest: &[&str]) -> Result<String, NightLightError> {
        let mut full: Vec<&str> = vec![verb, SCHEMA];
        full.extend_from_slice(rest);
        let out = Command::new(&self.gsettings)
            .args(&full)
            .output()
            .map_err(|_| NightLightError::Backend {
                tool: "gsettings",
                stderr: "not found".into(),
            })?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        if !out.status.success() {
            let err = if stderr.is_empty() { stdout } else { stderr };
            if err.contains("No such schema") || err.contains("not installed") {
                return Err(NightLightError::SchemaMissing);
            }
            return Err(NightLightError::Backend {
                tool: "gsettings",
                stderr: err,
            });
        }
        Ok(stdout.trim().to_string())
    }

    fn gs_get(&self, key: &str) -> Result<String, NightLightError> {
        self.gs("get", &[key])
    }

    fn gs_set(&self, key: &str, value: &str) -> Result<(), NightLightError> {
        self.gs("set", &[key, value])?;
        Ok(())
    }

    /// Whether the GNOME color schema is available.
    pub fn available(&self) -> bool {
        Command::new(&self.gsettings)
            .args(["list-schemas"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains(SCHEMA))
            .unwrap_or(false)
    }

    /// Read all night-light settings.
    pub fn status(&self) -> Result<NightLightStatus, NightLightError> {
        Ok(NightLightStatus {
            enabled: parse_gvariant_bool(&self.gs_get("night-light-enabled")?),
            automatic: parse_gvariant_bool(&self.gs_get("night-light-schedule-automatic")?),
            temperature: parse_gvariant_uint(&self.gs_get("night-light-temperature")?)?,
            schedule_from: parse_gvariant_string(&self.gs_get("night-light-schedule-from")?)?,
            schedule_to: parse_gvariant_string(&self.gs_get("night-light-schedule-to")?)?,
        })
    }

    /// Enable/disable night light.
    pub fn set_enabled(&self, on: bool) -> Result<(), NightLightError> {
        self.gs_set("night-light-enabled", if on { "true" } else { "false" })
    }

    /// Toggle automatic sunrise/sunset schedule.
    pub fn set_automatic(&self, on: bool) -> Result<(), NightLightError> {
        self.gs_set(
            "night-light-schedule-automatic",
            if on { "true" } else { "false" },
        )
    }

    /// Set color temperature in kelvin (1000–6500).
    pub fn set_temperature(&self, kelvin: u32) -> Result<(), NightLightError> {
        validate_temperature(kelvin)?;
        self.gs_set("night-light-temperature", &kelvin.to_string())
    }

    /// Set manual schedule window (`HH:MM` pair).
    pub fn set_schedule(&self, from: &str, to: &str) -> Result<(), NightLightError> {
        validate_time(from)?;
        validate_time(to)?;
        self.gs_set("night-light-schedule-from", &format!("'{from}'"))?;
        self.gs_set("night-light-schedule-to", &format!("'{to}'"))
    }
}

impl Default for NightLight {
    fn default() -> Self {
        Self::new()
    }
}

/// Parse gsettings bool output (`true`/`false`).
fn parse_gvariant_bool(s: &str) -> bool {
    s.trim() == "true"
}

/// Parse gsettings uint output (`uint32 3400` or `3400`).
fn parse_gvariant_uint(s: &str) -> Result<u32, NightLightError> {
    // gsettings prints typed values like "uint32 3400" — take last token.
    let num = s.split_whitespace().last().unwrap_or(s.trim());
    num.parse().map_err(|_| NightLightError::Backend {
        tool: "gsettings",
        stderr: format!("cannot parse uint from {s:?}"),
    })
}

/// Parse gsettings string output (`'HH:MM'` → `HH:MM`).
fn parse_gvariant_string(s: &str) -> Result<String, NightLightError> {
    let t = s.trim();
    if let Some(inner) = t.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        Ok(inner.to_string())
    } else {
        Ok(t.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_time() {
        assert!(validate_time("22:30").is_ok());
        assert!(validate_time("06:00").is_ok());
        assert!(validate_time("24:00").is_err());
        assert!(validate_time("9:00").is_err()); // needs zero-pad
        assert!(validate_time("12:60").is_err());
        assert!(validate_time("noon").is_err());
    }

    #[test]
    fn test_validate_temperature() {
        assert!(validate_temperature(3000).is_ok());
        assert!(validate_temperature(6500).is_ok());
        assert!(validate_temperature(999).is_err());
        assert!(validate_temperature(7000).is_err());
    }

    #[test]
    fn test_parse_gvariant() {
        assert!(parse_gvariant_bool("true"));
        assert!(!parse_gvariant_bool("false"));
        assert_eq!(parse_gvariant_uint("3400").unwrap(), 3400);
        assert_eq!(parse_gvariant_string("'22:30'").unwrap(), "22:30");
        assert_eq!(parse_gvariant_string("plain").unwrap(), "plain");
    }

    #[test]
    fn test_status_with_stub_gsettings() {
        let dir = std::env::temp_dir().join(format!("sigmaos-nl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stub = dir.join("gsettings");
        std::fs::write(
            &stub,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             *night-light-enabled*) echo false;;\n\
             *schedule-automatic*) echo true;;\n\
             *temperature*) echo uint32 3400;;\n\
             *schedule-from*) echo '22:00';;\n\
             *schedule-to*) echo '06:30';;\n\
             *list-schemas*) echo org.gnome.settings-daemon.plugins.color;;\n\
             *) exit 0;;\n\
             esac\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let nl = NightLight {
            gsettings: stub.to_string_lossy().into_owned(),
        };
        assert!(nl.available());
        let st = nl.status().unwrap();
        assert!(!st.enabled);
        assert!(st.automatic);
        assert_eq!(st.temperature, 3400);
        assert_eq!(st.schedule_from, "22:00");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
