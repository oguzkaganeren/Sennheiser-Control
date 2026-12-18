use serde::Serialize;

use crate::device::{HeadsetClient, HeadsetState, NoiseMode};
use crate::history::{compute_stats, load_history};
use crate::protocol::models::DeviceModel;
use crate::protocol::presets::{
    export_presets_json, import_presets_json, load_all_presets, match_preset,
    parse_autoeq_graphic_eq, resample_gains, save_custom_presets,
};
use crate::transport::rfcomm::{RfcommTransport, discover_bluetooth_devices};
use crate::transport::simulator::SimulatedTransport;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    Help,
    Status { json: bool },
    Anc { mode: NoiseMode },
    EqList,
    EqGet { json: bool },
    EqSet { preset: String },
    EqExport { path: Option<String> },
    EqImport { path: String },
    EqImportAutoEq { path: String, name: Option<String> },
    Bass { enabled: bool },
    Spatial { enabled: bool },
    BatteryHistory { json: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliOptions {
    pub command: CliCommand,
    pub simulate: Option<DeviceModel>,
}

#[derive(Debug, Serialize)]
struct StatusOutput {
    model: String,
    model_id: String,
    firmware: Option<String>,
    simulated: bool,
    transport: String,
    battery: Option<u8>,
    charging: bool,
    codec: String,
    noise_mode: String,
    anc_level: u8,
    transparency_level: u8,
    eq_preset: Option<String>,
    eq_gains: Vec<f32>,
    eq_labels: Vec<String>,
    bass_boost: bool,
    immersive_audio: bool,
    head_tracking: bool,
}

impl From<(&HeadsetState, Option<&str>)> for StatusOutput {
    fn from((state, matched_preset): (&HeadsetState, Option<&str>)) -> Self {
        Self {
            model: state.model.display_name().to_string(),
            model_id: state.model_id.clone(),
            firmware: state.firmware.map(|v| v.to_string()),
            simulated: state.simulated,
            transport: state.transport_info.clone(),
            battery: state.battery,
            charging: state.charging,
            codec: state.codec.label().to_string(),
            noise_mode: state.active_noise_mode().label().to_string(),
            anc_level: state.anc_level,
            transparency_level: state.transparency_level,
            eq_preset: matched_preset.map(ToOwned::to_owned),
            eq_gains: state.eq_gains.clone(),
            eq_labels: state.eq_labels.clone(),
            bass_boost: state.bass_boost,
            immersive_audio: state.immersive_audio,
            head_tracking: state.head_tracking,
        }
    }
}

#[derive(Debug, Serialize)]
struct EqOutput {
    preset: Option<String>,
    band_count: usize,
    labels: Vec<String>,
    gains: Vec<f32>,
}

pub fn print_help() {
    println!(
        "\
Sennheiser Control — Linux desktop controller & CLI (GAIA v3)

USAGE:
  sennheiser-control                      Launch the desktop GUI
  sennheiser-control <COMMAND> [OPTIONS]  Run a headless CLI command

COMMANDS:
  status [--json]                         Show connected headset status
  anc <adaptive|custom|transparency|off>  Switch noise control mode
  eq list                                 List built-in and custom EQ presets
  eq get [--json]                         Show active EQ gains and matched preset
  eq set <preset>                         Apply an EQ preset (case-insensitive)
  eq export [file]                        Export custom EQ presets as JSON
  eq import <file>                        Import EQ presets from a JSON file
  eq import-autoeq <file> [name]          Import an AutoEq GraphicEQ text profile
  bass <on|off>                           Toggle Bass Boost
  spatial <on|off>                        Toggle Immersive / Spatial Audio
  battery-history [--json]                Show recorded battery history & stats
  help                                    Show this help message

OPTIONS:
  --simulate <m5|mtw5|m4|accentum>        Run against a simulated headset
  -h, --help                              Show this help message"
    );
}

fn parse_model(raw: &str) -> Result<DeviceModel, String> {
    match raw.to_ascii_lowercase().as_str() {
        "m5" | "momentum5" | "momentum-5" => Ok(DeviceModel::Momentum5),
        "mtw5" | "tw5" | "momentum-tw5" => Ok(DeviceModel::MomentumTrueWireless5),
        "m4" | "momentum4" | "momentum-4" => Ok(DeviceModel::Momentum4),
        "accentum" | "accentum-plus" | "accentumplus" => Ok(DeviceModel::AccentumPlus),
        _ => Err(format!(
            "unknown simulator model '{raw}' (expected: m5, mtw5, m4, accentum)"
        )),
    }
}

fn parse_bool_toggle(raw: &str) -> Result<bool, String> {
    match raw.to_ascii_lowercase().as_str() {
        "on" | "true" | "1" | "enable" | "enabled" => Ok(true),
        "off" | "false" | "0" | "disable" | "disabled" => Ok(false),
        _ => Err(format!("expected 'on' or 'off', got '{raw}'")),
    }
}

fn parse_noise_mode(raw: &str) -> Result<NoiseMode, String> {
    match raw.to_ascii_lowercase().as_str() {
        "adaptive" | "adaptive-anc" => Ok(NoiseMode::AdaptiveAnc),
        "custom" | "custom-anc" | "anc" => Ok(NoiseMode::CustomAnc),
        "transparency" | "transparent" | "ambient" => Ok(NoiseMode::Transparency),
        "off" | "none" => Ok(NoiseMode::Off),
        _ => Err(format!(
            "unknown ANC mode '{raw}' (expected: adaptive, custom, transparency, off)"
        )),
    }
}

/// Parses CLI arguments. Returns `Ok(None)` when no arguments were passed (launch GUI).
pub fn parse_args(args: &[String]) -> Result<Option<CliOptions>, String> {
    if args.is_empty() {
        return Ok(None);
    }

    let mut simulate: Option<DeviceModel> = None;
    let mut positional: Vec<&str> = Vec::new();
    let mut json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                return Ok(Some(CliOptions {
                    command: CliCommand::Help,
                    simulate: None,
                }));
            }
            "--json" => json = true,
            "--simulate" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --simulate".into());
                };
                simulate = Some(parse_model(val)?);
                i += 1;
            }
            other => {
                if let Some(val) = other.strip_prefix("--simulate=") {
                    simulate = Some(parse_model(val)?);
                } else if other.starts_with('-') {
                    return Err(format!("unknown flag '{other}' (try --help)"));
                } else {
                    positional.push(other);
                }
            }
        }
        i += 1;
    }

    if positional.is_empty() {
        return Ok(None);
    }

    let command = match positional[0].to_ascii_lowercase().as_str() {
        "help" => CliCommand::Help,
        "status" => {
            if positional.len() > 1 {
                return Err(format!("unexpected argument '{}'", positional[1]));
            }
            CliCommand::Status { json }
        }
        "anc" => {
            let Some(mode_arg) = positional.get(1) else {
                return Err("missing mode for 'anc' (expected: adaptive, custom, transparency, off)".into());
            };
            CliCommand::Anc {
                mode: parse_noise_mode(mode_arg)?,
            }
        }
        "eq" => match positional.get(1).copied().map(str::to_ascii_lowercase).as_deref() {
            Some("list") => CliCommand::EqList,
            Some("get") => CliCommand::EqGet { json },
            Some("set") => {
                if positional.len() < 3 {
                    return Err("missing preset name for 'eq set'".into());
                }
                CliCommand::EqSet {
                    preset: positional[2..].join(" "),
                }
            }
            Some("export") => CliCommand::EqExport {
                path: positional.get(2).map(|s| (*s).to_string()),
            },
            Some("import") => {
                let Some(path) = positional.get(2) else {
                    return Err("missing file path for 'eq import'".into());
                };
                CliCommand::EqImport {
                    path: (*path).to_string(),
                }
            }
            Some("import-autoeq") => {
                let Some(path) = positional.get(2) else {
                    return Err("missing file path for 'eq import-autoeq'".into());
                };
                let name = if positional.len() > 3 {
                    Some(positional[3..].join(" "))
                } else {
                    None
                };
                CliCommand::EqImportAutoEq {
                    path: (*path).to_string(),
                    name,
                }
            }
            Some(other) => {
                return Err(format!(
                    "unknown eq subcommand '{other}' (expected: list, get, set, export, import, import-autoeq)"
                ));
            }
            None => return Err("missing eq subcommand (expected: list, get, set, export, import, import-autoeq)".into()),
        },
        "bass" => {
            let Some(val) = positional.get(1) else {
                return Err("missing value for 'bass' (expected: on, off)".into());
            };
            CliCommand::Bass {
                enabled: parse_bool_toggle(val)?,
            }
        }
        "spatial" => {
            let Some(val) = positional.get(1) else {
                return Err("missing value for 'spatial' (expected: on, off)".into());
            };
            CliCommand::Spatial {
                enabled: parse_bool_toggle(val)?,
            }
        }
        "battery-history" => CliCommand::BatteryHistory { json },
        other => return Err(format!("unknown command '{other}' (try --help)")),
    };

    Ok(Some(CliOptions { command, simulate }))
}

