use gg_opt_sysinfo::SystemContext;
use gg_opt_win32::registry::{self, RegHive, RegValue};
use gg_opt_win32::services::{self, ServiceStartType};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TweakCategory {
    DebloatAi,
    KernelRam,
    GpuDisplay,
    Network,
    InputUsb,
    StorageBoot,
    SystemSafety,
    RegeditKernelUi,
    RegeditNetStorage,
    LinuxLeanDeep,
}

impl TweakCategory {
    pub fn all() -> &'static [TweakCategory] {
        &[
            TweakCategory::DebloatAi,
            TweakCategory::KernelRam,
            TweakCategory::GpuDisplay,
            TweakCategory::Network,
            TweakCategory::InputUsb,
            TweakCategory::StorageBoot,
            TweakCategory::SystemSafety,
            TweakCategory::RegeditKernelUi,
            TweakCategory::RegeditNetStorage,
            TweakCategory::LinuxLeanDeep,
        ]
    }

    pub fn title(&self) -> &'static str {
        match self {
            TweakCategory::DebloatAi => "Debloat & AI",
            TweakCategory::KernelRam => "Kernel, RAM & CPU",
            TweakCategory::GpuDisplay => "GPU & Monitor OC",
            TweakCategory::Network => "Network Latency",
            TweakCategory::InputUsb => "Input, USB & DPC",
            TweakCategory::StorageBoot => "Storage & Boot",
            TweakCategory::SystemSafety => "Updates & Safety",
            TweakCategory::RegeditKernelUi => "Regedit Kernel & UI",
            TweakCategory::RegeditNetStorage => "Regedit Rede & Disco",
            TweakCategory::LinuxLeanDeep => "Linux-Lean & AutoLoggers",
        }
    }
}

impl fmt::Display for TweakCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.title())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RiskLevel {
    Safe,
    Advanced,
    Extreme,
}

impl RiskLevel {
    pub fn label(&self) -> &'static str {
        match self {
            RiskLevel::Safe => "SAFE",
            RiskLevel::Advanced => "ADVANCED",
            RiskLevel::Extreme => "EXTREME",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProfileTier {
    Safe,
    Gamer,
    ProLinuxMinimal,
    Extreme,
}

impl ProfileTier {
    pub fn all() -> &'static [ProfileTier] {
        &[
            ProfileTier::Safe,
            ProfileTier::Gamer,
            ProfileTier::ProLinuxMinimal,
            ProfileTier::Extreme,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            ProfileTier::Safe => "Safe",
            ProfileTier::Gamer => "Gamer",
            ProfileTier::ProLinuxMinimal => "Pro-Linux-Minimal",
            ProfileTier::Extreme => "Extreme",
        }
    }

    pub fn from_cli(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "safe" => Some(ProfileTier::Safe),
            "gamer" => Some(ProfileTier::Gamer),
            "pro" | "linux" | "minimal" | "pro-linux-minimal" => {
                Some(ProfileTier::ProLinuxMinimal)
            }
            "extreme" => Some(ProfileTier::Extreme),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TweakState {
    Applied,
    NotApplied,
    Partial,
    Unsupported(String),
}

impl TweakState {
    pub fn label(&self) -> &str {
        match self {
            TweakState::Applied => "Applied",
            TweakState::NotApplied => "Default",
            TweakState::Partial => "Partial",
            TweakState::Unsupported(_) => "Unsupported",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TweakOp {
    RegSet {
        hive: RegHive,
        path: String,
        name: String,
        value: RegValue,
    },
    RegDeleteValue {
        hive: RegHive,
        path: String,
        name: String,
    },
    RegDeleteKey {
        hive: RegHive,
        path: String,
    },
    ServiceStart {
        name: String,
        start_type: ServiceStartType,
    },
    ScheduledTask {
        path: String,
        enabled: bool,
    },
    PowerCfg {
        args: Vec<String>,
        description: String,
    },
    BcdEdit {
        args: Vec<String>,
        description: String,
    },
    FsUtil {
        args: Vec<String>,
        description: String,
    },
    Command {
        program: String,
        args: Vec<String>,
        description: String,
    },
    Note {
        text: String,
    },
}

#[derive(Debug, Clone)]
pub struct TweakMeta {
    pub id: &'static str,
    pub number: u16,
    pub name: &'static str,
    pub summary: &'static str,
    pub category: TweakCategory,
    pub risk: RiskLevel,
    pub profiles: &'static [ProfileTier],
    pub requires_reboot: bool,
    pub warning: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffItem {
    pub target: String,
    pub before: String,
    pub after: String,
    pub op: TweakOp,
}

pub trait Tweak: Send + Sync {
    fn meta(&self) -> TweakMeta;

    fn check_hardware_guard(&self, _ctx: &SystemContext) -> Option<String> {
        None
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState;

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem>;

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem>;
}

/// Concise declarative rule used by `DeclarativeTweak`.
#[derive(Clone)]
pub enum Rule {
    Reg {
        hive: RegHive,
        path: &'static str,
        name: &'static str,
        apply_value: RegValue,
        revert_value: Option<RegValue>,
    },
    Service {
        name: &'static str,
        apply_start: ServiceStartType,
        revert_start: ServiceStartType,
    },
    Task {
        path: &'static str,
        disable_on_apply: bool,
    },
    PowerCfg {
        apply_args: &'static [&'static str],
        revert_args: &'static [&'static str],
        description: &'static str,
    },
    BcdEdit {
        apply_args: &'static [&'static str],
        revert_args: &'static [&'static str],
        description: &'static str,
    },
    FsUtil {
        apply_args: &'static [&'static str],
        revert_args: &'static [&'static str],
        description: &'static str,
    },
    Command {
        program: &'static str,
        apply_args: &'static [&'static str],
        revert_args: Option<&'static [&'static str]>,
        description: &'static str,
    },
}

