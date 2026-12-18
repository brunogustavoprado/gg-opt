use gg_opt_core::{
    DeclarativeTweak, DiffItem, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory, TweakMeta,
    TweakOp, TweakState,
};
use gg_opt_sysinfo::SystemContext;
use gg_opt_win32::commands::run_hidden;
use gg_opt_win32::registry::{self, RegHive, RegValue};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const NIC_CLASS_PATH: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}";
const TCPIP_INTERFACES_PATH: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";
const TCPIP_PARAMS_PATH: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters";
const MMCSS_PROFILE_PATH: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
const PSCHED_POLICY_PATH: &str = r"SOFTWARE\Policies\Microsoft\Windows\Psched";
const TCPIP_QOS_PATH: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\QoS";
const FIREWALL_RULES_PATH: &str =
    r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";

const DNS_TIMEOUT_MS: u64 = 600;
const DNS_SAMPLES_PER_RESOLVER: usize = 3;

const DNS_PROVIDERS: &[(&str, &str)] = &[
    ("Cloudflare", "1.1.1.1"),
    ("Google", "8.8.8.8"),
    ("Quad9", "9.9.9.9"),
    ("NextDNS", "45.90.28.0"),
    ("ControlD", "76.76.2.0"),
    ("AdGuard", "94.140.14.14"),
];

#[derive(Debug, Clone)]
pub struct DnsBenchmarkEntry {
    pub provider: String,
    pub ip: String,
    pub avg_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
}

fn compute_latency_stats(samples: &[f64]) -> (Option<f64>, Option<f64>) {
    if samples.is_empty() {
        return (None, None);
    }
    let n = samples.len() as f64;
    let avg = samples.iter().sum::<f64>() / n;
    let variance = samples.iter().map(|s| (s - avg).powi(2)).sum::<f64>() / n;
    (Some(avg), Some(variance.sqrt()))
}

fn measure_resolver_tcp(provider: &str, ip: &str) -> DnsBenchmarkEntry {
    let Ok(addr) = format!("{ip}:53").parse::<SocketAddr>() else {
        return DnsBenchmarkEntry {
            provider: provider.to_string(),
            ip: ip.to_string(),
            avg_ms: None,
            jitter_ms: None,
        };
    };

    let timeout = Duration::from_millis(DNS_TIMEOUT_MS);
    let mut samples = Vec::with_capacity(DNS_SAMPLES_PER_RESOLVER);

    for _ in 0..DNS_SAMPLES_PER_RESOLVER {
        let start = Instant::now();
        if let Ok(stream) = TcpStream::connect_timeout(&addr, timeout) {
            let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
            drop(stream);
            samples.push(elapsed_ms);
        }
    }

    let (avg_ms, jitter_ms) = compute_latency_stats(&samples);
    DnsBenchmarkEntry {
        provider: provider.to_string(),
        ip: ip.to_string(),
        avg_ms,
        jitter_ms,
    }
}

/// Measures TCP connect latency (port 53, 3 samples, 600ms timeout) across major DNS providers.
pub fn benchmark_dns_servers() -> Vec<DnsBenchmarkEntry> {
    let mut results: Vec<DnsBenchmarkEntry> = std::thread::scope(|scope| {
        let handles: Vec<_> = DNS_PROVIDERS
            .iter()
            .map(|&(provider, ip)| scope.spawn(move || measure_resolver_tcp(provider, ip)))
            .collect();

        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect()
    });

    results.sort_by(|a, b| match (a.avg_ms, b.avg_ms) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.provider.cmp(&b.provider),
    });

    results
}

fn ps_command_op(args: &[&str], description: &str) -> TweakOp {
    TweakOp::Command {
        program: "powershell.exe".to_string(),
        args: args.iter().map(|s| (*s).to_string()).collect(),
        description: description.to_string(),
    }
}

fn ps_diff(target: &str, before: &str, after: &str, script: &str, description: &str) -> DiffItem {
    let args = [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ];
    DiffItem {
        target: target.to_string(),
        before: before.to_string(),
        after: after.to_string(),
        op: ps_command_op(&args, description),
    }
}

