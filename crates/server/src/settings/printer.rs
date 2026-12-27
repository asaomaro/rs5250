//! Saved printer routes choose format and confirmation; physical output policy is separate.
use super::{DevicePattern, Session, SessionKind, SettingsError, System};
use serde::{Deserialize, Serialize};
use std::{num::NonZeroUsize, time::Duration};
use ts5250_scs::model::ScsLimits;
use ts5250_tn5250::{
    printer::{client::PrinterOutputPolicy, connection::PrinterOptions, job::PrinterDecoder},
    telnet::device_name::DeviceNameGenerator,
    terminal_type::printer_declaration,
};

const MAX_JOB_BYTES: NonZeroUsize = NonZeroUsize::new(1024 * 1024).unwrap();
pub(crate) const SCS_LIMITS: ScsLimits = ScsLimits {
    max_input_bytes: MAX_JOB_BYTES.get(),
    max_pages: 128,
    max_materialized_cells: 131_072,
    max_recorded_glyphs: 131_072,
    max_decor_records: 16_384,
    max_row_slots: 16_384,
    max_output_text_bytes: 1024 * 1024,
    max_html_bytes: 4 * 1024 * 1024,
};

/// Hold the host's EOJ response only when the operator requests an explicit judgment.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrinterOutputMode {
    #[default]
    Capture,
    Confirm,
}

/// Choices safe to store in both shared and personal configurations.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedPrinterOptions {
    #[serde(default)]
    pub output_mode: PrinterOutputMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_font_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_font_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_pdf_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_print: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_print_printer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rescue_action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name_retry: Option<bool>,
}

impl Session {
    pub(crate) fn printer_spec(
        &self,
        system: &System,
    ) -> Result<Option<(PrinterOptions, PrinterOutputPolicy)>, SettingsError> {
        if self.kind != SessionKind::Printer {
            return if self.printer_options.is_some() {
                Err(SettingsError::InvalidPrinterOptions)
            } else {
                Ok(None)
            };
        }
        let configured = self.printer_options.as_ref();
        let ccsid = self
            .ccsid
            .map(|ccsid| u32::from(ccsid.get()))
            .or(system.spool_ccsid)
            .or(system.ccsid)
            .unwrap_or(37);
        let mut native = PrinterOptions::new(ccsid);
        native.max_job_bytes = MAX_JOB_BYTES;
        native.scs_limits = SCS_LIMITS;
        native.device_environment.printer = true;
        native.device_name = self
            .device
            .as_ref()
            .map(DevicePattern::as_str)
            .map(|name| name.encode_utf16().collect());
        if let Some(pattern) = &native.device_name {
            DeviceNameGenerator::new(
                pattern.clone(),
                native.device_environment.clone(),
                native.wire_limits,
            )
            .map_err(|_| SettingsError::InvalidDevicePattern)?;
        }
        native.transform_to = configured
            .and_then(|options| options.transform_to.as_deref())
            .map(transform_model)
            .transpose()?;
        if native.transform_to.is_none() {
            PrinterDecoder::scs(ccsid, SCS_LIMITS)
                .map_err(|_| SettingsError::InvalidPrinterOptions)?;
        }
        printer_declaration(ccsid, native.transform_to.as_deref(), &native.wire_limits)
            .map_err(|_| SettingsError::InvalidPrinterOptions)?;

        let output = match configured.map_or_else(PrinterOutputMode::default, |v| v.output_mode) {
            PrinterOutputMode::Capture => PrinterOutputPolicy::Capture,
            PrinterOutputMode::Confirm => PrinterOutputPolicy::Confirm {
                timeout: Duration::from_secs(120),
                max_held_events: const { NonZeroUsize::new(16).unwrap() },
                max_held_bytes: MAX_JOB_BYTES,
            },
        };
        Ok(Some((native, output)))
    }
}

fn transform_model(value: &str) -> Result<Vec<u16>, SettingsError> {
    // The native declaration strips ACS's underscore label suffix. Store the identifier itself.
    if !(2..=32).contains(&value.len())
        || !value.starts_with('*')
        || !value[1..]
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
    {
        return Err(SettingsError::InvalidPrinterOptions);
    }
    Ok(value.encode_utf16().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_plan_uses_bounded_capture_and_confirmation() {
        let mut system: System = serde_json::from_value(serde_json::json!({
            "id": "ibm-i",
            "label": "IBM i",
            "endpoint": {"host": "127.0.0.1", "port": 23, "security": "plaintext"}
        }))
        .unwrap();
        let mut route: Session = serde_json::from_value(serde_json::json!({
            "id":"print", "label":"Print", "system":"ibm-i", "kind":"printer"
        }))
        .unwrap();
        let (options, policy) = route.printer_spec(&system).unwrap().unwrap();
        assert!(matches!(policy, PrinterOutputPolicy::Capture));
        assert_eq!(options.ccsid, 37);
        assert!(options.transform_to.is_none());
        assert_eq!(options.max_job_bytes.get(), 1024 * 1024);
        assert_eq!(options.scs_limits.max_html_bytes, 4 * 1024 * 1024);
        system.ccsid = Some(5035);
        let (options, _) = route.printer_spec(&system).unwrap().unwrap();
        assert_eq!(options.ccsid, 5035);
        system.spool_ccsid = Some(5026);
        let (options, _) = route.printer_spec(&system).unwrap().unwrap();
        assert_eq!(options.ccsid, 5026);
        route.printer_options = Some(SavedPrinterOptions {
            output_mode: PrinterOutputMode::Confirm,
            transform_to: Some("*HP4".into()),
            ..SavedPrinterOptions::default()
        });
        let (options, policy) = route.printer_spec(&system).unwrap().unwrap();
        assert_eq!(
            options.transform_to.as_deref(),
            Some("*HP4".encode_utf16().collect::<Vec<_>>().as_slice())
        );
        assert!(matches!(policy, PrinterOutputPolicy::Confirm {
            timeout,
            max_held_events,
            max_held_bytes,
        } if timeout == Duration::from_secs(120)
            && max_held_events.get() == 16
            && max_held_bytes.get() == 1024 * 1024));
    }
}