pub type GuardFn = fn(&SystemContext) -> Option<String>;

pub struct DeclarativeTweak {
    pub meta: TweakMeta,
    pub rules: Vec<Rule>,
    pub guard: Option<GuardFn>,
}

impl Tweak for DeclarativeTweak {
    fn meta(&self) -> TweakMeta {
        self.meta.clone()
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        self.guard.and_then(|g| g(ctx))
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        if let Some(reason) = self.check_hardware_guard(ctx) {
            return TweakState::Unsupported(reason);
        }
        let mut total_checks = 0usize;
        let mut matched = 0usize;

        for rule in &self.rules {
            match rule {
                Rule::Reg {
                    hive,
                    path,
                    name,
                    apply_value,
                    ..
                } => {
                    total_checks += 1;
                    if let Ok(Some(cur)) = registry::read_value(*hive, path, name) {
                        if &cur == apply_value {
                            matched += 1;
                        }
                    }
                }
                Rule::Service {
                    name, apply_start, ..
                } => {
                    if let Ok(Some(cur)) = services::query_service_start_type(name) {
                        total_checks += 1;
                        if cur == *apply_start {
                            matched += 1;
                        }
                    }
                }
                _ => {}
            }
        }

        if total_checks == 0 {
            TweakState::NotApplied
        } else if matched == total_checks {
            TweakState::Applied
        } else if matched == 0 {
            TweakState::NotApplied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        if self.check_hardware_guard(ctx).is_some() {
            return vec![];
        }
        let mut items = Vec::new();
        for rule in &self.rules {
            match rule {
                Rule::Reg {
                    hive,
                    path,
                    name,
                    apply_value,
                    ..
                } => {
                    let before = registry::read_value(*hive, path, name)
                        .ok()
                        .flatten()
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "<unset>".into());
                    items.push(DiffItem {
                        target: format!(r"{hive}\{path}\{name}"),
                        before,
                        after: apply_value.to_string(),
                        op: TweakOp::RegSet {
                            hive: *hive,
                            path: (*path).to_string(),
                            name: (*name).to_string(),
                            value: apply_value.clone(),
                        },
                    });
                }
                Rule::Service {
                    name, apply_start, ..
                } => {
                    let before = services::query_service_start_type(name)
                        .ok()
                        .flatten()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "<not installed>".into());
                    items.push(DiffItem {
                        target: format!("Service: {name}"),
                        before,
                        after: apply_start.to_string(),
                        op: TweakOp::ServiceStart {
                            name: (*name).to_string(),
                            start_type: *apply_start,
                        },
                    });
                }
                Rule::Task {
                    path,
                    disable_on_apply,
                } => {
                    items.push(DiffItem {
                        target: format!("Scheduled Task: {path}"),
                        before: "Enabled/Default".into(),
                        after: if *disable_on_apply {
                            "Disabled"
                        } else {
                            "Enabled"
                        }
                        .into(),
                        op: TweakOp::ScheduledTask {
                            path: (*path).to_string(),
                            enabled: !*disable_on_apply,
                        },
                    });
                }
                Rule::PowerCfg {
                    apply_args,
                    description,
                    ..
                } => {
                    items.push(DiffItem {
                        target: format!("powercfg ({description})"),
                        before: "Current power scheme".into(),
                        after: apply_args.join(" "),
                        op: TweakOp::PowerCfg {
                            args: apply_args.iter().map(|s| s.to_string()).collect(),
                            description: (*description).to_string(),
                        },
                    });
                }
                Rule::BcdEdit {
                    apply_args,
                    description,
                    ..
                } => {
                    items.push(DiffItem {
                        target: format!("bcdedit ({description})"),
                        before: "Current BCD".into(),
                        after: apply_args.join(" "),
                        op: TweakOp::BcdEdit {
                            args: apply_args.iter().map(|s| s.to_string()).collect(),
                            description: (*description).to_string(),
                        },
                    });
                }
                Rule::FsUtil {
                    apply_args,
                    description,
                    ..
                } => {
                    items.push(DiffItem {
                        target: format!("fsutil ({description})"),
                        before: "Current FS".into(),
                        after: apply_args.join(" "),
                        op: TweakOp::FsUtil {
                            args: apply_args.iter().map(|s| s.to_string()).collect(),
                            description: (*description).to_string(),
                        },
                    });
                }
                Rule::Command {
                    program,
                    apply_args,
                    description,
                    ..
                } => {
                    items.push(DiffItem {
                        target: format!("{program} ({description})"),
                        before: "Default".into(),
                        after: apply_args.join(" "),
                        op: TweakOp::Command {
                            program: (*program).to_string(),
                            args: apply_args.iter().map(|s| s.to_string()).collect(),
                            description: (*description).to_string(),
                        },
                    });
                }
            }
        }
        items
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        if self.check_hardware_guard(ctx).is_some() {
            return vec![];
        }
        let mut items = Vec::new();
        for rule in &self.rules {
            match rule {
                Rule::Reg {
                    hive,
                    path,
                    name,
                    revert_value,
                    ..
                } => {
                    let before = registry::read_value(*hive, path, name)
                        .ok()
                        .flatten()
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "<unset>".into());
                    match revert_value {
                        Some(rv) => items.push(DiffItem {
                            target: format!(r"{hive}\{path}\{name}"),
                            before,
                            after: rv.to_string(),
                            op: TweakOp::RegSet {
                                hive: *hive,
                                path: (*path).to_string(),
                                name: (*name).to_string(),
                                value: rv.clone(),
                            },
                        }),
                        None => items.push(DiffItem {
                            target: format!(r"{hive}\{path}\{name}"),
                            before,
                            after: "<deleted>".into(),
                            op: TweakOp::RegDeleteValue {
                                hive: *hive,
                                path: (*path).to_string(),
                                name: (*name).to_string(),
                            },
                        }),
                    }
                }
                Rule::Service {
                    name, revert_start, ..
                } => {
                    items.push(DiffItem {
                        target: format!("Service: {name}"),
                        before: "Modified".into(),
                        after: revert_start.to_string(),
                        op: TweakOp::ServiceStart {
                            name: (*name).to_string(),
                            start_type: *revert_start,
                        },
                    });
                }
                Rule::Task {
                    path,
                    disable_on_apply,
                } => {
                    items.push(DiffItem {
                        target: format!("Scheduled Task: {path}"),
                        before: "Modified".into(),
                        after: if *disable_on_apply {
                            "Enabled"
                        } else {
                            "Disabled"
                        }
                        .into(),
                        op: TweakOp::ScheduledTask {
                            path: (*path).to_string(),
                            enabled: *disable_on_apply,
                        },
                    });
                }
                Rule::PowerCfg {
                    revert_args,
                    description,
                    ..
                } => {
                    items.push(DiffItem {
                        target: format!("powercfg ({description})"),
                        before: "Modified".into(),
                        after: revert_args.join(" "),
                        op: TweakOp::PowerCfg {
                            args: revert_args.iter().map(|s| s.to_string()).collect(),
                            description: (*description).to_string(),
                        },
                    });
                }
                Rule::BcdEdit {
                    revert_args,
                    description,
                    ..
                } => {
                    items.push(DiffItem {
                        target: format!("bcdedit ({description})"),
                        before: "Modified".into(),
                        after: revert_args.join(" "),
                        op: TweakOp::BcdEdit {
                            args: revert_args.iter().map(|s| s.to_string()).collect(),
                            description: (*description).to_string(),
                        },
                    });
                }
                Rule::FsUtil {
                    revert_args,
                    description,
                    ..
                } => {
                    items.push(DiffItem {
                        target: format!("fsutil ({description})"),
                        before: "Modified".into(),
                        after: revert_args.join(" "),
                        op: TweakOp::FsUtil {
                            args: revert_args.iter().map(|s| s.to_string()).collect(),
                            description: (*description).to_string(),
                        },
                    });
                }
                Rule::Command {
                    program,
                    revert_args: Some(r_args),
                    description,
                    ..
                } => {
                    items.push(DiffItem {
                        target: format!("{program} ({description})"),
                        before: "Modified".into(),
                        after: r_args.join(" "),
                        op: TweakOp::Command {
                            program: (*program).to_string(),
                            args: r_args.iter().map(|s| s.to_string()).collect(),
                            description: (*description).to_string(),
                        },
                    });
                }
                Rule::Command {
                    revert_args: None,
                    description,
                    ..
                } => {
                    items.push(DiffItem {
                        target: (*description).to_string(),
                        before: "Applied".into(),
                        after: "Manual / Restore Point".into(),
                        op: TweakOp::Note {
                            text: format!("Reinstall or use System Restore for: {description}"),
                        },
                    });
                }
            }
        }
        items
    }
}