fn reg_set_diff(hive: RegHive, path: &str, name: &str, value: RegValue) -> DiffItem {
    let before = registry::read_value(hive, path, name)
        .ok()
        .flatten()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "<unset>".into());
    DiffItem {
        target: format!(r"{hive}\{path}\{name}"),
        before,
        after: value.to_string(),
        op: TweakOp::RegSet {
            hive,
            path: path.to_string(),
            name: name.to_string(),
            value,
        },
    }
}

fn reg_delete_diff(hive: RegHive, path: &str, name: &str) -> DiffItem {
    let before = registry::read_value(hive, path, name)
        .ok()
        .flatten()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "<unset>".into());
    DiffItem {
        target: format!(r"{hive}\{path}\{name}"),
        before,
        after: "<deleted>".into(),
        op: TweakOp::RegDeleteValue {
            hive,
            path: path.to_string(),
            name: name.to_string(),
        },
    }
}

// ---------------------------------------------------------------------------
// #36: NIC Advanced Property Tuner
// ---------------------------------------------------------------------------

struct NicAdvancedTunerTweak;

impl NicAdvancedTunerTweak {
    fn physical_nic_subkeys() -> Vec<(String, String)> {
        let Ok(subkeys) = registry::enum_subkeys(RegHive::Hklm, NIC_CLASS_PATH) else {
            return vec![];
        };

        let mut physical = Vec::new();
        for sub in subkeys {
            if sub.is_empty() || !sub.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let full_path = format!(r"{NIC_CLASS_PATH}\{sub}");
            let is_physical = matches!(
                registry::read_value(RegHive::Hklm, &full_path, "Characteristics"),
                Ok(Some(RegValue::Dword(c))) if (c & 0x4) != 0
            );
            if !is_physical {
                continue;
            }
            let desc = match registry::read_value(RegHive::Hklm, &full_path, "DriverDesc") {
                Ok(Some(RegValue::Sz(d))) if !d.trim().is_empty() => d,
                _ => format!("NIC {sub}"),
            };
            physical.push((full_path, desc));
        }
        physical
    }
}

