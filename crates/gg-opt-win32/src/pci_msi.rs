use crate::registry::{self, RegHive, RegValue};
use crate::{Result, Win32Error};
use serde::{Deserialize, Serialize};

const PCI_ENUM_ROOT: &str = r"SYSTEM\CurrentControlSet\Enum\PCI";
const MSI_SUBPATH: &str = r"Device Parameters\Interrupt Management\MessageSignaledInterruptProperties";
const AFFINITY_SUBPATH: &str = r"Device Parameters\Interrupt Management\Affinity Policy";
const IRQ_POLICY_SPECIFIED_PROCESSORS: u32 = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PciDeviceMsiInfo {
    pub description: String,
    pub device_path: String,
    pub category: String,
    pub msi_supported: Option<bool>,
    pub device_policy: Option<u32>,
    pub affinity_mask: Option<u64>,
}

fn strip_hklm_prefix(path: &str) -> &str {
    path.trim()
        .strip_prefix("HKLM\\")
        .or_else(|| path.trim().strip_prefix("HKEY_LOCAL_MACHINE\\"))
        .unwrap_or_else(|| path.trim())
}

fn clean_device_description(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('@') {
        if let Some((_, rest)) = trimmed.split_once(';') {
            let cleaned = rest.trim();
            if !cleaned.is_empty() {
                return cleaned.to_string();
            }
        }
    }
    trimmed.to_string()
}

pub(crate) fn classify_pci_category(
    description: &str,
    class_name: Option<&str>,
    service: Option<&str>,
) -> &'static str {
    let desc = description.to_ascii_lowercase();
    let class = class_name.unwrap_or("").trim().to_ascii_lowercase();
    let svc = service.unwrap_or("").trim().to_ascii_lowercase();

    if class == "display"
        || desc.contains("geforce")
        || desc.contains("radeon")
        || desc.contains("rtx")
        || desc.contains("gtx")
        || desc.contains("quadro")
        || desc.contains("uhd graphics")
        || desc.contains("iris")
        || desc.contains("vga")
        || desc.contains("gpu")
        || desc.contains("graphics")
    {
        return "GPU";
    }

    if class == "usb"
        || svc == "usbxhci"
        || desc.contains("xhci")
        || desc.contains("usb")
        || desc.contains("ehci")
        || desc.contains("ohci")
    {
        return "USB xHCI";
    }

    if class == "net"
        || desc.contains("ethernet")
        || desc.contains("wi-fi")
        || desc.contains("wifi")
        || desc.contains("wireless")
        || desc.contains("network")
        || desc.contains("gigabit")
        || desc.contains("gbe")
        || desc.contains("i225")
        || desc.contains("i226")
        || desc.contains("killer")
        || desc.contains("aquantia")
    {
        return "Rede";
    }

    if svc == "stornvme"
        || desc.contains("nvme")
        || desc.contains("nvm express")
    {
        return "NVMe";
    }

    if class == "media"
        || class == "audioendpoint"
        || svc == "hdaudbus"
        || desc.contains("audio")
        || desc.contains("hd audio")
        || desc.contains("sound")
    {
        return "Áudio";
    }

    "Sistema"
}

pub(crate) fn parse_affinity_mask_bytes(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    let len = bytes.len().min(8);
    let mut buf = [0u8; 8];
    buf[..len].copy_from_slice(&bytes[..len]);
    Some(u64::from_le_bytes(buf))
}

fn category_priority(category: &str) -> u8 {
    match category {
        "GPU" => 0,
        "USB xHCI" => 1,
        "Rede" => 2,
        "NVMe" => 3,
        "Áudio" => 4,
        _ => 5,
    }
}

fn read_string_val(path: &str, name: &str) -> Option<String> {
    match registry::read_value(RegHive::Hklm, path, name) {
        Ok(Some(RegValue::Sz(s) | RegValue::ExpandSz(s))) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        _ => None,
    }
}

