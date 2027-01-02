use std::io::Write as _;
use std::thread;
use std::time::Duration;

use serde::Serialize;

use crate::device::{HeadsetClient, HeadsetState, NoiseMode};
use crate::history::{compute_stats, export_csv, load_history};
use crate::protocol::models::DeviceModel;
use crate::protocol::presets::{
    delete_custom_preset, export_presets_json, import_presets_json, load_all_presets, match_preset,
    parse_autoeq_graphic_eq, resample_gains, save_custom_presets, upsert_custom_preset,
};
use crate::settings::{
    apply_headset_backup, export_backup_json, is_autostart_enabled, load_settings,
    parse_backup_json, restore_local_backup, set_autostart,
};
use crate::transport::rfcomm::{RfcommTransport, discover_bluetooth_devices};
use crate::transport::simulator::SimulatedTransport;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    Help,
    Version,
    Devices { json: bool },
    Status {
        json: bool,
        waybar: bool,
        watch_secs: Option<u64>,
    },
    Anc { mode: NoiseMode },
    AncCycle,
    AncLevel { level: u8 },
    TransparencyLevel { level: u8 },
    Shortcuts,
    EqList { json: bool },
    EqGet { json: bool },
    EqSet { preset: String },
    EqSave { preset: String, force: bool },
    EqDelete { preset: String },
    EqExport { path: Option<String> },
    EqImport { path: String },
    EqImportAutoEq { path: String, name: Option<String> },
    Bass { enabled: bool },
    Spatial { enabled: bool },
    BatteryHistory { json: bool, csv: bool },
    BackupExport { path: Option<String> },
    BackupImport { path: String },
    Autostart { action: AutostartAction },
    Completions { shell: ShellKind },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Bash,
    Zsh,
    Fish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartAction {
    Enable,
    Disable,
    Status,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliOptions {
    pub command: CliCommand,
    pub simulate: Option<DeviceModel>,
}

#[derive(Debug, Serialize)]
pub struct StatusOutput {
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
struct WaybarOutput {
    text: String,
    tooltip: String,
    class: String,
    percentage: u8,
}

fn format_waybar_output(state: &HeadsetState, matched_preset: Option<&str>) -> WaybarOutput {
    let pct = state.battery.unwrap_or(0);
    let bat_label = state
        .battery
        .map(|b| if state.charging { format!("{b}% ⚡") } else { format!("{b}%") })
        .unwrap_or_else(|| "—".into());
    let mode = state.active_noise_mode();
    let mode_short = match mode {
        NoiseMode::AdaptiveAnc => "ANC",
        NoiseMode::CustomAnc => "ANC*",
        NoiseMode::Transparency => "TR",
        NoiseMode::Off => "OFF",
    };
    let class = if !state.connected {
        "disconnected"
    } else if state.charging {
        "charging"
    } else if pct <= 20 {
        "low"
    } else {
        match mode {
            NoiseMode::AdaptiveAnc | NoiseMode::CustomAnc => "anc",
            NoiseMode::Transparency => "transparency",
            NoiseMode::Off => "off",
        }
    };
    let icon = if state.charging { "󰂄" } else { "󰋋" };
    let text = format!("{icon} {bat_label} · {mode_short}");
    let tooltip = format!(
        "{}\nBattery: {}\nCodec: {}\nNoise: {}\nEQ: {}",
        state.model.display_name(),
        bat_label,
        state.codec.label(),
        mode.label(),
        matched_preset.unwrap_or("Custom"),
    );
    WaybarOutput {
        text,
        tooltip,
        class: class.to_string(),
        percentage: pct,
    }
}

fn format_waybar_disconnected() -> WaybarOutput {
    WaybarOutput {
        text: "󰋐 —".to_string(),
        tooltip: "No Sennheiser headset connected".to_string(),
        class: "disconnected".to_string(),
        percentage: 0,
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
  devices [--json]                        List paired/connected Bluetooth devices
  status [--json|--waybar] [--watch [s]]  Show or stream headset status
  anc <adaptive|custom|transparency|off|cycle>  Switch or cycle noise control mode
  anc level <0-100>                       Set ANC / blend intensity level (0-100%)
  transparency level <0-100>              Set dedicated Transparency level (0-100%, M5/MTW)
  shortcuts                               Show global hotkey snippets (Hyprland/Sway/KDE)
  eq list [--json]                        List built-in and custom EQ presets
  eq get [--json]                         Show active EQ gains and matched preset
  eq set <preset>                         Apply an EQ preset (case-insensitive)
  eq save <preset> [--force]              Save active headset EQ curve as a custom preset
  eq delete <preset>                      Delete a custom EQ preset
  eq export [file]                        Export custom EQ presets as JSON
  eq import <file>                        Import EQ presets from a JSON file
  eq import-autoeq <file> [name]          Import an AutoEq GraphicEQ text profile
  bass <on|off>                           Toggle Bass Boost
  spatial <on|off>                        Toggle Immersive / Spatial Audio
  battery-history [--json|--csv]          Show recorded battery history & stats
  backup export [file]                    Export settings, presets & device state
  backup import <file>                    Restore settings, presets & device state
  autostart <on|off|status>               Manage XDG desktop autostart entry
  completions <bash|zsh|fish>             Print shell completion script
  version                                 Print version
  help                                    Show this help message

OPTIONS:
  --simulate <m5|mtw5|m4|accentum>        Run against a simulated headset
  -V, --version                           Print version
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

fn parse_percent(raw: &str, label: &str) -> Result<u8, String> {
    let trimmed = raw.trim().trim_end_matches('%');
    match trimmed.parse::<u8>() {
        Ok(v) if v <= 100 => Ok(v),
        _ => Err(format!("invalid {label} '{raw}' (expected 0-100)")),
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
    let mut csv = false;
    let mut waybar = false;
    let mut force = false;
    let mut watch_secs: Option<u64> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                return Ok(Some(CliOptions {
                    command: CliCommand::Help,
                    simulate: None,
                }));
            }
            "-V" | "--version" => {
                return Ok(Some(CliOptions {
                    command: CliCommand::Version,
                    simulate: None,
                }));
            }
            "--json" => json = true,
            "--csv" => csv = true,
            "--waybar" => waybar = true,
            "-f" | "--force" => force = true,
            "--watch" => {
                if watch_secs.is_some() {
                    return Err("duplicate --watch flag specified".into());
                }
                if let Some(next) = args.get(i + 1)
                    && let Ok(secs) = next.parse::<u64>()
                {
                    if secs == 0 {
                        return Err("--watch interval must be at least 1 second".into());
                    }
                    watch_secs = Some(secs);
                    i += 1;
                } else {
                    watch_secs = Some(5);
                }
            }
            "--simulate" => {
                if simulate.is_some() {
                    return Err("duplicate --simulate flag specified".into());
                }
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --simulate".into());
                };
                simulate = Some(parse_model(val)?);
                i += 1;
            }
            other => {
                if let Some(val) = other.strip_prefix("--simulate=") {
                    if simulate.is_some() {
                        return Err("duplicate --simulate flag specified".into());
                    }
                    simulate = Some(parse_model(val)?);
                } else if let Some(val) = other.strip_prefix("--watch=") {
                    if watch_secs.is_some() {
                        return Err("duplicate --watch flag specified".into());
                    }
                    let secs = val
                        .parse::<u64>()
                        .map_err(|_| format!("invalid --watch interval '{val}'"))?;
                    if secs == 0 {
                        return Err("--watch interval must be at least 1 second".into());
                    }
                    watch_secs = Some(secs);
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
        return Err("missing command (run with --help for usage)".into());
    }

    let reject_extra = |expected_max: usize| -> Result<(), String> {
        if let Some(extra) = positional.get(expected_max) {
            return Err(format!("unexpected argument '{extra}'"));
        }
        Ok(())
    };

    let command = match positional[0].to_ascii_lowercase().as_str() {
        "help" => CliCommand::Help,
        "version" => CliCommand::Version,
        "devices" => {
            reject_extra(1)?;
            CliCommand::Devices { json }
        }
        "status" => {
            reject_extra(1)?;
            if json && waybar {
                return Err("--json and --waybar cannot be used together".into());
            }
            CliCommand::Status {
                json,
                waybar,
                watch_secs,
            }
        }
        "anc" => {
            let Some(mode_arg) = positional.get(1) else {
                return Err(
                    "missing mode for 'anc' (expected: adaptive, custom, transparency, off, cycle, level <0-100>)"
                        .into(),
                );
            };
            if mode_arg.eq_ignore_ascii_case("level") {
                reject_extra(3)?;
                let Some(val) = positional.get(2) else {
                    return Err("missing percentage for 'anc level' (expected 0-100)".into());
                };
                CliCommand::AncLevel {
                    level: parse_percent(val, "ANC level")?,
                }
            } else {
                reject_extra(2)?;
                if mode_arg.eq_ignore_ascii_case("cycle") {
                    CliCommand::AncCycle
                } else {
                    CliCommand::Anc {
                        mode: parse_noise_mode(mode_arg)?,
                    }
                }
            }
        }
        "transparency" => {
            let Some(sub) = positional.get(1) else {
                return Err("missing subcommand for 'transparency' (expected: level <0-100>)".into());
            };
            if sub.eq_ignore_ascii_case("level") {
                reject_extra(3)?;
                let Some(val) = positional.get(2) else {
                    return Err(
                        "missing percentage for 'transparency level' (expected 0-100)".into(),
                    );
                };
                CliCommand::TransparencyLevel {
                    level: parse_percent(val, "transparency level")?,
                }
            } else {
                return Err(format!(
                    "unknown transparency subcommand '{sub}' (expected: level <0-100>)"
                ));
            }
        }
        "shortcuts" => {
            reject_extra(1)?;
            CliCommand::Shortcuts
        }
        "eq" => match positional.get(1).copied().map(str::to_ascii_lowercase).as_deref() {
            Some("list") => {
                reject_extra(2)?;
                CliCommand::EqList { json }
            }
            Some("get") => {
                reject_extra(2)?;
                CliCommand::EqGet { json }
            }
            Some("set") => {
                if positional.len() < 3 {
                    return Err("missing preset name for 'eq set'".into());
                }
                let preset = positional[2..].join(" ").trim().to_string();
                if preset.is_empty() {
                    return Err("preset name for 'eq set' cannot be empty".into());
                }
                CliCommand::EqSet { preset }
            }
            Some("save") => {
                if positional.len() < 3 {
                    return Err("missing preset name for 'eq save'".into());
                }
                let preset = positional[2..].join(" ").trim().to_string();
                if preset.is_empty() {
                    return Err("preset name for 'eq save' cannot be empty".into());
                }
                CliCommand::EqSave { preset, force }
            }
            Some("delete") => {
                if positional.len() < 3 {
                    return Err("missing preset name for 'eq delete'".into());
                }
                let preset = positional[2..].join(" ").trim().to_string();
                if preset.is_empty() {
                    return Err("preset name for 'eq delete' cannot be empty".into());
                }
                CliCommand::EqDelete { preset }
            }
            Some("export") => {
                reject_extra(3)?;
                let path = match positional.get(2) {
                    Some(raw) => {
                        let trimmed = raw.trim();
                        if trimmed.is_empty() {
                            return Err("file path for 'eq export' cannot be empty".into());
                        }
                        Some(trimmed.to_string())
                    }
                    None => None,
                };
                CliCommand::EqExport { path }
            }
            Some("import") => {
                reject_extra(3)?;
                let Some(path) = positional.get(2).map(|s| s.trim()).filter(|s| !s.is_empty())
                else {
                    return Err("missing file path for 'eq import'".into());
                };
                CliCommand::EqImport {
                    path: path.to_string(),
                }
            }
            Some("import-autoeq") => {
                let Some(path) = positional.get(2).map(|s| s.trim()).filter(|s| !s.is_empty())
                else {
                    return Err("missing file path for 'eq import-autoeq'".into());
                };
                let name = if positional.len() > 3 {
                    let joined = positional[3..].join(" ").trim().to_string();
                    if joined.is_empty() {
                        return Err("preset name for 'eq import-autoeq' cannot be empty".into());
                    }
                    Some(joined)
                } else {
                    None
                };
                CliCommand::EqImportAutoEq {
                    path: path.to_string(),
                    name,
                }
            }
            Some(other) => {
                return Err(format!(
                    "unknown eq subcommand '{other}' (expected: list, get, set, save, delete, export, import, import-autoeq)"
                ));
            }
            None => return Err("missing eq subcommand (expected: list, get, set, save, delete, export, import, import-autoeq)".into()),
        },
        "bass" => {
            reject_extra(2)?;
            let Some(val) = positional.get(1) else {
                return Err("missing value for 'bass' (expected: on, off)".into());
            };
            CliCommand::Bass {
                enabled: parse_bool_toggle(val)?,
            }
        }
        "spatial" => {
            reject_extra(2)?;
            let Some(val) = positional.get(1) else {
                return Err("missing value for 'spatial' (expected: on, off)".into());
            };
            CliCommand::Spatial {
                enabled: parse_bool_toggle(val)?,
            }
        }
        "battery-history" => {
            reject_extra(1)?;
            if json && csv {
                return Err("--json and --csv cannot be used together".into());
            }
            CliCommand::BatteryHistory { json, csv }
        }
        "backup" => match positional.get(1).copied().map(str::to_ascii_lowercase).as_deref() {
            Some("export") => {
                reject_extra(3)?;
                let path = match positional.get(2) {
                    Some(raw) => {
                        let trimmed = raw.trim();
                        if trimmed.is_empty() {
                            return Err("file path for 'backup export' cannot be empty".into());
                        }
                        Some(trimmed.to_string())
                    }
                    None => None,
                };
                CliCommand::BackupExport { path }
            }
            Some("import") => {
                reject_extra(3)?;
                let Some(path) = positional.get(2).map(|s| s.trim()).filter(|s| !s.is_empty())
                else {
                    return Err("missing file path for 'backup import'".into());
                };
                CliCommand::BackupImport {
                    path: path.to_string(),
                }
            }
            Some(other) => {
                return Err(format!(
                    "unknown backup subcommand '{other}' (expected: export, import)"
                ));
            }
            None => return Err("missing backup subcommand (expected: export, import)".into()),
        },
        "autostart" => {
            reject_extra(2)?;
            match positional.get(1).copied().map(str::to_ascii_lowercase).as_deref() {
                Some("on") | Some("enable") | Some("enabled") => CliCommand::Autostart {
                    action: AutostartAction::Enable,
                },
                Some("off") | Some("disable") | Some("disabled") => CliCommand::Autostart {
                    action: AutostartAction::Disable,
                },
                Some("status") | None => CliCommand::Autostart {
                    action: AutostartAction::Status,
                },
                Some(other) => {
                    return Err(format!(
                        "unknown autostart action '{other}' (expected: on, off, status)"
                    ));
                }
            }
        }
        "completions" => {
            reject_extra(2)?;
            match positional.get(1).copied().map(str::to_ascii_lowercase).as_deref() {
                Some("bash") => CliCommand::Completions {
                    shell: ShellKind::Bash,
                },
                Some("zsh") => CliCommand::Completions {
                    shell: ShellKind::Zsh,
                },
                Some("fish") => CliCommand::Completions {
                    shell: ShellKind::Fish,
                },
                Some(other) => {
                    return Err(format!(
                        "unknown shell '{other}' (expected: bash, zsh, fish)"
                    ));
                }
                None => return Err("missing shell name (expected: bash, zsh, fish)".into()),
            }
        }
        other => return Err(format!("unknown command '{other}' (try --help)")),
    };

    if waybar && !matches!(command, CliCommand::Status { .. }) {
        return Err("--waybar can only be used with 'status'".into());
    }
    if watch_secs.is_some() && !matches!(command, CliCommand::Status { .. }) {
        return Err("--watch can only be used with 'status'".into());
    }
    if csv && !matches!(command, CliCommand::BatteryHistory { .. }) {
        return Err("--csv can only be used with 'battery-history'".into());
    }
    if force && !matches!(command, CliCommand::EqSave { .. }) {
        return Err("--force can only be used with 'eq save'".into());
    }
    if json
        && !matches!(
            command,
            CliCommand::Devices { .. }
                | CliCommand::Status { .. }
                | CliCommand::EqList { .. }
                | CliCommand::EqGet { .. }
                | CliCommand::BatteryHistory { .. }
        )
    {
        return Err(
            "--json can only be used with 'devices', 'status', 'eq list', 'eq get', or 'battery-history'"
                .into(),
        );
    }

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

pub fn generate_completions(shell: ShellKind) -> &'static str {
    match shell {
        ShellKind::Bash => {
            "\
_sennheiser_control() {
    local cur prev
    cur=\"${COMP_WORDS[COMP_CWORD]}\"
    prev=\"${COMP_WORDS[COMP_CWORD-1]}\"
    local cmds=\"devices status anc transparency shortcuts eq bass spatial battery-history backup autostart completions version help\"
    case \"$prev\" in
        anc) COMPREPLY=( $(compgen -W \"adaptive custom transparency off cycle level\" -- \"$cur\") ); return 0 ;;
        transparency) COMPREPLY=( $(compgen -W \"level\" -- \"$cur\") ); return 0 ;;
        eq) COMPREPLY=( $(compgen -W \"list get set save delete export import import-autoeq\" -- \"$cur\") ); return 0 ;;
        bass|spatial) COMPREPLY=( $(compgen -W \"on off\" -- \"$cur\") ); return 0 ;;
        backup) COMPREPLY=( $(compgen -W \"export import\" -- \"$cur\") ); return 0 ;;
        autostart) COMPREPLY=( $(compgen -W \"on off status\" -- \"$cur\") ); return 0 ;;
        completions) COMPREPLY=( $(compgen -W \"bash zsh fish\" -- \"$cur\") ); return 0 ;;
        --simulate) COMPREPLY=( $(compgen -W \"m5 mtw5 m4 accentum\" -- \"$cur\") ); return 0 ;;
    esac
    if [[ \"$cur\" == -* ]]; then
        COMPREPLY=( $(compgen -W \"--simulate --json --waybar --watch --csv --force --version --help\" -- \"$cur\") )
        return 0
    fi
    COMPREPLY=( $(compgen -W \"$cmds\" -- \"$cur\") )
}
complete -F _sennheiser_control sennheiser-control
"
        }
        ShellKind::Zsh => {
            "\
#compdef sennheiser-control
_sennheiser_control() {
  local -a commands
  commands=(
    'devices:List paired/connected Bluetooth devices'
    'status:Show or stream headset status'
    'anc:Switch or cycle noise control mode'
    'transparency:Adjust dedicated Transparency level'
    'shortcuts:Show global hotkey snippets'
    'eq:Manage equalizer presets'
    'bass:Toggle Bass Boost'
    'spatial:Toggle Immersive / Spatial Audio'
    'battery-history:Show recorded battery history'
    'backup:Export or restore settings and presets'
    'autostart:Manage XDG desktop autostart entry'
    'completions:Print shell completion script'
    'version:Print version'
    'help:Show help message'
  )
  _arguments '1:command:->cmd' '*::args:->args' '--simulate[Run against simulated headset]:model:(m5 mtw5 m4 accentum)' '(-V --version)'{-V,--version}'[Print version]'
  case $state in
    cmd) _describe 'command' commands ;;
    args)
      case $words[1] in
        anc) _values 'mode' adaptive custom transparency off cycle level ;;
        transparency) _values 'subcommand' level ;;
        eq) _values 'subcommand' list get set save delete export import import-autoeq ;;
        bass|spatial) _values 'state' on off ;;
        backup) _values 'action' export import ;;
        autostart) _values 'action' on off status ;;
        completions) _values 'shell' bash zsh fish ;;
      esac
      ;;
  esac
}
_sennheiser_control
"
        }
        ShellKind::Fish => {
            "\
complete -c sennheiser-control -f
complete -c sennheiser-control -l simulate -r -a 'm5 mtw5 m4 accentum' -d 'Run against simulated headset'
complete -c sennheiser-control -s V -l version -d 'Print version'
complete -c sennheiser-control -s h -l help -d 'Show help message'
complete -c sennheiser-control -n '__fish_use_subcommand' -a 'devices status anc transparency shortcuts eq bass spatial battery-history backup autostart completions version help'
complete -c sennheiser-control -n '__fish_seen_subcommand_from anc' -a 'adaptive custom transparency off cycle level'
complete -c sennheiser-control -n '__fish_seen_subcommand_from transparency' -a 'level'
complete -c sennheiser-control -n '__fish_seen_subcommand_from eq' -a 'list get set save delete export import import-autoeq'
complete -c sennheiser-control -n '__fish_seen_subcommand_from bass spatial' -a 'on off'
complete -c sennheiser-control -n '__fish_seen_subcommand_from backup' -a 'export import'
complete -c sennheiser-control -n '__fish_seen_subcommand_from autostart' -a 'on off status'
complete -c sennheiser-control -n '__fish_seen_subcommand_from completions' -a 'bash zsh fish'
"
        }
    }
}

pub fn run(opts: CliOptions) -> Result<(), String> {
    if matches!(opts.command, CliCommand::Help) {
        print_help();
        return Ok(());
    }
    if matches!(opts.command, CliCommand::Version) {
        println!("sennheiser-control {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if let CliCommand::Completions { shell } = opts.command {
        print!("{}", generate_completions(shell));
        return Ok(());
    }

    if let CliCommand::Devices { json } = opts.command {
        let devices = discover_bluetooth_devices();
        if json {
            let items: Vec<_> = devices
                .iter()
                .map(|d| {
                    serde_json::json!({
                        "mac": d.mac,
                        "name": d.name,
                        "connected": d.connected,
                        "is_likely_sennheiser": d.is_likely_sennheiser,
                    })
                })
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?
            );
            return Ok(());
        }
        if devices.is_empty() {
            println!("No paired or connected Bluetooth devices found.");
            return Ok(());
        }
        for dev in devices {
            let status = if dev.connected { "connected" } else { "paired   " };
            let tag = if dev.is_likely_sennheiser {
                " [Sennheiser]"
            } else {
                ""
            };
            println!("{}  [{}]  {}{}", dev.mac, status, dev.name, tag);
        }
        return Ok(());
    }

    if let CliCommand::EqList { json } = opts.command {
        let presets = load_all_presets();
        if json {
            let items: Vec<_> = presets
                .iter()
                .map(|p| {
                    serde_json::json!({
                        "name": p.name,
                        "builtin": p.builtin,
                        "gains": p.gains,
                    })
                })
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?
            );
            return Ok(());
        }
        for preset in presets {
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
        CliCommand::EqDelete { preset } => {
            let mut presets = load_all_presets();
            let removed = delete_custom_preset(&mut presets, preset)?;
            save_custom_presets(&presets).map_err(|e| format!("could not save presets: {e}"))?;
            println!("Deleted custom preset '{removed}'");
            return Ok(());
        }
        CliCommand::EqExport { path } => {
            let presets = load_all_presets();
            let json =
                export_presets_json(&presets, false).map_err(|e| format!("export failed: {e}"))?;
            if let Some(p) = path {
                crate::settings::write_file_atomic(std::path::Path::new(p), &json)
                    .map_err(|e| format!("could not write '{p}': {e}"))?;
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
            let name_saved = preset.name.clone();
            let gains_saved = preset.gains.clone();
            presets.push(preset);
            save_custom_presets(&presets).map_err(|e| format!("could not save presets: {e}"))?;
            println!(
                "Imported AutoEq preset '{}' -> {:?}",
                name_saved, gains_saved
            );
            return Ok(());
        }
        CliCommand::BatteryHistory { json, csv } => {
            let samples = load_history();
            let stats = compute_stats(&samples);
            if *csv {
                print!("{}", export_csv(&samples));
            } else if *json {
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
        CliCommand::Shortcuts => {
            println!(
                "\
Global shortcut snippets (calls the running GUI over D-Bus):

# Hyprland (~/.config/hypr/hyprland.conf)
bind = SUPER SHIFT, N, exec, sennheiser-control anc cycle

# Sway (~/.config/sway/config)
bindsym $mod+Shift+n exec sennheiser-control anc cycle

# KDE Plasma / GNOME
Command: sennheiser-control anc cycle
Shortcut: Meta+Shift+N"
            );
            return Ok(());
        }
        CliCommand::Autostart { action } => {
            match action {
                AutostartAction::Enable => {
                    set_autostart(true).map_err(|e| format!("failed to enable autostart: {e}"))?;
                    println!("Autostart enabled");
                }
                AutostartAction::Disable => {
                    set_autostart(false)
                        .map_err(|e| format!("failed to disable autostart: {e}"))?;
                    println!("Autostart disabled");
                }
                AutostartAction::Status => {
                    println!(
                        "Autostart: {}",
                        if is_autostart_enabled() {
                            "enabled"
                        } else {
                            "disabled"
                        }
                    );
                }
            }
            return Ok(());
        }
        CliCommand::BackupExport { path } => {
            let settings = load_settings();
            let presets = load_all_presets();
            let state = connect_cli_client(opts.simulate).ok().map(|(_, s)| s);
            let json = export_backup_json(&settings, &presets, state.as_ref())?;
            if let Some(p) = path {
                crate::settings::write_file_atomic(std::path::Path::new(p), &json)
                    .map_err(|e| format!("could not write '{p}': {e}"))?;
                println!("Exported backup -> {p}");
            } else {
                println!("{json}");
            }
            return Ok(());
        }
        CliCommand::BackupImport { path } => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("could not read '{path}': {e}"))?;
            let backup = parse_backup_json(&text)?;
            let added = restore_local_backup(&backup)?;
            if let Some(ref profile) = backup.headset
                && let Ok((mut client, state)) = connect_cli_client(opts.simulate)
            {
                apply_headset_backup(&mut client, &state, profile)
                    .map_err(|e| format!("settings restored, but device apply failed: {e}"))?;
                println!(
                    "Restored settings, {added} new preset(s), and headset profile from {path}"
                );
            } else {
                println!("Restored settings and {added} new preset(s) from {path}");
            }
            return Ok(());
        }
        CliCommand::Status {
            json,
            waybar,
            watch_secs,
        } => {
            let print_status = |state: &HeadsetState| -> Result<(), String> {
                let presets = load_all_presets();
                let matched = match_preset(&presets, &state.eq_gains);
                if *waybar {
                    let out = format_waybar_output(state, matched);
                    println!(
                        "{}",
                        serde_json::to_string(&out).map_err(|e| e.to_string())?
                    );
                } else if *json {
                    let out = StatusOutput::from((state, matched));
                    let serialized = if watch_secs.is_some() {
                        serde_json::to_string(&out)
                    } else {
                        serde_json::to_string_pretty(&out)
                    };
                    println!("{}", serialized.map_err(|e| e.to_string())?);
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
                    println!("  EQ       : {}", matched.unwrap_or("Custom"));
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
                let _ = std::io::stdout().flush();
                Ok(())
            };

            if let Some(interval) = *watch_secs {
                let mut active_client: Option<HeadsetClient> = None;
                loop {
                    let snapshot = match active_client.as_mut() {
                        Some(client) => match client.read_full_state() {
                            Ok(s) => Ok(s),
                            Err(_) => {
                                active_client = None;
                                connect_cli_client(opts.simulate).map(|(c, s)| {
                                    active_client = Some(c);
                                    s
                                })
                            }
                        },
                        None => connect_cli_client(opts.simulate).map(|(c, s)| {
                            active_client = Some(c);
                            s
                        }),
                    };
                    match snapshot {
                        Ok(state) => print_status(&state)?,
                        Err(_) if *waybar => {
                            let out = format_waybar_disconnected();
                            println!(
                                "{}",
                                serde_json::to_string(&out).map_err(|e| e.to_string())?
                            );
                            let _ = std::io::stdout().flush();
                        }
                        Err(err) => {
                            eprintln!("error: {err}");
                        }
                    }
                    thread::sleep(Duration::from_secs(interval));
                }
            } else if *waybar {
                match connect_cli_client(opts.simulate) {
                    Ok((_, state)) => print_status(&state)?,
                    Err(_) => {
                        let out = format_waybar_disconnected();
                        println!(
                            "{}",
                            serde_json::to_string(&out).map_err(|e| e.to_string())?
                        );
                    }
                }
            } else {
                // Prefer the running GUI's shared D-Bus service so we don't open a second RFCOMM socket.
                if opts.simulate.is_none()
                    && *json
                    && let Some(dbus_json) = crate::dbus::client_get_status()
                {
                    println!("{dbus_json}");
                    return Ok(());
                }
                let (_, state) = connect_cli_client(opts.simulate)?;
                print_status(&state)?;
            }
            return Ok(());
        }
        _ => {}
    }

    // Validate EQ preset names up front so unknown presets fail immediately before
    // attempting D-Bus forwarding or opening a Bluetooth RFCOMM connection.
    let presets = load_all_presets();
    if let CliCommand::EqSet { ref preset } = opts.command {
        let Some(found) = presets
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(preset))
        else {
            return Err(format!(
                "preset '{preset}' not found (run 'sennheiser-control eq list')"
            ));
        };
        if opts.simulate.is_none()
            && crate::dbus::client_set_eq_preset(&found.name) == Some(true)
        {
            println!("EQ preset -> {} (via D-Bus)", found.name);
            return Ok(());
        }
    }

    // For single-shot mutation commands without --simulate, forward to the running GUI over D-Bus if available.
    if opts.simulate.is_none() {
        match &opts.command {
            CliCommand::Anc { mode } => {
                if crate::dbus::client_set_noise_mode(*mode) == Some(true) {
                    println!("Noise Control -> {} (via D-Bus)", mode.label());
                    return Ok(());
                }
            }
            CliCommand::AncCycle => {
                if crate::dbus::client_cycle_noise_mode() == Some(true) {
                    println!("Noise Control cycled (via D-Bus)");
                    return Ok(());
                }
            }
            CliCommand::Bass { enabled } => {
                if crate::dbus::client_set_bass_boost(*enabled) == Some(true) {
                    println!(
                        "Bass Boost -> {} (via D-Bus)",
                        if *enabled { "On" } else { "Off" }
                    );
                    return Ok(());
                }
            }
            CliCommand::Spatial { enabled }
                if crate::dbus::client_set_spatial_audio(*enabled) == Some(true) =>
            {
                println!(
                    "Spatial Audio -> {} (via D-Bus)",
                    if *enabled { "On" } else { "Off" }
                );
                return Ok(());
            }
            _ => {}
        }
    }

    let (mut client, state) = connect_cli_client(opts.simulate)?;

    match opts.command {
        CliCommand::Anc { mode } => {
            client
                .set_noise_mode(mode, &state.anc_modes)
                .map_err(|e| format!("failed to set ANC mode: {e}"))?;
            println!("Noise Control -> {}", mode.label());
        }
        CliCommand::AncCycle => {
            let next = match state.active_noise_mode() {
                NoiseMode::AdaptiveAnc => NoiseMode::CustomAnc,
                NoiseMode::CustomAnc => NoiseMode::Transparency,
                NoiseMode::Transparency => NoiseMode::Off,
                NoiseMode::Off => NoiseMode::AdaptiveAnc,
            };
            client
                .set_noise_mode(next, &state.anc_modes)
                .map_err(|e| format!("failed to cycle ANC mode: {e}"))?;
            println!("Noise Control -> {}", next.label());
        }
        CliCommand::AncLevel { level } => {
            client
                .set_anc_level(level)
                .map_err(|e| format!("failed to set ANC level: {e}"))?;
            println!("ANC level -> {level}%");
        }
        CliCommand::TransparencyLevel { level } => {
            if !state.capabilities.separate_transparency_level {
                return Err(format!(
                    "Dedicated transparency level is not supported on {} (use 'anc level <0-100>' for the unified blend slider)",
                    state.model.display_name()
                ));
            }
            client
                .set_transparency_level(level)
                .map_err(|e| format!("failed to set transparency level: {e}"))?;
            println!("Transparency level -> {level}%");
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
        CliCommand::EqSave { preset: name, force } => {
            let mut updated = presets;
            let saved = upsert_custom_preset(&mut updated, &name, &state.eq_gains, force)?;
            save_custom_presets(&updated).map_err(|e| format!("could not save presets: {e}"))?;
            let gains = saved
                .gains
                .iter()
                .map(|g| format!("{g:+.1}"))
                .collect::<Vec<_>>()
                .join("  ");
            println!("Saved custom EQ preset '{}' ({gains})", saved.name);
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
        | CliCommand::Version
        | CliCommand::Devices { .. }
        | CliCommand::Status { .. }
        | CliCommand::EqList { .. }
        | CliCommand::EqDelete { .. }
        | CliCommand::EqExport { .. }
        | CliCommand::EqImport { .. }
        | CliCommand::EqImportAutoEq { .. }
        | CliCommand::BatteryHistory { .. }
        | CliCommand::BackupExport { .. }
        | CliCommand::BackupImport { .. }
        | CliCommand::Autostart { .. }
        | CliCommand::Shortcuts
        | CliCommand::Completions { .. } => unreachable!(),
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
        let devs = parse_args(&args(&["devices"])).unwrap().unwrap();
        assert_eq!(devs.command, CliCommand::Devices { json: false });

        let devs_json = parse_args(&args(&["devices", "--json"])).unwrap().unwrap();
        assert_eq!(devs_json.command, CliCommand::Devices { json: true });
        assert!(parse_args(&args(&["devices", "extra"])).is_err());
        assert!(parse_args(&args(&["devices", "--csv"])).is_err());

        let opts = parse_args(&args(&["status", "--json", "--simulate", "m5"]))
            .unwrap()
            .unwrap();
        assert_eq!(
            opts.command,
            CliCommand::Status {
                json: true,
                waybar: false,
                watch_secs: None,
            }
        );
        assert_eq!(opts.simulate, Some(DeviceModel::Momentum5));
    }

    #[test]
    fn parses_waybar_watch_backup_and_autostart() {
        let waybar = parse_args(&args(&["status", "--waybar", "--watch", "3"]))
            .unwrap()
            .unwrap();
        assert_eq!(
            waybar.command,
            CliCommand::Status {
                json: false,
                waybar: true,
                watch_secs: Some(3),
            }
        );

        let backup = parse_args(&args(&["backup", "export", "my.json"]))
            .unwrap()
            .unwrap();
        assert_eq!(
            backup.command,
            CliCommand::BackupExport {
                path: Some("my.json".into())
            }
        );

        let autostart = parse_args(&args(&["autostart", "on"])).unwrap().unwrap();
        assert_eq!(
            autostart.command,
            CliCommand::Autostart {
                action: AutostartAction::Enable
            }
        );
    }

    #[test]
    fn formats_waybar_json_output() {
        let mut client = HeadsetClient::new(Box::new(SimulatedTransport::for_model(
            DeviceModel::Momentum5,
        )));
        let state = client.read_full_state().unwrap();
        let out = format_waybar_output(&state, Some("Flat"));
        assert!(out.text.contains('%'));
        assert!(out.tooltip.contains("MOMENTUM 5"));
        assert!(out.tooltip.contains("EQ: Flat"));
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

        let anc_lvl = parse_args(&args(&["anc", "level", "75%"])).unwrap().unwrap();
        assert_eq!(anc_lvl.command, CliCommand::AncLevel { level: 75 });

        let tr_lvl = parse_args(&args(&["transparency", "level", "60"]))
            .unwrap()
            .unwrap();
        assert_eq!(tr_lvl.command, CliCommand::TransparencyLevel { level: 60 });

        assert!(parse_args(&args(&["anc", "level"])).is_err());
        assert!(parse_args(&args(&["anc", "level", "101"])).is_err());
        assert!(parse_args(&args(&["anc", "level", "50", "extra"])).is_err());
        assert!(parse_args(&args(&["anc", "level", "50", "--json"])).is_err());
        assert!(parse_args(&args(&["transparency"])).is_err());
        assert!(parse_args(&args(&["transparency", "bad"])).is_err());
        assert!(parse_args(&args(&["transparency", "level", "150"])).is_err());

        // Simulator roundtrip for ANC and dedicated Transparency level commands.
        run(CliOptions {
            command: CliCommand::AncLevel { level: 40 },
            simulate: Some(DeviceModel::Momentum5),
        })
        .unwrap();
        run(CliOptions {
            command: CliCommand::TransparencyLevel { level: 80 },
            simulate: Some(DeviceModel::Momentum5),
        })
        .unwrap();
        assert!(
            run(CliOptions {
                command: CliCommand::TransparencyLevel { level: 80 },
                simulate: Some(DeviceModel::Momentum4),
            })
            .is_err()
        );

        let eq = parse_args(&args(&["eq", "set", "Hip-Hop"])).unwrap().unwrap();
        assert_eq!(
            eq.command,
            CliCommand::EqSet {
                preset: "Hip-Hop".into()
            }
        );

        let eq_list = parse_args(&args(&["eq", "list", "--json"])).unwrap().unwrap();
        assert_eq!(eq_list.command, CliCommand::EqList { json: true });

        let eq_del = parse_args(&args(&["eq", "delete", "Late", "Night"]))
            .unwrap()
            .unwrap();
        assert_eq!(
            eq_del.command,
            CliCommand::EqDelete {
                preset: "Late Night".into()
            }
        );
        assert!(parse_args(&args(&["eq", "delete"])).is_err());

        let eq_save = parse_args(&args(&["eq", "save", "Late", "Night"]))
            .unwrap()
            .unwrap();
        assert_eq!(
            eq_save.command,
            CliCommand::EqSave {
                preset: "Late Night".into(),
                force: false,
            }
        );
        let eq_save_force = parse_args(&args(&["eq", "save", "Late Night", "--force"]))
            .unwrap()
            .unwrap();
        assert_eq!(
            eq_save_force.command,
            CliCommand::EqSave {
                preset: "Late Night".into(),
                force: true,
            }
        );
        assert!(parse_args(&args(&["eq", "save"])).is_err());
        assert!(parse_args(&args(&["eq", "save", "   "])).is_err());
        assert!(parse_args(&args(&["eq", "list", "--force"])).is_err());
    }

    #[test]
    fn parses_bass_and_spatial_toggles() {
        let bass = parse_args(&args(&["bass", "on"])).unwrap().unwrap();
        assert_eq!(bass.command, CliCommand::Bass { enabled: true });

        let spatial = parse_args(&args(&["spatial", "off"])).unwrap().unwrap();
        assert_eq!(spatial.command, CliCommand::Spatial { enabled: false });
    }

    #[test]
    fn parses_version_flags() {
        for flag in ["-V", "--version", "version"] {
            let parsed = parse_args(&args(&[flag])).unwrap().unwrap();
            assert_eq!(parsed.command, CliCommand::Version);
        }
    }

    #[test]
    fn rejects_invalid_flags_and_modes() {
        assert!(parse_args(&args(&["--unknown"])).is_err());
        assert!(parse_args(&args(&["--json"])).is_err());
        assert!(parse_args(&args(&["--simulate", "m5"])).is_err());
        assert!(parse_args(&args(&["status", "--json", "--waybar"])).is_err());
        assert!(parse_args(&args(&["battery-history", "--json", "--csv"])).is_err());
        assert!(parse_args(&args(&["anc", "off", "extra"])).is_err());
        assert!(parse_args(&args(&["bass", "on", "extra"])).is_err());
        assert!(parse_args(&args(&["anc", "turbo"])).is_err());
        assert!(parse_args(&args(&["bass", "maybe"])).is_err());
        assert!(parse_args(&args(&["completions", "powershell"])).is_err());
        assert!(parse_args(&args(&["anc", "off", "--json"])).is_err());
        assert!(parse_args(&args(&["eq", "list", "--csv"])).is_err());
        assert!(parse_args(&args(&["eq", "get", "--waybar"])).is_err());
        assert!(parse_args(&args(&["eq", "get", "--watch", "5"])).is_err());
        assert!(parse_args(&args(&["eq", "set", "   "])).is_err());
        assert!(parse_args(&args(&["eq", "delete", "   "])).is_err());
        assert!(parse_args(&args(&["eq", "export", "   "])).is_err());
        assert!(parse_args(&args(&["eq", "import", "   "])).is_err());
        assert!(parse_args(&args(&["eq", "import-autoeq", "   "])).is_err());
        assert!(parse_args(&args(&["eq", "import-autoeq", "a.txt", "   "])).is_err());
        assert!(parse_args(&args(&["backup", "export", "   "])).is_err());
        assert!(parse_args(&args(&["backup", "import", "   "])).is_err());
        assert!(parse_args(&args(&["status", "--simulate", "m5", "--simulate=m4"])).is_err());
        assert!(parse_args(&args(&["status", "--watch", "3", "--watch=5"])).is_err());
    }

    #[test]
    fn parses_and_generates_shell_completions() {
        let bash = parse_args(&args(&["completions", "bash"])).unwrap().unwrap();
        assert_eq!(
            bash.command,
            CliCommand::Completions {
                shell: ShellKind::Bash
            }
        );
        assert!(generate_completions(ShellKind::Bash).contains("complete -F _sennheiser_control"));
        assert!(generate_completions(ShellKind::Bash).contains("--version"));
        assert!(generate_completions(ShellKind::Zsh).contains("#compdef sennheiser-control"));
        assert!(generate_completions(ShellKind::Zsh).contains("--version"));
        assert!(generate_completions(ShellKind::Fish).contains("complete -c sennheiser-control"));
        assert!(generate_completions(ShellKind::Fish).contains("-l version"));
    }
}