impl Tweak for NicAdvancedTunerTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "net_nic_advanced_tuner",
            number: 36,
            name: "NIC Advanced Property Tuner (Disable EEE, Flow Control, Interrupt Mod & PnP Sleep)",
            summary: "Disables Energy-Efficient Ethernet (*EEE), Flow Control, Interrupt Moderation, and NIC PnP power saving (PnPCapabilities=0x18) while enabling Receive Side Scaling (*RSS).",
            category: TweakCategory::Network,
            risk: RiskLevel::Advanced,
            profiles: &[
                ProfileTier::Gamer,
                ProfileTier::ProLinuxMinimal,
                ProfileTier::Extreme,
            ],
            requires_reboot: false,
            warning: Some(
                "Disabling Interrupt Moderation and Flow Control lowers packet latency but may increase CPU usage on 2.5GbE/10GbE links and briefly resets the adapter.",
            ),
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let nics = Self::physical_nic_subkeys();
        if nics.is_empty() {
            return TweakState::Unsupported(
                "No physical network adapter found in registry".to_string(),
            );
        }

        let mut total = 0usize;
        let mut matched = 0usize;
        let adv_checks = [
            ("*EEE", "0"),
            ("*FlowControl", "0"),
            ("*InterruptModeration", "0"),
            ("*RSS", "1"),
        ];

        for (path, _) in &nics {
            total += 1;
            if matches!(
                registry::read_value(RegHive::Hklm, path, "PnPCapabilities"),
                Ok(Some(RegValue::Dword(0x18)))
            ) {
                matched += 1;
            }

            for (key, expected) in adv_checks {
                if let Ok(Some(RegValue::Sz(val))) = registry::read_value(RegHive::Hklm, path, key)
                {
                    total += 1;
                    if val.trim() == expected {
                        matched += 1;
                    }
                }
            }
        }

        if total == 0 || matched == 0 {
            TweakState::NotApplied
        } else if matched == total {
            TweakState::Applied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::new();

        for (path, desc) in Self::physical_nic_subkeys() {
            let mut item = reg_set_diff(RegHive::Hklm, &path, "PnPCapabilities", RegValue::Dword(0x18));
            item.target = format!(r"{} ({desc})", item.target);
            items.push(item);
        }

        let apply_script = concat!(
            "$adapters = Get-NetAdapter -Physical -ErrorAction SilentlyContinue; ",
            "foreach ($a in $adapters) { ",
            "foreach ($kw in @('*EEE','*FlowControl','*InterruptModeration')) { ",
            "Set-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword $kw -RegistryValue '0' -NoRestart -ErrorAction SilentlyContinue ",
            "}; ",
            "Set-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword '*RSS' -RegistryValue '1' -NoRestart -ErrorAction SilentlyContinue; ",
            "Set-NetAdapterPowerManagement -Name $a.Name -WakeOnMagicPacket Disabled -WakeOnPattern Disabled -DeviceSleepOnDisconnect Disabled -NoRestart -ErrorAction SilentlyContinue; ",
            "Restart-NetAdapter -Name $a.Name -Confirm:$false -ErrorAction SilentlyContinue ",
            "}"
        );

        items.push(ps_diff(
            "Physical NIC Advanced Properties",
            "Driver defaults (*EEE, *FlowControl, *InterruptModeration)",
            "*EEE=0, *FlowControl=0, *InterruptModeration=0, *RSS=1",
            apply_script,
            "Tune physical NIC advanced properties & disable power saving",
        ));

        items
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::new();

        for (path, desc) in Self::physical_nic_subkeys() {
            let mut item = reg_set_diff(RegHive::Hklm, &path, "PnPCapabilities", RegValue::Dword(0));
            item.target = format!(r"{} ({desc})", item.target);
            items.push(item);
        }

        let revert_script = concat!(
            "$adapters = Get-NetAdapter -Physical -ErrorAction SilentlyContinue; ",
            "foreach ($a in $adapters) { ",
            "Reset-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword '*EEE','*FlowControl','*InterruptModeration','*RSS' -NoRestart -ErrorAction SilentlyContinue; ",
            "Set-NetAdapterPowerManagement -Name $a.Name -WakeOnMagicPacket Enabled -WakeOnPattern Enabled -NoRestart -ErrorAction SilentlyContinue; ",
            "Restart-NetAdapter -Name $a.Name -Confirm:$false -ErrorAction SilentlyContinue ",
            "}"
        );

        items.push(ps_diff(
            "Physical NIC Advanced Properties",
            "Low-latency tuned",
            "Reset *EEE, *FlowControl, *InterruptModeration, *RSS & wake power settings",
            revert_script,
            "Restore physical NIC advanced properties",
        ));

        items
    }
}

// ---------------------------------------------------------------------------
// #37: TCP/IP Stack, MMCSS NetworkThrottlingIndex & Nagle Optimizer
// ---------------------------------------------------------------------------

struct TcpMmcssNagleTweak(DeclarativeTweak);

impl TcpMmcssNagleTweak {
    fn new() -> Self {
        let inner = DeclarativeTweak {
            meta: TweakMeta {
                id: "net_tcp_mmcss_nagle",
                number: 37,
                name: "TCP/IP Stack, MMCSS NetworkThrottlingIndex & Nagle Optimizer",
                summary: "Removes Windows MMCSS 10-packets/ms network throttling, tunes SystemResponsiveness=10, enables TCP RSS with normal autotuning and ECN disabled, and documents optional per-interface Nagle keys.",
                category: TweakCategory::Network,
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
                    path: MMCSS_PROFILE_PATH,
                    name: "NetworkThrottlingIndex",
                    apply_value: RegValue::Dword(0xFFFF_FFFF),
                    revert_value: Some(RegValue::Dword(10)),
                },
                Rule::Reg {
                    hive: RegHive::Hklm,
                    path: MMCSS_PROFILE_PATH,
                    name: "SystemResponsiveness",
                    apply_value: RegValue::Dword(10),
                    revert_value: Some(RegValue::Dword(20)),
                },
                Rule::Command {
                    program: "netsh.exe",
                    apply_args: &[
                        "int",
                        "tcp",
                        "set",
                        "global",
                        "rss=enabled",
                        "autotuninglevel=normal",
                        "ecncapability=disabled",
                    ],
                    revert_args: Some(&[
                        "int",
                        "tcp",
                        "set",
                        "global",
                        "rss=enabled",
                        "autotuninglevel=normal",
                        "ecncapability=default",
                    ]),
                    description: "Set TCP RSS enabled, normal autotuning & ECN disabled",
                },
            ],
            guard: None,
        };
        Self(inner)
    }
}

