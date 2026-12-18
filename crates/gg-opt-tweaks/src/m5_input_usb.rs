use gg_opt_core::{
    DeclarativeTweak, DiffItem, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory, TweakMeta,
    TweakOp, TweakState,
};
use gg_opt_sysinfo::SystemContext;
use gg_opt_win32::commands::run_hidden;
use gg_opt_win32::registry::{enum_subkeys, read_value, RegHive, RegValue};

const PCI_ENUM_ROOT: &str = r"SYSTEM\CurrentControlSet\Enum\PCI";
const USB_ENUM_ROOT: &str = r"SYSTEM\CurrentControlSet\Enum\USB";
const MSI_PROPS_SUBPATH: &str =
    r"Device Parameters\Interrupt Management\MessageSignaledInterruptProperties";
const AFFINITY_POLICY_SUBPATH: &str = r"Device Parameters\Interrupt Management\Affinity Policy";

const USB_SUBGROUP_GUID: &str = "2a737441-1930-4402-8d77-b2bebba308a3";
const USB_SUSPEND_GUID: &str = "48e6b7a6-50f5-4782-a5d4-53bb8f07e226";

/// MarkC Windows 10/11 100% DPI (96 DPI, 6/11 pointer speed) 1:1 linear X curve.
const MARKC_100_SMOOTH_X_CURVE: &[u8] = &[
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xC0, 0xCC, 0x0C, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x80, 0x99, 0x19, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x40, 0x66, 0x26, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x33, 0x33, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// MarkC Windows 10/11 100% DPI (96 DPI, 6/11 pointer speed) 1:1 linear Y curve.
const MARKC_100_SMOOTH_Y_CURVE: &[u8] = &[
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x38, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x70, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0xA8, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0xE0, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Default Windows SmoothMouseXCurve for revert.
const DEFAULT_SMOOTH_X_CURVE: &[u8] = &[
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x15, 0x6E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x40, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x29, 0xDC, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x28, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Default Windows SmoothMouseYCurve for revert.
const DEFAULT_SMOOTH_Y_CURVE: &[u8] = &[
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xFD, 0x11, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x24, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0xFC, 0x12, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0xC0, 0xBB, 0x01, 0x00, 0x00, 0x00, 0x00,
];

#[derive(Debug, Clone)]
pub struct PciMsiDevice {
    pub description: String,
    pub device_path: String,
    pub msi_supported: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PciControllerKind {
    Gpu,
    Xhci,
    Ethernet,
    Nvme,
}

fn clean_device_desc(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('@') {
        if let Some((_, after_semi)) = trimmed.split_once(';') {
            let cleaned = after_semi.trim();
            if !cleaned.is_empty() {
                return cleaned.to_string();
            }
        }
    }
    trimmed.to_string()
}

fn classify_pci_controller(description: &str) -> Option<PciControllerKind> {
    let desc = description.to_lowercase();

    // Never touch audio endpoints (including GPU HDMI/DP Audio or Realtek HD Audio).
    if desc.contains("audio") || desc.contains("sound") || desc.contains("hdaudio") {
        return None;
    }

    if desc.contains("xhci")
        || desc.contains("extensible host controller")
        || desc.contains("usb 3.")
    {
        return Some(PciControllerKind::Xhci);
    }

    if desc.contains("nvme") || desc.contains("nvm express") {
        return Some(PciControllerKind::Nvme);
    }

    if desc.contains("ethernet")
        || desc.contains("gbe")
        || desc.contains("2.5g")
        || desc.contains("10g")
        || desc.contains("family controller")
        || desc.contains("i211")
        || desc.contains("i219")
        || desc.contains("i225")
        || desc.contains("i226")
        || desc.contains("killer e")
        || desc.contains("realtek pcie")
    {
        return Some(PciControllerKind::Ethernet);
    }

    if !desc.contains("usb")
        && !desc.contains("ucsi")
        && (desc.contains("geforce")
            || desc.contains("radeon")
            || desc.contains("quadro")
            || desc.contains("rtx ")
            || desc.contains("gtx ")
            || desc.contains("arc ")
            || desc.contains("graphics")
            || desc.contains("display adapter")
            || desc.contains("vga compatible")
            || desc.contains("nvidia"))
    {
        return Some(PciControllerKind::Gpu);
    }

    None
}

/// Enumerates PCIe devices under `HKLM\SYSTEM\CurrentControlSet\Enum\PCI`
/// and reads their `DeviceDesc` and `MSISupported` status.
pub fn scan_pci_msi_devices() -> Vec<PciMsiDevice> {
    let Ok(device_keys) = enum_subkeys(RegHive::Hklm, PCI_ENUM_ROOT) else {
        return vec![];
    };

    let mut devices = Vec::new();
    for dev_key in device_keys {
        let dev_parent = format!(r"{PCI_ENUM_ROOT}\{dev_key}");
        let Ok(instances) = enum_subkeys(RegHive::Hklm, &dev_parent) else {
            continue;
        };

        for inst_key in instances {
            let device_path = format!(r"{dev_parent}\{inst_key}");

            let description = match read_value(RegHive::Hklm, &device_path, "DeviceDesc") {
                Ok(Some(RegValue::Sz(s))) => {
                    let cleaned = clean_device_desc(&s);
                    if cleaned.is_empty() {
                        dev_key.clone()
                    } else {
                        cleaned
                    }
                }
                _ => match read_value(RegHive::Hklm, &device_path, "FriendlyName") {
                    Ok(Some(RegValue::Sz(s))) => {
                        let cleaned = clean_device_desc(&s);
                        if cleaned.is_empty() {
                            dev_key.clone()
                        } else {
                            cleaned
                        }
                    }
                    _ => dev_key.clone(),
                },
            };

            let msi_path = format!(r"{device_path}\{MSI_PROPS_SUBPATH}");
            let msi_supported = match read_value(RegHive::Hklm, &msi_path, "MSISupported") {
                Ok(Some(RegValue::Dword(1))) => Some(true),
                Ok(Some(RegValue::Dword(0))) => Some(false),
                _ => None,
            };

            devices.push(PciMsiDevice {
                description,
                device_path,
                msi_supported,
            });
        }
    }

    // Surface latency-critical controllers (GPU, xHCI, Ethernet, NVMe) first for UI display.
    devices.sort_by_key(|d| {
        let priority = if classify_pci_controller(&d.description).is_some() {
            0u8
        } else if d.msi_supported.is_some() {
            1u8
        } else {
            2u8
        };
        (priority, d.description.to_lowercase())
    });

    devices
}

// ---------------------------------------------------------------------------
// Tool #42: PCIe MSI Mode & Interrupt Priority Manager
// ---------------------------------------------------------------------------

struct PcieMsiModeTweak;

impl PcieMsiModeTweak {
    fn target_devices() -> Vec<PciMsiDevice> {
        scan_pci_msi_devices()
            .into_iter()
            .filter(|d| classify_pci_controller(&d.description).is_some())
            .collect()
    }
}

impl Tweak for PcieMsiModeTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "input_pcie_msi_mode",
            number: 42,
            name: "PCIe MSI Mode & Interrupt Priority Manager",
            summary: "Enables Message Signaled Interrupts (MSISupported=1) on detected PCIe GPU, USB xHCI, Ethernet, and NVMe controllers.",
            category: TweakCategory::InputUsb,
            risk: RiskLevel::Advanced,
            profiles: &[
                ProfileTier::Gamer,
                ProfileTier::ProLinuxMinimal,
                ProfileTier::Extreme,
            ],
            requires_reboot: true,
            warning: Some(
                "Legacy SATA/AHCI or onboard audio controllers on older chipsets can fail to initialize or crackle under MSI mode. This manager only targets detected GPU, xHCI, Ethernet, and NVMe controllers.",
            ),
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let targets = Self::target_devices();
        if targets.is_empty() {
            return TweakState::Unsupported(
                "No compatible PCIe GPU, USB xHCI, Ethernet, or NVMe controllers found".into(),
            );
        }

        let enabled = targets
            .iter()
            .filter(|d| d.msi_supported == Some(true))
            .count();

        if enabled == targets.len() {
            TweakState::Applied
        } else if enabled == 0 {
            TweakState::NotApplied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        Self::target_devices()
            .into_iter()
            .filter(|d| d.msi_supported != Some(true))
            .map(|dev| {
                let msi_path = format!(r"{}\{MSI_PROPS_SUBPATH}", dev.device_path);
                let before = match dev.msi_supported {
                    Some(false) => "DWORD(0x0 / Legacy IRQ)".to_string(),
                    None => "<unset>".to_string(),
                    Some(true) => "DWORD(0x1 / MSI)".to_string(),
                };
                DiffItem {
                    target: format!(r"HKLM\{msi_path}\MSISupported ({})", dev.description),
                    before,
                    after: "DWORD(0x1 / MSI Enabled)".to_string(),
                    op: TweakOp::RegSet {
                        hive: RegHive::Hklm,
                        path: msi_path,
                        name: "MSISupported".to_string(),
                        value: RegValue::Dword(1),
                    },
                }
            })
            .collect()
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        Self::target_devices()
            .into_iter()
            .filter(|d| d.msi_supported == Some(true))
            .map(|dev| {
                let msi_path = format!(r"{}\{MSI_PROPS_SUBPATH}", dev.device_path);
                DiffItem {
                    target: format!(r"HKLM\{msi_path}\MSISupported ({})", dev.description),
                    before: "DWORD(0x1 / MSI Enabled)".to_string(),
                    after: "<deleted / INF Default>".to_string(),
                    op: TweakOp::RegDeleteValue {
                        hive: RegHive::Hklm,
                        path: msi_path,
                        name: "MSISupported".to_string(),
                    },
                }
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Tool #43: Topology-Aware Interrupt Affinity Mapper
// ---------------------------------------------------------------------------

struct InterruptAffinityTweak;

fn select_interrupt_core(
    kind: PciControllerKind,
    logical_cores: usize,
    xhci_index: usize,
) -> Option<usize> {
    if logical_cores < 2 {
        return None;
    }
    match kind {
        PciControllerKind::Gpu => {
            if logical_cores >= 4 {
                Some(2)
            } else {
                Some(1)
            }
        }
        PciControllerKind::Xhci => {
            if logical_cores >= 8 && xhci_index > 0 {
                Some(6)
            } else if logical_cores >= 6 {
                Some(4)
            } else if logical_cores >= 4 {
                Some(3)
            } else if logical_cores == 3 {
                Some(2)
            } else {
                Some(1)
            }
        }
        PciControllerKind::Ethernet | PciControllerKind::Nvme => None,
    }
}

fn affinity_mask_bytes(core: usize) -> Vec<u8> {
    let mask = 1u64.checked_shl(core as u32).unwrap_or(1u64 << 2);
    mask.to_le_bytes().to_vec()
}

fn decode_affinity_mask(bytes: &[u8]) -> u64 {
    let mut buf = [0u8; 8];
    let len = bytes.len().min(8);
    buf[..len].copy_from_slice(&bytes[..len]);
    u64::from_le_bytes(buf)
}

impl InterruptAffinityTweak {
    fn mapped_targets(ctx: &SystemContext) -> Vec<(PciMsiDevice, usize)> {
        let mut xhci_idx = 0usize;
        let mut result = Vec::new();
        for dev in scan_pci_msi_devices() {
            let Some(kind) = classify_pci_controller(&dev.description) else {
                continue;
            };
            if let Some(core) = select_interrupt_core(kind, ctx.cpu_logical_cores, xhci_idx) {
                if kind == PciControllerKind::Xhci {
                    xhci_idx += 1;
                }
                result.push((dev, core));
            }
        }
        result
    }
}

impl Tweak for InterruptAffinityTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "input_interrupt_affinity",
            number: 43,
            name: "Topology-Aware Interrupt Affinity Mapper",
            summary: "Pins GPU and USB xHCI controller interrupts off Core 0 onto dedicated cores (Core 2 / Core 4) via Affinity Policy.",
            category: TweakCategory::InputUsb,
            risk: RiskLevel::Advanced,
            profiles: &[
                ProfileTier::Gamer,
                ProfileTier::ProLinuxMinimal,
                ProfileTier::Extreme,
            ],
            requires_reboot: true,
            warning: Some(
                "Moves GPU & USB xHCI IRQ/DPC handling off Core 0. On hybrid P-core/E-core CPUs, confirm Core 2 and Core 4 map to P-cores; requires reboot.",
            ),
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        if ctx.cpu_logical_cores < 2 {
            Some("Requires at least 2 logical CPU cores to isolate interrupts from Core 0.".into())
        } else if ctx.cpu_logical_cores < 4 {
            Some(format!(
                "Only {} logical cores detected; interrupts will be routed to Core 1 instead of Core 2/4.",
                ctx.cpu_logical_cores
            ))
        } else {
            None
        }
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        if ctx.cpu_logical_cores < 2 {
            return TweakState::Unsupported(
                "At least 2 logical CPU cores are required for interrupt affinity mapping".into(),
            );
        }

        let targets = Self::mapped_targets(ctx);
        if targets.is_empty() {
            return TweakState::Unsupported(
                "No GPU or USB xHCI PCIe controllers detected".into(),
            );
        }

        let mut configured = 0usize;
        for (dev, core) in &targets {
            let policy_path = format!(r"{}\{AFFINITY_POLICY_SUBPATH}", dev.device_path);
            let policy_ok = matches!(
                read_value(RegHive::Hklm, &policy_path, "DevicePolicy"),
                Ok(Some(RegValue::Dword(4)))
            );
            let expected_mask = 1u64 << (*core as u32);
            let mask_ok = match read_value(RegHive::Hklm, &policy_path, "AssignmentSetOverride") {
                Ok(Some(RegValue::Binary(b))) => decode_affinity_mask(&b) == expected_mask,
                _ => false,
            };
            if policy_ok && mask_ok {
                configured += 1;
            }
        }

        if configured == targets.len() {
            TweakState::Applied
        } else if configured == 0 {
            TweakState::NotApplied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::new();
        for (dev, core) in Self::mapped_targets(ctx) {
            let policy_path = format!(r"{}\{AFFINITY_POLICY_SUBPATH}", dev.device_path);
            let mask_bytes = affinity_mask_bytes(core);
            let mask_val = 1u64 << (core as u32);

            let before_policy = read_value(RegHive::Hklm, &policy_path, "DevicePolicy")
                .ok()
                .flatten()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "<unset>".into());
            items.push(DiffItem {
                target: format!(r"HKLM\{policy_path}\DevicePolicy ({})", dev.description),
                before: before_policy,
                after: "DWORD(4 / IrqPolicySpecifiedProcessors)".to_string(),
                op: TweakOp::RegSet {
                    hive: RegHive::Hklm,
                    path: policy_path.clone(),
                    name: "DevicePolicy".to_string(),
                    value: RegValue::Dword(4),
                },
            });

            let before_mask = read_value(RegHive::Hklm, &policy_path, "AssignmentSetOverride")
                .ok()
                .flatten()
                .map(|v| match v {
                    RegValue::Binary(ref b) => {
                        format!("0x{:X} ({} bytes)", decode_affinity_mask(b), b.len())
                    }
                    other => other.to_string(),
                })
                .unwrap_or_else(|| "<unset>".into());
            items.push(DiffItem {
                target: format!(
                    r"HKLM\{policy_path}\AssignmentSetOverride ({})",
                    dev.description
                ),
                before: before_mask,
                after: format!("BINARY(mask 0x{mask_val:X} -> Core {core})"),
                op: TweakOp::RegSet {
                    hive: RegHive::Hklm,
                    path: policy_path,
                    name: "AssignmentSetOverride".to_string(),
                    value: RegValue::Binary(mask_bytes),
                },
            });
        }
        items
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::new();
        for (dev, _) in Self::mapped_targets(ctx) {
            let policy_path = format!(r"{}\{AFFINITY_POLICY_SUBPATH}", dev.device_path);

            let before_policy = read_value(RegHive::Hklm, &policy_path, "DevicePolicy")
                .ok()
                .flatten()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "<unset>".into());
            items.push(DiffItem {
                target: format!(r"HKLM\{policy_path}\DevicePolicy ({})", dev.description),
                before: before_policy,
                after: "<deleted / OS Scheduler Default>".to_string(),
                op: TweakOp::RegDeleteValue {
                    hive: RegHive::Hklm,
                    path: policy_path.clone(),
                    name: "DevicePolicy".to_string(),
                },
            });

            let before_mask = read_value(RegHive::Hklm, &policy_path, "AssignmentSetOverride")
                .ok()
                .flatten()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "<unset>".into());
            items.push(DiffItem {
                target: format!(
                    r"HKLM\{policy_path}\AssignmentSetOverride ({})",
                    dev.description
                ),
                before: before_mask,
                after: "<deleted>".to_string(),
                op: TweakOp::RegDeleteValue {
                    hive: RegHive::Hklm,
                    path: policy_path,
                    name: "AssignmentSetOverride".to_string(),
                },
            });
        }
        items
    }
}

// ---------------------------------------------------------------------------
// Tool #44: USB Selective Suspend Disable & xHCI Power Saving Off
// ---------------------------------------------------------------------------

struct UsbPowerXhciTweak;

const PS_USB_POWER_DISABLE: &str = r#"Get-CimInstance -Namespace root\wmi -ClassName MSPower_DeviceEnable -ErrorAction SilentlyContinue | Where-Object { $_.InstanceName -match 'USB' } | ForEach-Object { Set-CimInstance -InputObject $_ -Property @{ Enable = $false } -ErrorAction SilentlyContinue }; Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Enum\USB' -Recurse -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -eq 'Device Parameters' } | ForEach-Object { Set-ItemProperty -Path $_.PSPath -Name 'AllowIdleIrpInD3' -Value 0 -Type DWord -ErrorAction SilentlyContinue; Set-ItemProperty -Path $_.PSPath -Name 'SelectiveSuspendEnabled' -Value 0 -Type DWord -ErrorAction SilentlyContinue; Set-ItemProperty -Path $_.PSPath -Name 'EnhancedPowerManagementEnabled' -Value 0 -Type DWord -ErrorAction SilentlyContinue }"#;

const PS_USB_POWER_ENABLE: &str = r#"Get-CimInstance -Namespace root\wmi -ClassName MSPower_DeviceEnable -ErrorAction SilentlyContinue | Where-Object { $_.InstanceName -match 'USB' } | ForEach-Object { Set-CimInstance -InputObject $_ -Property @{ Enable = $true } -ErrorAction SilentlyContinue }; Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Enum\USB' -Recurse -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -eq 'Device Parameters' } | ForEach-Object { Set-ItemProperty -Path $_.PSPath -Name 'AllowIdleIrpInD3' -Value 1 -Type DWord -ErrorAction SilentlyContinue; Set-ItemProperty -Path $_.PSPath -Name 'SelectiveSuspendEnabled' -Value 1 -Type DWord -ErrorAction SilentlyContinue; Set-ItemProperty -Path $_.PSPath -Name 'EnhancedPowerManagementEnabled' -Value 1 -Type DWord -ErrorAction SilentlyContinue }"#;

fn parse_powercfg_ac_dc(output: &str) -> (Option<u32>, Option<u32>) {
    let mut values = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(idx) = trimmed.rfind("0x") {
            let hex_part = trimmed[idx + 2..].trim();
            if hex_part.len() == 8 {
                if let Ok(val) = u32::from_str_radix(hex_part, 16) {
                    values.push(val);
                }
            }
        }
    }
    if values.len() >= 2 {
        let n = values.len();
        (Some(values[n - 2]), Some(values[n - 1]))
    } else {
        (None, None)
    }
}

fn any_usb_hub_power_save_enabled() -> bool {
    let Ok(dev_keys) = enum_subkeys(RegHive::Hklm, USB_ENUM_ROOT) else {
        return false;
    };
    for dev_key in dev_keys {
        if !dev_key.to_ascii_uppercase().starts_with("ROOT_HUB") {
            continue;
        }
        let dev_parent = format!(r"{USB_ENUM_ROOT}\{dev_key}");
        let Ok(instances) = enum_subkeys(RegHive::Hklm, &dev_parent) else {
            continue;
        };
        for inst in instances {
            let dp = format!(r"{dev_parent}\{inst}\Device Parameters");
            for val_name in ["AllowIdleIrpInD3", "SelectiveSuspendEnabled"] {
                if matches!(
                    read_value(RegHive::Hklm, &dp, val_name),
                    Ok(Some(RegValue::Dword(1)))
                ) {
                    return true;
                }
            }
        }
    }
    false
}

impl Tweak for UsbPowerXhciTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "input_usb_power_xhci",
            number: 44,
            name: "USB Selective Suspend Disable & xHCI Power Saving Off",
            summary: "Disables USB Selective Suspend (AC/DC) via powercfg and turns off USB Root Hub D3/idle power saving via WMI and Device Parameters.",
            category: TweakCategory::InputUsb,
            risk: RiskLevel::Safe,
            profiles: &[
                ProfileTier::Safe,
                ProfileTier::Gamer,
                ProfileTier::ProLinuxMinimal,
                ProfileTier::Extreme,
            ],
            requires_reboot: false,
            warning: Some(
                "Disabling USB Selective Suspend and Root Hub power saving increases idle power draw slightly on laptop batteries.",
            ),
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        if ctx.is_laptop {
            Some(
                "Laptop battery detected: disabling USB Selective Suspend & Root Hub power saving increases idle battery drain."
                    .into(),
            )
        } else {
            None
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let Ok(out) = run_hidden(
            "powercfg.exe",
            &["/query", "SCHEME_CURRENT", USB_SUBGROUP_GUID, USB_SUSPEND_GUID],
        ) else {
            return TweakState::NotApplied;
        };

        let (ac, dc) = parse_powercfg_ac_dc(&out);
        let ac_off = ac == Some(0);
        let dc_off = dc == Some(0);
        let hub_idle_on = any_usb_hub_power_save_enabled();

        if ac_off && dc_off && !hub_idle_on {
            TweakState::Applied
        } else if ac_off || dc_off {
            TweakState::Partial
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![
            DiffItem {
                target: "powercfg (USB Selective Suspend AC)".into(),
                before: "Current AC index".into(),
                after: "0 (Disabled)".into(),
                op: TweakOp::PowerCfg {
                    args: vec![
                        "/setacvalueindex".into(),
                        "SCHEME_CURRENT".into(),
                        USB_SUBGROUP_GUID.into(),
                        USB_SUSPEND_GUID.into(),
                        "0".into(),
                    ],
                    description: "Disable USB Selective Suspend on AC".into(),
                },
            },
            DiffItem {
                target: "powercfg (USB Selective Suspend DC)".into(),
                before: "Current DC index".into(),
                after: "0 (Disabled)".into(),
                op: TweakOp::PowerCfg {
                    args: vec![
                        "/setdcvalueindex".into(),
                        "SCHEME_CURRENT".into(),
                        USB_SUBGROUP_GUID.into(),
                        USB_SUSPEND_GUID.into(),
                        "0".into(),
                    ],
                    description: "Disable USB Selective Suspend on DC".into(),
                },
            },
            DiffItem {
                target: "powercfg (Activate Current Scheme)".into(),
                before: "Pending power index".into(),
                after: "SCHEME_CURRENT active".into(),
                op: TweakOp::PowerCfg {
                    args: vec!["/setactive".into(), "SCHEME_CURRENT".into()],
                    description: "Apply active power scheme changes".into(),
                },
            },
            DiffItem {
                target: "USB Root Hubs & xHCI Power Management (WMI/Registry)".into(),
                before: "MSPower_DeviceEnable=$true / Idle D3 Allowed".into(),
                after: "MSPower_DeviceEnable=$false / AllowIdleIrpInD3=0 / SelectiveSuspendEnabled=0".into(),
                op: TweakOp::Command {
                    program: "powershell.exe".into(),
                    args: vec![
                        "-NoProfile".into(),
                        "-NonInteractive".into(),
                        "-ExecutionPolicy".into(),
                        "Bypass".into(),
                        "-Command".into(),
                        PS_USB_POWER_DISABLE.into(),
                    ],
                    description: "Disable MSPower_DeviceEnable, AllowIdleIrpInD3, and SelectiveSuspendEnabled on USB Root Hubs".into(),
                },
            },
        ]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![
            DiffItem {
                target: "powercfg (USB Selective Suspend AC)".into(),
                before: "0 (Disabled)".into(),
                after: "1 (Enabled)".into(),
                op: TweakOp::PowerCfg {
                    args: vec![
                        "/setacvalueindex".into(),
                        "SCHEME_CURRENT".into(),
                        USB_SUBGROUP_GUID.into(),
                        USB_SUSPEND_GUID.into(),
                        "1".into(),
                    ],
                    description: "Re-enable USB Selective Suspend on AC".into(),
                },
            },
            DiffItem {
                target: "powercfg (USB Selective Suspend DC)".into(),
                before: "0 (Disabled)".into(),
                after: "1 (Enabled)".into(),
                op: TweakOp::PowerCfg {
                    args: vec![
                        "/setdcvalueindex".into(),
                        "SCHEME_CURRENT".into(),
                        USB_SUBGROUP_GUID.into(),
                        USB_SUSPEND_GUID.into(),
                        "1".into(),
                    ],
                    description: "Re-enable USB Selective Suspend on DC".into(),
                },
            },
            DiffItem {
                target: "powercfg (Activate Current Scheme)".into(),
                before: "Pending power index".into(),
                after: "SCHEME_CURRENT active".into(),
                op: TweakOp::PowerCfg {
                    args: vec!["/setactive".into(), "SCHEME_CURRENT".into()],
                    description: "Apply active power scheme changes".into(),
                },
            },
            DiffItem {
                target: "USB Root Hubs & xHCI Power Management (WMI/Registry)".into(),
                before: "MSPower_DeviceEnable=$false / Idle D3 Disabled".into(),
                after: "MSPower_DeviceEnable=$true / AllowIdleIrpInD3=1 / SelectiveSuspendEnabled=1".into(),
                op: TweakOp::Command {
                    program: "powershell.exe".into(),
                    args: vec![
                        "-NoProfile".into(),
                        "-NonInteractive".into(),
                        "-ExecutionPolicy".into(),
                        "Bypass".into(),
                        "-Command".into(),
                        PS_USB_POWER_ENABLE.into(),
                    ],
                    description: "Re-enable MSPower_DeviceEnable and USB Root Hub selective suspend".into(),
                },
            },
        ]
    }
}

// ---------------------------------------------------------------------------
// Tool #45: HID Input Queue & MarkC 1:1 Raw Mouse Curve
// ---------------------------------------------------------------------------

fn tweak_45_hid_markc_mouse() -> Box<dyn Tweak> {
    let mouse_path = r"Control Panel\Mouse";
    let mouclass_path = r"SYSTEM\CurrentControlSet\Services\mouclass\Parameters";

    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "input_hid_markc_mouse",
            number: 45,
            name: "HID Input Queue & MarkC 1:1 Raw Mouse Curve",
            summary: "Disables Windows pointer acceleration, installs the exact MarkC 100% DPI 1:1 mouse curve, and sets mouclass MouseDataQueueSize=0x32 (50).",
            category: TweakCategory::InputUsb,
            risk: RiskLevel::Safe,
            profiles: &[
                ProfileTier::Safe,
                ProfileTier::Gamer,
                ProfileTier::ProLinuxMinimal,
                ProfileTier::Extreme,
            ],
            requires_reboot: true,
            warning: Some(
                "MouseDataQueueSize=50 (0x32) is safe for 500Hz-2000Hz mice. For 4kHz/8kHz polling-rate mice, a smaller queue can drop packets during frame hitches (keep default 100 if using 4kHz/8kHz). Reboot required for queue size.",
            ),
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: mouse_path,
                name: "MouseSpeed",
                apply_value: RegValue::Sz("0".into()),
                revert_value: Some(RegValue::Sz("1".into())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: mouse_path,
                name: "MouseThreshold1",
                apply_value: RegValue::Sz("0".into()),
                revert_value: Some(RegValue::Sz("6".into())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: mouse_path,
                name: "MouseThreshold2",
                apply_value: RegValue::Sz("0".into()),
                revert_value: Some(RegValue::Sz("10".into())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: mouse_path,
                name: "MouseSensitivity",
                apply_value: RegValue::Sz("10".into()),
                revert_value: Some(RegValue::Sz("10".into())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: mouse_path,
                name: "SmoothMouseXCurve",
                apply_value: RegValue::Binary(MARKC_100_SMOOTH_X_CURVE.to_vec()),
                revert_value: Some(RegValue::Binary(DEFAULT_SMOOTH_X_CURVE.to_vec())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: mouse_path,
                name: "SmoothMouseYCurve",
                apply_value: RegValue::Binary(MARKC_100_SMOOTH_Y_CURVE.to_vec()),
                revert_value: Some(RegValue::Binary(DEFAULT_SMOOTH_Y_CURVE.to_vec())),
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: mouclass_path,
                name: "MouseDataQueueSize",
                apply_value: RegValue::Dword(0x32),
                revert_value: None,
            },
        ],
        guard: None,
    })
}

// ---------------------------------------------------------------------------
// Tool #46: BCDedit Kernel Clock & Anti-HPET Myth Guard
// ---------------------------------------------------------------------------

struct BcdClockHpetTweak;

#[derive(Debug, Default, PartialEq, Eq)]
struct BcdClockStatus {
    readable: bool,
    disable_dynamic_tick_yes: bool,
    tsc_sync_enhanced: bool,
    use_platform_clock_present: bool,
}

fn parse_bcd_current(output: &str) -> BcdClockStatus {
    let mut status = BcdClockStatus {
        readable: true,
        ..Default::default()
    };

    for line in output.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        let val = parts.next().unwrap_or("").to_lowercase();

        match key.to_lowercase().as_str() {
            "disabledynamictick" => {
                status.disable_dynamic_tick_yes =
                    matches!(val.as_str(), "yes" | "sim" | "ja" | "oui" | "sí" | "1" | "true");
            }
            "tscsyncpolicy" => {
                status.tsc_sync_enhanced =
                    matches!(val.as_str(), "enhanced" | "aprimorada" | "erweitert");
            }
            "useplatformclock" => {
                status.use_platform_clock_present = true;
            }
            _ => {}
        }
    }

    status
}

fn query_bcd_clock_status() -> BcdClockStatus {
    match run_hidden("bcdedit.exe", &["/enum", "{current}"]) {
        Ok(out) => parse_bcd_current(&out),
        Err(_) => BcdClockStatus::default(),
    }
}

impl Tweak for BcdClockHpetTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "input_bcdedit_clock_hpet",
            number: 46,
            name: "BCDedit Kernel Clock & Anti-HPET Myth Guard",
            summary: "Sets disabledynamictick=yes, tscsyncpolicy=Enhanced, and deletes forced useplatformclock (HPET) from Windows BCD.",
            category: TweakCategory::InputUsb,
            risk: RiskLevel::Extreme,
            profiles: &[
                ProfileTier::Gamer,
                ProfileTier::ProLinuxMinimal,
                ProfileTier::Extreme,
            ],
            requires_reboot: true,
            warning: Some(
                "Modifies Windows Boot Configuration Data (BCD). Disabling dynamic tick keeps the kernel timer firing continuously and increases laptop battery drain. Reboot required.",
            ),
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        if ctx.is_laptop {
            Some(
                "Laptop battery detected: disabledynamictick=yes prevents idle timer coalescing and increases battery drain."
                    .into(),
            )
        } else {
            None
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let status = query_bcd_clock_status();
        if !status.readable {
            return TweakState::NotApplied;
        }

        if status.disable_dynamic_tick_yes
            && status.tsc_sync_enhanced
            && !status.use_platform_clock_present
        {
            TweakState::Applied
        } else if status.disable_dynamic_tick_yes || status.tsc_sync_enhanced {
            TweakState::Partial
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let status = query_bcd_clock_status();

        let hpet_op = if !status.readable || status.use_platform_clock_present {
            TweakOp::BcdEdit {
                args: vec!["/deletevalue".into(), "useplatformclock".into()],
                description: "Delete forced HPET (useplatformclock)".into(),
            }
        } else {
            TweakOp::Command {
                program: "cmd.exe".into(),
                args: vec![
                    "/C".into(),
                    "bcdedit.exe /deletevalue useplatformclock >nul 2>&1 || ver >nul".into(),
                ],
                description: "Actively purge forced HPET (useplatformclock) if present".into(),
            }
        };

        vec![
            DiffItem {
                target: "bcdedit (disabledynamictick)".into(),
                before: if status.disable_dynamic_tick_yes {
                    "Yes".into()
                } else {
                    "Default / No".into()
                },
                after: "yes".into(),
                op: TweakOp::BcdEdit {
                    args: vec![
                        "/set".into(),
                        "disabledynamictick".into(),
                        "yes".into(),
                    ],
                    description: "Disable dynamic kernel tick".into(),
                },
            },
            DiffItem {
                target: "bcdedit (tscsyncpolicy)".into(),
                before: if status.tsc_sync_enhanced {
                    "Enhanced".into()
                } else {
                    "Default".into()
                },
                after: "Enhanced".into(),
                op: TweakOp::BcdEdit {
                    args: vec![
                        "/set".into(),
                        "tscsyncpolicy".into(),
                        "Enhanced".into(),
                    ],
                    description: "Set TSC sync policy to Enhanced".into(),
                },
            },
            DiffItem {
                target: "bcdedit (useplatformclock / Anti-HPET Guard)".into(),
                before: if status.use_platform_clock_present {
                    "Present (Forced HPET hurting FPS/latency)".into()
                } else {
                    "Absent (Invariant TSC)".into()
                },
                after: "Deleted (Invariant TSC)".into(),
                op: hpet_op,
            },
        ]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![
            DiffItem {
                target: "bcdedit (disabledynamictick)".into(),
                before: "yes".into(),
                after: "no (Default)".into(),
                op: TweakOp::BcdEdit {
                    args: vec!["/set".into(), "disabledynamictick".into(), "no".into()],
                    description: "Re-enable dynamic kernel tick".into(),
                },
            },
            DiffItem {
                target: "bcdedit (tscsyncpolicy)".into(),
                before: "Enhanced".into(),
                after: "Default".into(),
                op: TweakOp::BcdEdit {
                    args: vec!["/set".into(), "tscsyncpolicy".into(), "Default".into()],
                    description: "Restore default TSC sync policy".into(),
                },
            },
            DiffItem {
                target: "bcdedit (useplatformclock)".into(),
                before: "Deleted".into(),
                after: "Remains unset (Windows default)".into(),
                op: TweakOp::Note {
                    text: "useplatformclock remains deleted (Windows default uses Invariant TSC; forcing HPET degrades latency and FPS).".into(),
                },
            },
        ]
    }
}

// ---------------------------------------------------------------------------
// Tool #47: Audio MMCSS Priority Tuner & DPC/ISR Latency Readiness
// ---------------------------------------------------------------------------

fn tweak_47_dpc_audio_mmcss() -> Box<dyn Tweak> {
    let games_path =
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games";
    let pro_audio_path =
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Pro Audio";

    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "input_dpc_audio_mmcss",
            number: 47,
            name: "Audio MMCSS Priority Tuner & DPC/ISR Latency Readiness",
            summary: "Configures MMCSS Games and Pro Audio task profiles for High scheduling priority, GPU Priority=8, and SFIO Priority=High.",
            category: TweakCategory::InputUsb,
            risk: RiskLevel::Safe,
            profiles: &[
                ProfileTier::Safe,
                ProfileTier::Gamer,
                ProfileTier::ProLinuxMinimal,
                ProfileTier::Extreme,
            ],
            requires_reboot: false,
            warning: None,
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: games_path,
                name: "GPU Priority",
                apply_value: RegValue::Dword(8),
                revert_value: Some(RegValue::Dword(8)),
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: games_path,
                name: "Priority",
                apply_value: RegValue::Dword(6),
                revert_value: Some(RegValue::Dword(2)),
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: games_path,
                name: "Scheduling Category",
                apply_value: RegValue::Sz("High".into()),
                revert_value: Some(RegValue::Sz("Medium".into())),
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: games_path,
                name: "SFIO Priority",
                apply_value: RegValue::Sz("High".into()),
                revert_value: Some(RegValue::Sz("Normal".into())),
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: pro_audio_path,
                name: "Priority",
                apply_value: RegValue::Dword(1),
                revert_value: Some(RegValue::Dword(1)),
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: pro_audio_path,
                name: "Scheduling Category",
                apply_value: RegValue::Sz("High".into()),
                revert_value: Some(RegValue::Sz("Medium".into())),
            },
        ],
        guard: None,
    })
}

pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        Box::new(PcieMsiModeTweak),
        Box::new(InterruptAffinityTweak),
        Box::new(UsbPowerXhciTweak),
        tweak_45_hid_markc_mouse(),
        Box::new(BcdClockHpetTweak),
        tweak_47_dpc_audio_mmcss(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn module_tweaks_integrity() {
        let list = tweaks();
        assert_eq!(list.len(), 6, "Module 5 must expose exactly 6 tweaks (#42..=#47)");

        let mut numbers = Vec::new();
        let mut ids = HashSet::new();
        for t in &list {
            let m = t.meta();
            assert_eq!(m.category, TweakCategory::InputUsb);
            assert!(ids.insert(m.id), "Duplicate tweak id: {}", m.id);
            numbers.push(m.number);
        }
        assert_eq!(numbers, vec![42, 43, 44, 45, 46, 47]);
    }

    #[test]
    fn clean_device_desc_strips_inf_prefix() {
        assert_eq!(
            clean_device_desc("@oem12.inf,%nvidia_dev.2684%;NVIDIA GeForce RTX 4090"),
            "NVIDIA GeForce RTX 4090"
        );
        assert_eq!(
            clean_device_desc("Intel(R) Ethernet Controller I225-V"),
            "Intel(R) Ethernet Controller I225-V"
        );
    }

    #[test]
    fn controller_classification_excludes_audio() {
        assert_eq!(
            classify_pci_controller("NVIDIA GeForce RTX 4080"),
            Some(PciControllerKind::Gpu)
        );
        assert_eq!(
            classify_pci_controller("NVIDIA High Definition Audio"),
            None
        );
        assert_eq!(
            classify_pci_controller("AMD Radeon RX 7900 XTX"),
            Some(PciControllerKind::Gpu)
        );
        assert_eq!(
            classify_pci_controller("AMD High Definition Audio Device"),
            None
        );
        assert_eq!(
            classify_pci_controller("AMD USB 3.10 eXtensible Host Controller - 1.10 (Microsoft)"),
            Some(PciControllerKind::Xhci)
        );
        assert_eq!(
            classify_pci_controller("Realtek Gaming 2.5GbE Family Controller"),
            Some(PciControllerKind::Ethernet)
        );
        assert_eq!(
            classify_pci_controller("Standard NVM Express Controller"),
            Some(PciControllerKind::Nvme)
        );
    }

    #[test]
    fn interrupt_affinity_core_mapping() {
        assert_eq!(select_interrupt_core(PciControllerKind::Gpu, 1, 0), None);
        assert_eq!(select_interrupt_core(PciControllerKind::Gpu, 8, 0), Some(2));
        assert_eq!(select_interrupt_core(PciControllerKind::Xhci, 8, 0), Some(4));
        assert_eq!(select_interrupt_core(PciControllerKind::Xhci, 8, 1), Some(6));
        assert_eq!(select_interrupt_core(PciControllerKind::Xhci, 4, 0), Some(3));
        assert_eq!(affinity_mask_bytes(2), vec![0x04, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(affinity_mask_bytes(4), vec![0x10, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn markc_curves_are_40_bytes() {
        assert_eq!(MARKC_100_SMOOTH_X_CURVE.len(), 40);
        assert_eq!(MARKC_100_SMOOTH_Y_CURVE.len(), 40);
        assert_eq!(DEFAULT_SMOOTH_X_CURVE.len(), 40);
        assert_eq!(DEFAULT_SMOOTH_Y_CURVE.len(), 40);
    }

    #[test]
    fn parse_powercfg_and_bcd_outputs() {
        let power_out = "\
            Subgroup GUID: 2a737441-1930-4402-8d77-b2bebba308a3\n\
              Power Setting GUID: 48e6b7a6-50f5-4782-a5d4-53bb8f07e226\n\
                Possible Setting Index: 000\n\
                Possible Setting Index: 001\n\
              Current AC Power Setting Index: 0x00000000\n\
              Current DC Power Setting Index: 0x00000001\n";
        assert_eq!(parse_powercfg_ac_dc(power_out), (Some(0), Some(1)));

        let bcd_out = "\
            identifier              {current}\n\
            tscsyncpolicy           Enhanced\n\
            disabledynamictick      Yes\n\
            useplatformclock        Yes\n";
        let st = parse_bcd_current(bcd_out);
        assert!(st.readable);
        assert!(st.disable_dynamic_tick_yes);
        assert!(st.tsc_sync_enhanced);
        assert!(st.use_platform_clock_present);
    }
}