fn connect_cli_client(simulate: Option<DeviceModel>) -> Result<(HeadsetClient, HeadsetState), String> {
    if let Some(model) = simulate {
        let mut client = HeadsetClient::new(Box::new(SimulatedTransport::for_model(model)));
        let state = client
            .read_full_state()
            .map_err(|e| format!("simulator error: {e}"))?;
        return Ok((client, state));
    }

    let discovered = discover_bluetooth_devices();
    let Some(dev) = discovered
        .iter()
        .find(|d| d.connected && d.is_likely_sennheiser)
    else {
        return Err(
            "no connected Sennheiser Bluetooth headset found (use --simulate m5 to test)".into(),
        );
    };

    let transport = RfcommTransport::connect(&dev.mac)
        .map_err(|e| format!("failed to connect to {} ({}): {e}", dev.name, dev.mac))?;
    let mut client = HeadsetClient::new(Box::new(transport));
    let state = client
        .read_full_state()
        .map_err(|e| format!("failed to read headset state: {e}"))?;
    Ok((client, state))
}

pub fn run(opts: CliOptions) -> Result<(), String> {
    if matches!(opts.command, CliCommand::Help) {
        print_help();
        return Ok(());
    }

    if matches!(opts.command, CliCommand::EqList) {
        for preset in load_all_presets() {
            let tag = if preset.builtin { "builtin" } else { "custom" };
            let gains = preset
                .gains
                .iter()
                .map(|g| format!("{g:+.1}"))
                .collect::<Vec<_>>()
                .join("  ");
            println!("{:<14} [{}]  {}", preset.name, tag, gains);
        }
        return Ok(());
    }

    match &opts.command {
        CliCommand::EqExport { path } => {
            let presets = load_all_presets();
            let json =
                export_presets_json(&presets, false).map_err(|e| format!("export failed: {e}"))?;
            if let Some(p) = path {
                std::fs::write(p, json).map_err(|e| format!("could not write '{p}': {e}"))?;
                println!("Exported custom presets -> {p}");
            } else {
                println!("{json}");
            }
            return Ok(());
        }
        CliCommand::EqImport { path } => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("could not read '{path}': {e}"))?;
            let mut presets = load_all_presets();
            let added = import_presets_json(&mut presets, &text)?;
            save_custom_presets(&presets).map_err(|e| format!("could not save presets: {e}"))?;
            println!("Imported {added} new preset(s) from {path}");
            return Ok(());
        }
        CliCommand::EqImportAutoEq { path, name } => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("could not read '{path}': {e}"))?;
            let preset_name = name.clone().unwrap_or_else(|| {
                std::path::Path::new(path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("AutoEq")
                    .to_string()
            });
            let preset = parse_autoeq_graphic_eq(&preset_name, &text, 5)?;
            let mut presets = load_all_presets();
            if presets
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&preset.name))
            {
                return Err(format!("preset '{}' already exists", preset.name));
            }
            println!(
                "Imported AutoEq preset '{}' -> {:?}",
                preset.name, preset.gains
            );
            presets.push(preset);
            save_custom_presets(&presets).map_err(|e| format!("could not save presets: {e}"))?;
            return Ok(());
        }
        CliCommand::BatteryHistory { json } => {
            let samples = load_history();
            let stats = compute_stats(&samples);
            if *json {
                let payload = serde_json::json!({
                    "stats": stats,
                    "samples": samples,
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
                );
            } else if samples.is_empty() {
                println!("No battery history recorded yet.");
            } else {
                println!("Battery History ({} samples)", stats.sample_count);
                if let Some(latest) = stats.latest_battery {
                    println!("  Latest   : {latest}%");
                }
                if let (Some(min), Some(max)) = (stats.min_battery, stats.max_battery) {
                    println!("  Range    : {min}% - {max}%");
                }
                if let Some(rate) = stats.drain_pct_per_hour {
                    println!("  Drain    : {rate:.1}% / hour");
                }
                if let Some(eta) = stats.estimated_hours_left {
                    println!("  ETA Left : ~{eta:.1} hours");
                }
            }
            return Ok(());
        }
        _ => {}
    }

    let (mut client, state) = connect_cli_client(opts.simulate)?;
    let presets = load_all_presets();

    match opts.command {
        CliCommand::Status { json } => {
            let matched = match_preset(&presets, &state.eq_gains);
            if json {
                let out = StatusOutput::from((&state, matched));
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?
                );
            } else {
                let fw = state
                    .firmware
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "unknown".into());
                let bat = state
                    .battery
                    .map(|b| {
                        if state.charging {
                            format!("{b}% (charging)")
                        } else {
                            format!("{b}%")
                        }
                    })
                    .unwrap_or_else(|| "unknown".into());
                let sim_tag = if state.simulated { " [simulated]" } else { "" };
                println!("{}{}", state.model.display_name(), sim_tag);
                println!("  Model ID : {}", state.model_id);
                println!("  Firmware : {}", fw);
                println!("  Battery  : {}", bat);
                println!("  Codec    : {}", state.codec.label());
                println!("  ANC Mode : {}", state.active_noise_mode().label());
                println!(
                    "  EQ       : {}",
                    matched.unwrap_or("Custom")
                );
                println!(
                    "  Bass Boost: {}",
                    if state.bass_boost { "On" } else { "Off" }
                );
                if state.capabilities.spatial_audio {
                    println!(
                        "  Spatial  : {}",
                        if state.immersive_audio { "On" } else { "Off" }
                    );
                }
            }
        }
        CliCommand::Anc { mode } => {
            client
                .set_noise_mode(mode, &state.anc_modes)
                .map_err(|e| format!("failed to set ANC mode: {e}"))?;
            println!("Noise Control -> {}", mode.label());
        }
        CliCommand::EqGet { json } => {
            let matched = match_preset(&presets, &state.eq_gains);
            if json {
                let out = EqOutput {
                    preset: matched.map(ToOwned::to_owned),
                    band_count: state.eq_config.band_count,
                    labels: state.eq_labels.clone(),
                    gains: state.eq_gains.clone(),
                };
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?
                );
            } else {
                println!("Preset: {}", matched.unwrap_or("Custom"));
                for (label, gain) in state.eq_labels.iter().zip(state.eq_gains.iter()) {
                    println!("  {:<8} {:+.1} dB", label, gain);
                }
            }
        }
        CliCommand::EqSet { preset: name } => {
            let Some(found) = presets
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(&name))
            else {
                return Err(format!(
                    "preset '{name}' not found (run 'sennheiser-control eq list')"
                ));
            };
            let gains = resample_gains(&found.gains, state.eq_config.band_count);
            client
                .apply_eq_curve(&gains)
                .map_err(|e| format!("failed to apply EQ preset: {e}"))?;
            println!("EQ preset -> {}", found.name);
        }
        CliCommand::Bass { enabled } => {
            client
                .set_bass_boost(enabled)
                .map_err(|e| format!("failed to set Bass Boost: {e}"))?;
            println!("Bass Boost -> {}", if enabled { "On" } else { "Off" });
        }
        CliCommand::Spatial { enabled } => {
            if !state.capabilities.spatial_audio {
                return Err(format!(
                    "Immersive / Spatial Audio is not supported on {}",
                    state.model.display_name()
                ));
            }
            client
                .set_immersive_audio(enabled)
                .map_err(|e| format!("failed to set Spatial Audio: {e}"))?;
            println!("Spatial Audio -> {}", if enabled { "On" } else { "Off" });
        }
        CliCommand::Help
        | CliCommand::EqList
        | CliCommand::EqExport { .. }
        | CliCommand::EqImport { .. }
        | CliCommand::EqImportAutoEq { .. }
        | CliCommand::BatteryHistory { .. } => unreachable!(),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn empty_args_launches_gui() {
        assert_eq!(parse_args(&[]).unwrap(), None);
    }

    #[test]
    fn parses_status_json_with_simulator() {
        let opts = parse_args(&args(&["status", "--json", "--simulate", "m5"]))
            .unwrap()
            .unwrap();
        assert_eq!(opts.command, CliCommand::Status { json: true });
        assert_eq!(opts.simulate, Some(DeviceModel::Momentum5));
    }

    #[test]
    fn parses_anc_and_eq_set() {
        let anc = parse_args(&args(&["anc", "transparency"])).unwrap().unwrap();
        assert_eq!(
            anc.command,
            CliCommand::Anc {
                mode: NoiseMode::Transparency
            }
        );

        let eq = parse_args(&args(&["eq", "set", "Hip-Hop"])).unwrap().unwrap();
        assert_eq!(
            eq.command,
            CliCommand::EqSet {
                preset: "Hip-Hop".into()
            }
        );
    }

    #[test]
    fn parses_bass_and_spatial_toggles() {
        let bass = parse_args(&args(&["bass", "on"])).unwrap().unwrap();
        assert_eq!(bass.command, CliCommand::Bass { enabled: true });

        let spatial = parse_args(&args(&["spatial", "off"])).unwrap().unwrap();
        assert_eq!(spatial.command, CliCommand::Spatial { enabled: false });
    }

    #[test]
    fn rejects_invalid_flags_and_modes() {
        assert!(parse_args(&args(&["--unknown"])).is_err());
        assert!(parse_args(&args(&["anc", "turbo"])).is_err());
        assert!(parse_args(&args(&["bass", "maybe"])).is_err());
    }
}