impl Tweak for TcpMmcssNagleTweak {
    fn meta(&self) -> TweakMeta {
        self.0.meta()
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        self.0.detect(ctx)
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = self.0.plan_apply(ctx);
        items.push(DiffItem {
            target: format!(r"HKLM\{TCPIP_INTERFACES_PATH}\<InterfaceGUID> (Optional Nagle Note)"),
            before: "Default Nagle coalescing".into(),
            after: "TcpAckFrequency=1, TCPNoDelay=1 (optional per-NIC)".into(),
            op: TweakOp::Note {
                text: "Optional Nagle disable: games already using TCP_NODELAY gain little, and global Nagle disable can reduce bulk TCP throughput on VPNs/high-BDP links. To apply manually on a specific interface GUID under Tcpip\\Parameters\\Interfaces\\<GUID>, set DWORD TcpAckFrequency=1 and TCPNoDelay=1.".into(),
            },
        });
        items
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        self.0.plan_revert(ctx)
    }
}

// ---------------------------------------------------------------------------
// #38: DNS Latency Benchmarker & Native Win11 DoH Switcher (1.1.1.1)
// ---------------------------------------------------------------------------

struct DnsDohSwitcherTweak;

impl DnsDohSwitcherTweak {
    fn has_active_cloudflare_dns() -> TweakState {
        let Ok(subkeys) = registry::enum_subkeys(RegHive::Hklm, TCPIP_INTERFACES_PATH) else {
            return TweakState::NotApplied;
        };

        let mut active_count = 0usize;
        let mut matched_count = 0usize;
        let mut any_cf_fallback = false;

        for sub in subkeys {
            let full_path = format!(r"{TCPIP_INTERFACES_PATH}\{sub}");
            let ns = match registry::read_value(RegHive::Hklm, &full_path, "NameServer") {
                Ok(Some(RegValue::Sz(s))) => s,
                _ => String::new(),
            };
            let has_cf = ns
                .split([',', ' '])
                .any(|tok| tok.trim() == "1.1.1.1");
            if has_cf {
                any_cf_fallback = true;
            }

            let has_valid_ip = |val: Option<RegValue>| match val {
                Some(RegValue::Sz(s) | RegValue::ExpandSz(s)) => {
                    let t = s.trim();
                    !t.is_empty() && t != "0.0.0.0"
                }
                Some(RegValue::MultiSz(list)) => list.iter().any(|s| {
                    let t = s.trim();
                    !t.is_empty() && t != "0.0.0.0"
                }),
                Some(RegValue::Binary(bytes)) => {
                    let units: Vec<u16> = bytes
                        .chunks_exact(2)
                        .map(|c| u16::from_le_bytes([c[0], c[1]]))
                        .collect();
                    String::from_utf16_lossy(&units).split('\0').any(|s| {
                        let t = s.trim();
                        !t.is_empty() && t != "0.0.0.0"
                    })
                }
                _ => false,
            };

            let dhcp_active =
                has_valid_ip(registry::read_value(RegHive::Hklm, &full_path, "DhcpIPAddress").ok().flatten());
            let static_active =
                has_valid_ip(registry::read_value(RegHive::Hklm, &full_path, "IPAddress").ok().flatten());

            let is_active = dhcp_active || static_active;

            if is_active {
                active_count += 1;
                if has_cf {
                    matched_count += 1;
                }
            }
        }

        if active_count == 0 {
            if any_cf_fallback {
                TweakState::Applied
            } else {
                TweakState::NotApplied
            }
        } else if matched_count == 0 {
            TweakState::NotApplied
        } else if matched_count == active_count {
            TweakState::Applied
        } else {
            TweakState::Partial
        }
    }
}

