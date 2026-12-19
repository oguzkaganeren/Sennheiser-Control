use crate::protocol::commands::FirmwareVersion;
use crate::protocol::models::DeviceModel;

/// Read-only firmware comparison result. Never triggers or sends any OTA commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirmwareStatus {
    UpToDate {
        current: FirmwareVersion,
    },
    UpdateAvailable {
        current: FirmwareVersion,
        latest: FirmwareVersion,
    },
    Unknown,
}

impl FirmwareStatus {
    pub fn label_localized(&self, lang: crate::i18n::Language) -> String {
        use crate::i18n::Language;
        match (self, lang) {
            (Self::UpToDate { current }, Language::Tr) => format!("v{current} (güncel)"),
            (Self::UpToDate { current }, Language::En) => format!("v{current} (up to date)"),
            (Self::UpdateAvailable { current, latest }, Language::Tr) => {
                format!("v{current} → v{latest} mevcut")
            }
            (Self::UpdateAvailable { current, latest }, Language::En) => {
                format!("v{current} → v{latest} available")
            }
            (Self::Unknown, Language::Tr) => "Bilinmiyor".into(),
            (Self::Unknown, Language::En) => "Unknown".into(),
        }
    }
}

/// Curated read-only table of latest known stable firmware releases per model.
pub fn known_latest_firmware(model: DeviceModel) -> Option<FirmwareVersion> {
    match model {
        DeviceModel::Momentum5 => Some(FirmwareVersion {
            major: 6,
            minor: 21,
            patch: 0,
        }),
        DeviceModel::MomentumTrueWireless5 => Some(FirmwareVersion {
            major: 5,
            minor: 14,
            patch: 0,
        }),
        DeviceModel::Momentum4 => Some(FirmwareVersion {
            major: 3,
            minor: 38,
            patch: 0,
        }),
        DeviceModel::AccentumPlus => Some(FirmwareVersion {
            major: 3,
            minor: 12,
            patch: 0,
        }),
        _ => None,
    }
}

fn version_tuple(v: FirmwareVersion) -> (u16, u16, u16) {
    (v.major, v.minor, v.patch)
}

pub fn check_firmware(model: DeviceModel, current: Option<FirmwareVersion>) -> FirmwareStatus {
    let Some(cur) = current else {
        return FirmwareStatus::Unknown;
    };
    let Some(latest) = known_latest_firmware(model) else {
        return FirmwareStatus::Unknown;
    };
    if version_tuple(cur) < version_tuple(latest) {
        FirmwareStatus::UpdateAvailable {
            current: cur,
            latest,
        }
    } else {
        FirmwareStatus::UpToDate { current: cur }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_update_available_and_up_to_date() {
        let old = FirmwareVersion {
            major: 3,
            minor: 20,
            patch: 0,
        };
        assert_eq!(
            check_firmware(DeviceModel::Momentum4, Some(old)),
            FirmwareStatus::UpdateAvailable {
                current: old,
                latest: FirmwareVersion {
                    major: 3,
                    minor: 38,
                    patch: 0
                }
            }
        );

        let cur = FirmwareVersion {
            major: 6,
            minor: 21,
            patch: 0,
        };
        assert_eq!(
            check_firmware(DeviceModel::Momentum5, Some(cur)),
            FirmwareStatus::UpToDate { current: cur }
        );

        assert_eq!(
            check_firmware(DeviceModel::GenericSennheiser, Some(cur)),
            FirmwareStatus::Unknown
        );
    }
}