pub fn enumerate_pci_msi_devices() -> Vec<PciDeviceMsiInfo> {
    let device_ids = match registry::enum_subkeys(RegHive::Hklm, PCI_ENUM_ROOT) {
        Ok(keys) => keys,
        Err(_) => return Vec::new(),
    };

    let mut devices = Vec::new();
    for dev_id in device_ids {
        let dev_root = format!(r"{PCI_ENUM_ROOT}\{dev_id}");
        let instances = match registry::enum_subkeys(RegHive::Hklm, &dev_root) {
            Ok(insts) => insts,
            Err(_) => continue,
        };

        for inst_id in instances {
            let device_path = format!(r"{dev_root}\{inst_id}");

            let friendly = read_string_val(&device_path, "FriendlyName")
                .map(|s| clean_device_description(&s))
                .filter(|s| !s.is_empty());
            let device_desc = read_string_val(&device_path, "DeviceDesc")
                .map(|s| clean_device_description(&s))
                .filter(|s| !s.is_empty());
            let description = friendly.or(device_desc).unwrap_or_else(|| dev_id.clone());

            let class_name = read_string_val(&device_path, "Class");
            let service = read_string_val(&device_path, "Service");
            let category = classify_pci_category(
                &description,
                class_name.as_deref(),
                service.as_deref(),
            )
            .to_string();

            let msi_path = format!(r"{device_path}\{MSI_SUBPATH}");
            let msi_supported = match registry::read_value(RegHive::Hklm, &msi_path, "MSISupported") {
                Ok(Some(RegValue::Dword(v))) => Some(v != 0),
                _ => None,
            };

            let affinity_path = format!(r"{device_path}\{AFFINITY_SUBPATH}");
            let device_policy =
                match registry::read_value(RegHive::Hklm, &affinity_path, "DevicePolicy") {
                    Ok(Some(RegValue::Dword(v))) => Some(v),
                    _ => None,
                };
            let affinity_mask = match registry::read_value(
                RegHive::Hklm,
                &affinity_path,
                "AssignmentSetOverride",
            ) {
                Ok(Some(RegValue::Binary(bytes))) => parse_affinity_mask_bytes(&bytes),
                Ok(Some(RegValue::Qword(q))) => Some(q),
                Ok(Some(RegValue::Dword(d))) => Some(u64::from(d)),
                _ => None,
            };

            devices.push(PciDeviceMsiInfo {
                description,
                device_path,
                category,
                msi_supported,
                device_policy,
                affinity_mask,
            });
        }
    }

    devices.sort_by(|a, b| {
        category_priority(&a.category)
            .cmp(&category_priority(&b.category))
            .then_with(|| {
                a.description
                    .to_ascii_lowercase()
                    .cmp(&b.description.to_ascii_lowercase())
            })
            .then_with(|| a.device_path.cmp(&b.device_path))
    });

    devices
}

pub fn set_pci_msi_supported(device_path: &str, enabled: bool) -> Result<()> {
    let clean_path = strip_hklm_prefix(device_path);
    if clean_path.is_empty() {
        return Err(Win32Error::InvalidInput(
            "PCI device_path cannot be empty".to_string(),
        ));
    }
    let msi_path = format!(r"{clean_path}\{MSI_SUBPATH}");
    registry::write_value(
        RegHive::Hklm,
        &msi_path,
        "MSISupported",
        &RegValue::Dword(u32::from(enabled)),
    )
}

pub fn set_pci_interrupt_affinity(device_path: &str, core_mask: Option<u64>) -> Result<()> {
    let clean_path = strip_hklm_prefix(device_path);
    if clean_path.is_empty() {
        return Err(Win32Error::InvalidInput(
            "PCI device_path cannot be empty".to_string(),
        ));
    }
    let affinity_path = format!(r"{clean_path}\{AFFINITY_SUBPATH}");

    match core_mask {
        Some(mask) => {
            if mask == 0 {
                return Err(Win32Error::InvalidInput(
                    "Affinity mask must specify at least one CPU core".to_string(),
                ));
            }
            registry::write_value(
                RegHive::Hklm,
                &affinity_path,
                "DevicePolicy",
                &RegValue::Dword(IRQ_POLICY_SPECIFIED_PROCESSORS),
            )?;
            registry::write_value(
                RegHive::Hklm,
                &affinity_path,
                "AssignmentSetOverride",
                &RegValue::Binary(mask.to_le_bytes().to_vec()),
            )?;
            Ok(())
        }
        None => {
            registry::delete_value(RegHive::Hklm, &affinity_path, "DevicePolicy")?;
            registry::delete_value(RegHive::Hklm, &affinity_path, "AssignmentSetOverride")?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pci_category_classification_covers_all_categories() {
        assert_eq!(
            classify_pci_category("NVIDIA GeForce RTX 4090", Some("Display"), Some("nvlddmkm")),
            "GPU"
        );
        assert_eq!(
            classify_pci_category("AMD Radeon RX 7900 XTX", None, None),
            "GPU"
        );
        assert_eq!(
            classify_pci_category(
                "AMD USB 3.10 eXtensible Host Controller - 1.10 (Microsoft)",
                Some("USB"),
                Some("USBXHCI")
            ),
            "USB xHCI"
        );
        assert_eq!(
            classify_pci_category("Intel(R) Ethernet Controller (3) I225-V", Some("Net"), None),
            "Rede"
        );
        assert_eq!(
            classify_pci_category("Standard NVM Express Controller", None, Some("stornvme")),
            "NVMe"
        );
        assert_eq!(
            classify_pci_category(
                "High Definition Audio Controller",
                Some("MEDIA"),
                Some("HDAudBus")
            ),
            "Áudio"
        );
        assert_eq!(
            classify_pci_category("PCI Express Root Port", Some("System"), Some("pci")),
            "Sistema"
        );
    }

    #[test]
    fn affinity_mask_little_endian_round_trip() {
        let mask: u64 = 0x0000_0000_0000_00A5;
        let bytes = mask.to_le_bytes();
        assert_eq!(parse_affinity_mask_bytes(&bytes), Some(mask));
        assert_eq!(parse_affinity_mask_bytes(&[0x0F, 0x00, 0x00, 0x00]), Some(0x0F));
        assert_eq!(parse_affinity_mask_bytes(&[]), None);
    }

    #[test]
    fn device_desc_cleaning_strips_inf_prefix() {
        assert_eq!(
            clean_device_description("@oem12.inf,%nvidia_dev.2684%;NVIDIA GeForce RTX 4090"),
            "NVIDIA GeForce RTX 4090"
        );
        assert_eq!(
            clean_device_description("Standard NVM Express Controller"),
            "Standard NVM Express Controller"
        );
    }
}