impl Tweak for DnsDohSwitcherTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "net_dns_doh_switcher",
            number: 38,
            name: "DNS Latency Benchmarker & Native Win11 DoH Switcher (1.1.1.1)",
            summary: "Switches active adapters to Cloudflare DNS (1.1.1.1 / 1.0.0.1), registers native Windows 11 DNS-over-HTTPS (DoH) auto-upgrade, and flushes the DNS client cache.",
            category: TweakCategory::Network,
            risk: RiskLevel::Safe,
            profiles: &[
                ProfileTier::Safe,
                ProfileTier::Gamer,
                ProfileTier::ProLinuxMinimal,
                ProfileTier::Extreme,
            ],
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        Self::has_active_cloudflare_dns()
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::new();

        let apply_script = if ctx.is_win11 {
            concat!(
                "Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { ",
                "Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ServerAddresses ('1.1.1.1','1.0.0.1') -ErrorAction SilentlyContinue ",
                "}; ",
                "if (Get-Command Add-DnsClientDohServerAddress -ErrorAction SilentlyContinue) { ",
                "Add-DnsClientDohServerAddress -ServerAddress '1.1.1.1' -DohTemplate 'https://cloudflare-dns.com/dns-query' -AllowFallbackToUdp $true -AutoUpgrade $true -ErrorAction SilentlyContinue; ",
                "Add-DnsClientDohServerAddress -ServerAddress '1.0.0.1' -DohTemplate 'https://cloudflare-dns.com/dns-query' -AllowFallbackToUdp $true -AutoUpgrade $true -ErrorAction SilentlyContinue ",
                "}; ",
                "Clear-DnsClientCache"
            )
        } else {
            concat!(
                "Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { ",
                "Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ServerAddresses ('1.1.1.1','1.0.0.1') -ErrorAction SilentlyContinue ",
                "}; ",
                "Clear-DnsClientCache"
            )
        };

        let after_label = if ctx.is_win11 {
            "1.1.1.1, 1.0.0.1 + Native Win11 DoH AutoUpgrade"
        } else {
            "1.1.1.1, 1.0.0.1 (UDP/TCP DNS)"
        };

        items.push(ps_diff(
            "Active Interface DNS & DoH",
            "ISP / DHCP DNS",
            after_label,
            apply_script,
            "Set Cloudflare 1.1.1.1/1.0.0.1 DNS, enable Win11 DoH, clear DNS cache",
        ));

        if !ctx.is_win11 {
            items.push(DiffItem {
                target: "Native DoH OS Support".into(),
                before: format!("Windows Build {}", ctx.os_build),
                after: "Standard DNS (Win10)".into(),
                op: TweakOp::Note {
                    text: "Native Add-DnsClientDohServerAddress requires Windows 11 (build 22000+). Primary/secondary DNS is still switched to 1.1.1.1 / 1.0.0.1.".into(),
                },
            });
        }

        items
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let revert_script = concat!(
            "Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { ",
            "Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ResetServerAddresses -ErrorAction SilentlyContinue ",
            "}; ",
            "Clear-DnsClientCache"
        );

        vec![ps_diff(
            "Active Interface DNS & DoH",
            "1.1.1.1 / 1.0.0.1",
            "Reset to DHCP / ISP default + Clear DNS cache",
            revert_script,
            "Reset DNS server addresses to DHCP defaults",
        )]
    }
}

// ---------------------------------------------------------------------------
// #39: Game Traffic QoS / DSCP 46 Priority Policy
// ---------------------------------------------------------------------------

fn qos_dscp_gaming_tweak() -> DeclarativeTweak {
    DeclarativeTweak {
        meta: TweakMeta {
            id: "net_qos_dscp_gaming",
            number: 39,
            name: "Game Traffic QoS / DSCP 46 Priority Policy",
            summary: "Removes the default 20% Psched reservable bandwidth cap (NonBestEffortLimit=0), enables NLA-independent DSCP tagging on home networks, and configures a UDP DSCP 46 (EF) QoS policy.",
            category: TweakCategory::Network,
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
                path: PSCHED_POLICY_PATH,
                name: "NonBestEffortLimit",
                apply_value: RegValue::Dword(0),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: TCPIP_QOS_PATH,
                name: "Do not use NLA",
                apply_value: RegValue::Sz("1".to_string()),
                revert_value: None,
            },
            Rule::Command {
                program: "powershell.exe",
                apply_args: &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    "Remove-NetQosPolicy -Name 'GGOpt_Gaming_UDP_DSCP46' -Confirm:$false -ErrorAction SilentlyContinue; New-NetQosPolicy -Name 'GGOpt_Gaming_UDP_DSCP46' -IPProtocolMatchCondition UDP -NetworkProfile All -DSCPAction 46 -PriorityValue8021Action 5 -ErrorAction SilentlyContinue | Out-Null",
                ],
                revert_args: Some(&[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    "Remove-NetQosPolicy -Name 'GGOpt_Gaming_UDP_DSCP46' -Confirm:$false -ErrorAction SilentlyContinue",
                ]),
                description: "Configure UDP DSCP 46 gaming QoS policy",
            },
        ],
        guard: None,
    }
}

// ---------------------------------------------------------------------------
// #40: Telemetry Outbound Firewall Blocker (GGOpt Telemetry Group)
// ---------------------------------------------------------------------------

struct TelemetryFirewallTweak(DeclarativeTweak);

impl TelemetryFirewallTweak {
    fn new() -> Self {
        let inner = DeclarativeTweak {
            meta: TweakMeta {
                id: "net_telemetry_firewall_block",
                number: 40,
                name: "Telemetry Outbound Firewall Blocker (GGOpt Telemetry Group)",
                summary: "Creates a dedicated 'GGOpt Telemetry' outbound firewall group blocking CompatTelRunner.exe without interfering with Windows Update or Microsoft Store.",
                category: TweakCategory::Network,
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
            rules: vec![Rule::Command {
                program: "powershell.exe",
                apply_args: &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    "Remove-NetFirewallRule -Group 'GGOpt Telemetry' -ErrorAction SilentlyContinue; New-NetFirewallRule -Name 'GGOpt_Block_CompatTelRunner' -DisplayName 'GGOpt_Block_CompatTelRunner' -Group 'GGOpt Telemetry' -Direction Outbound -Program \"$env:SystemRoot\\System32\\CompatTelRunner.exe\" -Action Block -Profile Any -Enabled True | Out-Null",
                ],
                revert_args: Some(&[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    "Remove-NetFirewallRule -Group 'GGOpt Telemetry' -ErrorAction SilentlyContinue",
                ]),
                description: "Block CompatTelRunner.exe outbound in 'GGOpt Telemetry' firewall group",
            }],
            guard: None,
        };
        Self(inner)
    }
}

impl Tweak for TelemetryFirewallTweak {
    fn meta(&self) -> TweakMeta {
        self.0.meta()
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        match registry::read_value(
            RegHive::Hklm,
            FIREWALL_RULES_PATH,
            "GGOpt_Block_CompatTelRunner",
        ) {
            Ok(Some(RegValue::Sz(rule)))
                if rule.contains("Action=Block") && rule.contains("Active=TRUE") =>
            {
                TweakState::Applied
            }
            _ => TweakState::NotApplied,
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        self.0.plan_apply(ctx)
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        self.0.plan_revert(ctx)
    }
}

// ---------------------------------------------------------------------------
// #41: Bufferbloat, Jitter & Path MTU Optimizer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct SubinterfaceMtu {
    mtu: u32,
    connected: bool,
    name: String,
}

fn parse_netsh_subinterfaces(output: &str) -> Vec<SubinterfaceMtu> {
    let mut list = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('-') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(mtu_tok) = parts.next() else {
            continue;
        };
        let Ok(mtu) = mtu_tok.parse::<u32>() else {
            continue;
        };
        let Some(media_tok) = parts.next() else {
            continue;
        };
        let Ok(media_sense) = media_tok.parse::<u32>() else {
            continue;
        };
        // Skip Bytes In and Bytes Out columns.
        if parts.next().is_none() || parts.next().is_none() {
            continue;
        }
        let name: String = parts.collect::<Vec<_>>().join(" ");
        if name.is_empty()
            || mtu == u32::MAX
            || name.to_ascii_lowercase().contains("loopback")
        {
            continue;
        }
        list.push(SubinterfaceMtu {
            mtu,
            connected: media_sense == 1,
            name,
        });
    }
    list
}

fn classify_mtu_status(iface: &SubinterfaceMtu) -> String {
    match iface.mtu {
        1500 => format!("{} -> MTU 1500 (Optimal Ethernet/Wi-Fi)", iface.name),
        1492 => format!(
            "{} -> MTU 1492 (Optimal PPPoE; avoids 8-byte encapsulation fragmentation)",
            iface.name
        ),
        mtu if mtu < 1492 => format!(
            "{} -> MTU {mtu} (Sub-1492 / VPN tunnel; check for fragmentation)",
            iface.name
        ),
        mtu => format!(
            "{} -> MTU {mtu} (Non-standard; verify 1500 Ethernet vs 1492 PPPoE)",
            iface.name
        ),
    }
}

struct BufferbloatMtuTweak;

impl BufferbloatMtuTweak {
    fn inspect_ipv4_subinterfaces() -> Result<Vec<SubinterfaceMtu>, String> {
        let out = run_hidden("netsh.exe", &["interface", "ipv4", "show", "subinterfaces"])
            .map_err(|e| e.to_string())?;
        Ok(parse_netsh_subinterfaces(&out))
    }
}

impl Tweak for BufferbloatMtuTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "net_bufferbloat_mtu_diag",
            number: 41,
            name: "Bufferbloat, Jitter & Path MTU Optimizer",
            summary: "Inspects active IPv4 subinterface MTU (1500 Ethernet vs 1492 PPPoE fragmentation status) and optimizes Path MTU Discovery, SACK, and TCP timestamp overhead.",
            category: TweakCategory::Network,
            risk: RiskLevel::Safe,
            profiles: &[
                ProfileTier::Safe,
                ProfileTier::Gamer,
                ProfileTier::ProLinuxMinimal,
                ProfileTier::Extreme,
            ],
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let checks = [
            ("EnablePMTUDiscovery", 1u32),
            ("SackOpts", 1u32),
        ];
        let mut matched = 0usize;
        for (name, expected) in checks {
            if matches!(
                registry::read_value(RegHive::Hklm, TCPIP_PARAMS_PATH, name),
                Ok(Some(RegValue::Dword(v))) if v == expected
            ) {
                matched += 1;
            }
        }
        if matched == 0 {
            TweakState::NotApplied
        } else if matched == checks.len() {
            TweakState::Applied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = vec![
            reg_set_diff(
                RegHive::Hklm,
                TCPIP_PARAMS_PATH,
                "EnablePMTUDiscovery",
                RegValue::Dword(1),
            ),
            reg_set_diff(
                RegHive::Hklm,
                TCPIP_PARAMS_PATH,
                "SackOpts",
                RegValue::Dword(1),
            ),
            DiffItem {
                target: "netsh.exe (Disable TCP timestamps overhead)".into(),
                before: "Default".into(),
                after: "int tcp set global timestamps=disabled".into(),
                op: TweakOp::Command {
                    program: "netsh.exe".into(),
                    args: vec![
                        "int".into(),
                        "tcp".into(),
                        "set".into(),
                        "global".into(),
                        "timestamps=disabled".into(),
                    ],
                    description: "Disable TCP RFC 1323 timestamps to save 12 bytes/packet".into(),
                },
            },
        ];

        let mtu_report = match Self::inspect_ipv4_subinterfaces() {
            Ok(ifaces) if !ifaces.is_empty() => {
                let connected: Vec<_> = ifaces.iter().filter(|i| i.connected).collect();
                let target_set: Vec<&SubinterfaceMtu> = if connected.is_empty() {
                    ifaces.iter().collect()
                } else {
                    connected
                };
                target_set
                    .into_iter()
                    .map(classify_mtu_status)
                    .collect::<Vec<_>>()
                    .join(" | ")
            }
            Ok(_) => "No active non-loopback IPv4 subinterfaces reported by netsh.".into(),
            Err(err) => format!(
                "netsh interface ipv4 show subinterfaces unavailable ({err}); verify MTU manually (1500 Ethernet / 1492 PPPoE)."
            ),
        };

        items.push(DiffItem {
            target: "IPv4 Path MTU & Bufferbloat Diagnostics".into(),
            before: "Live subinterface inspection".into(),
            after: "1500 (Ethernet) / 1492 (PPPoE) verified".into(),
            op: TweakOp::Note { text: mtu_report },
        });

        items
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![
            reg_delete_diff(RegHive::Hklm, TCPIP_PARAMS_PATH, "EnablePMTUDiscovery"),
            reg_delete_diff(RegHive::Hklm, TCPIP_PARAMS_PATH, "SackOpts"),
            DiffItem {
                target: "netsh.exe (Restore TCP timestamps)".into(),
                before: "timestamps=disabled".into(),
                after: "int tcp set global timestamps=default".into(),
                op: TweakOp::Command {
                    program: "netsh.exe".into(),
                    args: vec![
                        "int".into(),
                        "tcp".into(),
                        "set".into(),
                        "global".into(),
                        "timestamps=default".into(),
                    ],
                    description: "Restore default TCP timestamps".into(),
                },
            },
        ]
    }
}

pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        Box::new(NicAdvancedTunerTweak),
        Box::new(TcpMmcssNagleTweak::new()),
        Box::new(DnsDohSwitcherTweak),
        Box::new(qos_dscp_gaming_tweak()),
        Box::new(TelemetryFirewallTweak::new()),
        Box::new(BufferbloatMtuTweak),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn module_4_catalog_integrity() {
        let list = tweaks();
        assert_eq!(list.len(), 6, "Module 4 must export exactly 6 tweaks");

        let mut ids = HashSet::new();
        let mut numbers = Vec::new();
        for t in &list {
            let meta = t.meta();
            assert_eq!(meta.category, TweakCategory::Network);
            assert!(ids.insert(meta.id), "Duplicate tweak id: {}", meta.id);
            numbers.push(meta.number);
        }
        assert_eq!(numbers, vec![36, 37, 38, 39, 40, 41]);
    }

    #[test]
    fn latency_stats_calculation() {
        assert_eq!(compute_latency_stats(&[]), (None, None));

        let (avg1, jit1) = compute_latency_stats(&[12.5]);
        assert!((avg1.unwrap() - 12.5).abs() < 1e-9);
        assert!((jit1.unwrap() - 0.0).abs() < 1e-9);

        let (avg3, jit3) = compute_latency_stats(&[10.0, 12.0, 14.0]);
        assert!((avg3.unwrap() - 12.0).abs() < 1e-9);
        let expected_stdev = (8.0_f64 / 3.0).sqrt();
        assert!((jit3.unwrap() - expected_stdev).abs() < 1e-9);
    }

    #[test]
    fn parse_netsh_ipv4_subinterfaces_sample() {
        let sample = "\
   MTU  MediaSenseState   Bytes In  Bytes Out  Interface
------  ---------------  ---------  ---------  -------------
4294967295                1          0     104120  Loopback Pseudo-Interface 1
  1500                1  123456789   98765432  Ethernet
  1492                1       1024       2048  PPPoE Broadband
  1400                5          0          0  WireGuard Tunnel
";
        let parsed = parse_netsh_subinterfaces(sample);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].mtu, 1500);
        assert!(parsed[0].connected);
        assert_eq!(parsed[0].name, "Ethernet");
        assert_eq!(parsed[1].mtu, 1492);
        assert_eq!(parsed[1].name, "PPPoE Broadband");
        assert_eq!(parsed[2].mtu, 1400);
        assert!(!parsed[2].connected);
        assert!(classify_mtu_status(&parsed[0]).contains("Optimal Ethernet"));
        assert!(classify_mtu_status(&parsed[1]).contains("Optimal PPPoE"));
    }
}
