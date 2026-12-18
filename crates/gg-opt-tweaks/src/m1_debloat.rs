use gg_opt_core::{
    DeclarativeTweak, DiffItem, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory, TweakMeta,
    TweakOp, TweakState,
};
use gg_opt_sysinfo::SystemContext;
use gg_opt_win32::registry::{enum_subkeys, RegHive, RegValue};
use gg_opt_win32::services::ServiceStartType;

const ALL_PROFILES: &[ProfileTier] = &[
    ProfileTier::Safe,
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const UWP_PACKAGES_KEY: &str =
    r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

const UWP_BLOAT_PATTERNS: &[&str] = &[
    "Clipchamp",
    "BingNews",
    "BingWeather",
    "GetHelp",
    "Getstarted",
    "MicrosoftOfficeHub",
    "SolitaireCollection",
    "People",
    "PowerAutomateDesktop",
    "Todos",
    "FeedbackHub",
    "ZuneMusic",
    "ZuneVideo",
    "MSTeams",
];

const UWP_PROTECTED_PATTERNS: &[&str] = &[
    "WindowsStore",
    "StorePurchaseApp",
    "DesktopAppInstaller",
    "VCLibs",
    "UI.Xaml",
    "HEVCVideoExtension",
    "VP9VideoExtensions",
    "WebMediaExtensions",
    "AV1VideoExtension",
    "RawImageExtension",
    "HEIFImageExtension",
    "SecHealthUI",
    "WindowsDefender",
];

const UWP_REMOVE_PS: &str = "\
$targets = @('*Clipchamp*','*BingNews*','*BingWeather*','*GetHelp*','*Getstarted*','*MicrosoftOfficeHub*','*SolitaireCollection*','*People*','*PowerAutomateDesktop*','*Todos*','*FeedbackHub*','*ZuneMusic*','*ZuneVideo*','*MSTeams*'); \
$protected = 'WindowsStore|StorePurchaseApp|DesktopAppInstaller|VCLibs|UI\\.Xaml|HEVCVideoExtension|VP9VideoExtensions|WebMediaExtensions|AV1VideoExtension|RawImageExtension|HEIFImageExtension|SecHealthUI|WindowsDefender'; \
foreach ($t in $targets) { \
    Get-AppxPackage -AllUsers $t -ErrorAction SilentlyContinue | Where-Object { $_.Name -notmatch $protected } | Remove-AppxPackage -AllUsers -ErrorAction SilentlyContinue; \
    Get-AppxProvisionedPackage -Online | Where-Object { $_.DisplayName -like $t -and $_.DisplayName -notmatch $protected } | Remove-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue \
}";

fn reg_dword(
    hive: RegHive,
    path: &'static str,
    name: &'static str,
    apply: u32,
    revert: Option<u32>,
) -> Rule {
    Rule::Reg {
        hive,
        path,
        name,
        apply_value: RegValue::Dword(apply),
        revert_value: revert.map(RegValue::Dword),
    }
}

fn reg_sz(
    hive: RegHive,
    path: &'static str,
    name: &'static str,
    apply: &str,
    revert: Option<&str>,
) -> Rule {
    Rule::Reg {
        hive,
        path,
        name,
        apply_value: RegValue::Sz(String::from(apply)),
        revert_value: revert.map(|s| RegValue::Sz(String::from(s))),
    }
}

fn service_disable(name: &'static str, revert_start: ServiceStartType) -> Rule {
    Rule::Service {
        name,
        apply_start: ServiceStartType::Disabled,
        revert_start,
    }
}

fn task_disable(path: &'static str) -> Rule {
    Rule::Task {
        path,
        disable_on_apply: true,
    }
}

struct UwpBloatCleanerTweak;

impl Tweak for UwpBloatCleanerTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "debloat_uwp_appx",
            number: 5,
            name: "UWP / AppX Bloatware Cleaner (Protected Allowlist)",
            summary: "Removes preinstalled UWP bloatware while strictly preserving Store, Winget, VCLibs, UI.Xaml, Codecs, and Windows Security.",
            category: TweakCategory::DebloatAi,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let Ok(packages) = enum_subkeys(RegHive::Hkcu, UWP_PACKAGES_KEY) else {
            return TweakState::NotApplied;
        };
        if packages.is_empty() {
            return TweakState::NotApplied;
        }

        let mut present_bloat = 0usize;
        for pat in UWP_BLOAT_PATTERNS {
            let pat_lower = pat.to_ascii_lowercase();
            let found = packages.iter().any(|pkg| {
                let pkg_lower = pkg.to_ascii_lowercase();
                let is_protected = UWP_PROTECTED_PATTERNS
                    .iter()
                    .any(|prot| pkg_lower.contains(&prot.to_ascii_lowercase()));
                !is_protected && pkg_lower.contains(&pat_lower)
            });
            if found {
                present_bloat += 1;
            }
        }

        if present_bloat == 0 {
            TweakState::Applied
        } else if present_bloat == UWP_BLOAT_PATTERNS.len() {
            TweakState::NotApplied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![DiffItem {
            target: "powershell.exe (Remove curated UWP/AppX bloatware)".to_string(),
            before: "Preinstalled bloatware packages present".to_string(),
            after: "Curated bloatware removed (Store/Winget/VCLibs/UI.Xaml/Codecs/SecHealthUI protected)"
                .to_string(),
            op: TweakOp::Command {
                program: "powershell.exe".to_string(),
                args: vec![
                    "-NoProfile".to_string(),
                    "-NonInteractive".to_string(),
                    "-ExecutionPolicy".to_string(),
                    "Bypass".to_string(),
                    "-Command".to_string(),
                    UWP_REMOVE_PS.to_string(),
                ],
                description: "Remove curated UWP/AppX bloatware with protected allowlist"
                    .to_string(),
            },
        }]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![DiffItem {
            target: "UWP / AppX Bloatware Cleaner".to_string(),
            before: "Removed".to_string(),
            after: "Reinstall via Microsoft Store / Winget".to_string(),
            op: TweakOp::Note {
                text: "Removed UWP apps can be reinstalled individually from the Microsoft Store or via winget.".to_string(),
            },
        }]
    }
}

pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        // #1 Windows Recall & Click-To-Do Stripper
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_recall_stripper",
                number: 1,
                name: "Windows Recall & Click-To-Do Stripper",
                summary: "Disables Windows Recall and AI data analysis policies, stops WSAIFabricSvc, and removes the Recall optional feature on Win11 24H2+.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: true,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI",
                    "AllowRecallEnablement",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI",
                    "DisableAIDataAnalysis",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI",
                    "DisableClickToDo",
                    1,
                    None,
                ),
                service_disable("WSAIFabricSvc", ServiceStartType::Demand),
                Rule::Command {
                    program: "powershell.exe",
                    apply_args: &[
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-Command",
                        "if (Get-WindowsOptionalFeature -Online -FeatureName 'Recall' -ErrorAction SilentlyContinue) { Disable-WindowsOptionalFeature -Online -FeatureName 'Recall' -Remove -NoRestart -ErrorAction SilentlyContinue }",
                    ],
                    revert_args: None,
                    description: "Disable and remove Windows Recall optional feature",
                },
            ],
            guard: None,
        }),
        // #2 Microsoft Copilot & App AI Blocker
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_copilot_ai",
                number: 2,
                name: "Microsoft Copilot & App AI Blocker",
                summary: "Disables Windows Copilot via HKLM/HKCU policies, hides the taskbar Copilot button, disables Notepad AI features, and removes the Copilot AppX package.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI",
                    "TurnOffWindowsCopilot",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Policies\Microsoft\Windows\WindowsAI",
                    "TurnOffWindowsCopilot",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
                    "ShowCopilotButton",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\WindowsNotepad",
                    "DisableAIFeatures",
                    1,
                    None,
                ),
                Rule::Command {
                    program: "powershell.exe",
                    apply_args: &[
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-Command",
                        "Get-AppxPackage -AllUsers '*Microsoft.Copilot*' -ErrorAction SilentlyContinue | Remove-AppxPackage -AllUsers -ErrorAction SilentlyContinue; Get-AppxProvisionedPackage -Online | Where-Object { $_.DisplayName -like '*Copilot*' } | Remove-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue",
                    ],
                    revert_args: None,
                    description: "Remove Microsoft Copilot AppX and provisioned packages",
                },
            ],
            guard: None,
        }),
        // #3 Microsoft Edge Debloater & Policy Lockdown
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_edge_policy",
                number: 3,
                name: "Microsoft Edge Debloater & Policy Lockdown",
                summary: "Locks down Edge sidebar, Copilot context, shopping assistant, startup boost, background mode, NTP content, and Chromium Edge auto-migration via policies.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: Some(
                    "Never uninstall or strip Microsoft Edge WebView2 Runtime — many apps and Windows components depend on it. This tweak only applies policy lockdowns.",
                ),
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "HubsSidebarEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "CopilotPageContext",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "EdgeShoppingAssistantEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "StartupBoostEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "BackgroundModeEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "NewTabPageContentEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "PersonalizationReportingEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\EdgeUpdate",
                    "DoNotUpdateToEdgeWithChromium",
                    1,
                    None,
                ),
            ],
            guard: None,
        }),
        // #4 OneDrive Uninstaller & Explorer Detach
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_onedrive_remove",
                number: 4,
                name: "OneDrive Uninstaller & Explorer Detach",
                summary: "Disables OneDrive file sync via policy, unpins OneDrive from the Explorer navigation pane, and runs OneDriveSetup.exe /uninstall.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: Some(
                    "Back up your local OneDrive folder before applying! Uninstalling OneDrive stops cloud synchronization and removes the OneDrive client.",
                ),
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\OneDrive",
                    "DisableFileSyncNGSC",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcr,
                    r"CLSID\{018D5C66-4533-4307-9B53-224DE2ED1FE6}",
                    "System.IsPinnedToNamespaceTree",
                    0,
                    Some(1),
                ),
                Rule::Command {
                    program: "powershell.exe",
                    apply_args: &[
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-Command",
                        "Stop-Process -Name 'OneDrive' -Force -ErrorAction SilentlyContinue; foreach ($p in @(\"$env:SystemRoot\\System32\\OneDriveSetup.exe\", \"$env:SystemRoot\\SysWOW64\\OneDriveSetup.exe\")) { if (Test-Path $p) { Start-Process -FilePath $p -ArgumentList '/uninstall' -Wait -NoNewWindow } }",
                    ],
                    revert_args: None,
                    description: "Stop OneDrive and run OneDriveSetup.exe /uninstall",
                },
            ],
            guard: None,
        }),
        // #5 UWP / AppX Bloatware Cleaner (Protected Allowlist)
        Box::new(UwpBloatCleanerTweak),
        // #6 Widgets, News & Cortana Disabler
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_widgets_cortana",
                number: 6,
                name: "Widgets, News & Cortana Disabler",
                summary: "Disables Windows Widgets, News & Interests, Windows Feeds, and Cortana search integration.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Dsh",
                    "AllowNewsAndInterests",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
                    "TaskbarDa",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\Windows Feeds",
                    "EnableFeeds",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\Windows Search",
                    "AllowCortana",
                    0,
                    None,
                ),
            ],
            guard: None,
        }),
        // #7 Core Telemetry, DiagTrack & AutoLogger Neutralizer
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_core_telemetry",
                number: 7,
                name: "Core Telemetry, DiagTrack & AutoLogger Neutralizer",
                summary: "Sets diagnostic telemetry policies to minimum, silences feedback prompts, disables DiagTrack and dmwappushservice, and disables AutoLogger-Diagtrack-Listener.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: true,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\DataCollection",
                    "AllowTelemetry",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection",
                    "AllowTelemetry",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\DataCollection",
                    "DoNotShowFeedbackNotifications",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\DataCollection",
                    "DisableOneSettingsDownloads",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Privacy",
                    "TailoredExperiencesWithDiagnosticDataEnabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Siuf\Rules",
                    "NumberOfSIUFInPeriod",
                    0,
                    None,
                ),
                service_disable("DiagTrack", ServiceStartType::Auto),
                service_disable("dmwappushservice", ServiceStartType::Demand),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Control\WMI\Autologger\AutoLogger-Diagtrack-Listener",
                    "Start",
                    0,
                    Some(1),
                ),
            ],
            guard: None,
        }),
        // #8 Windows Ads & ContentDeliveryManager Blocker
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_ads_cdm",
                number: 8,
                name: "Windows Ads & ContentDeliveryManager Blocker",
                summary: "Blocks consumer features, soft landing tips, silent AppX auto-installs, suggested content, advertising ID, and activity timeline upload.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\CloudContent",
                    "DisableWindowsConsumerFeatures",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\CloudContent",
                    "DisableSoftLanding",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                    "SilentInstalledAppsEnabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                    "SubscribedContent-338388Enabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                    "SubscribedContent-338389Enabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                    "SubscribedContent-353694Enabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                    "SubscribedContent-353696Enabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                    "SubscribedContent-310093Enabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo",
                    "Enabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\System",
                    "EnableActivityFeed",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\System",
                    "PublishUserActivities",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\System",
                    "UploadUserActivities",
                    0,
                    None,
                ),
            ],
            guard: None,
        }),
        // #9 Telemetry Scheduled Tasks Disabler
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_telemetry_tasks",
                number: 9,
                name: "Telemetry Scheduled Tasks Disabler",
                summary: "Disables Windows CEIP, Application Experience compatibility appraisers, disk diagnostic collector, feedback SIUF, WER QueueReporting, and Maps update tasks.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: None,
            },
            rules: vec![
                task_disable(
                    r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser",
                ),
                task_disable(r"\Microsoft\Windows\Application Experience\ProgramDataUpdater"),
                task_disable(r"\Microsoft\Windows\Application Experience\StartupAppTask"),
                task_disable(r"\Microsoft\Windows\Application Experience\PcaPatchDbTask"),
                task_disable(r"\Microsoft\Windows\Autochk\Proxy"),
                task_disable(
                    r"\Microsoft\Windows\Customer Experience Improvement Program\Consolidator",
                ),
                task_disable(
                    r"\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip",
                ),
                task_disable(
                    r"\Microsoft\Windows\DiskDiagnostic\Microsoft-Windows-DiskDiagnosticDataCollector",
                ),
                task_disable(r"\Microsoft\Windows\Feedback\Siuf\DmClient"),
                task_disable(r"\Microsoft\Windows\Windows Error Reporting\QueueReporting"),
                task_disable(r"\Microsoft\Windows\Maps\MapsUpdateTask"),
            ],
            guard: None,
        }),
        // #10 3rd-Party Telemetry Blocker (NVIDIA / Office / Diagnostics)
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_third_party_telemetry",
                number: 10,
                name: "3rd-Party Telemetry Blocker (NVIDIA / Office / Diagnostics)",
                summary: "Disables NVIDIA NvTelemetryContainer service, disables Microsoft Office 16.0 client telemetry, and denies app diagnostic capability access.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: None,
            },
            rules: vec![
                service_disable("NvTelemetryContainer", ServiceStartType::Auto),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Policies\Microsoft\Office\16.0\Common\ClientTelemetry",
                    "DisableTelemetry",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Policies\Microsoft\Office\16.0\Common\ClientTelemetry",
                    "SendTelemetry",
                    3,
                    None,
                ),
                reg_sz(
                    RegHive::Hklm,
                    r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\appDiagnostics",
                    "Value",
                    "Deny",
                    Some("Allow"),
                ),
                reg_sz(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\appDiagnostics",
                    "Value",
                    "Deny",
                    Some("Allow"),
                ),
            ],
            guard: None,
        }),
        // #11 Classic Context Menu & Explorer Cleaner
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_classic_explorer",
                number: 11,
                name: "Classic Context Menu & Explorer Cleaner",
                summary: "Restores the classic Windows context menu, hides Explorer Gallery & Home hub, opens Explorer to This PC, shows file extensions, and hides sync provider ads.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: Some(
                    "Restart Windows Explorer (or sign out and back in) for context menu and navigation pane changes to take effect.",
                ),
            },
            rules: vec![
                reg_sz(
                    RegHive::Hkcu,
                    r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32",
                    "",
                    "",
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Classes\CLSID\{e88865ea-0e1c-4e20-9aa6-edcd0212c87c}",
                    "System.IsPinnedToNamespaceTree",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer",
                    "HubMode",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
                    "LaunchTo",
                    1,
                    Some(2),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
                    "HideFileExt",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
                    "ShowSyncProviderNotifications",
                    0,
                    Some(1),
                ),
            ],
            guard: None,
        }),
        // #12 Start Menu Bing, Taskbar & Lock Screen Cleaner
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "debloat_start_taskbar_lock",
                number: 12,
                name: "Start Menu Bing, Taskbar & Lock Screen Cleaner",
                summary: "Disables Bing web search in Start, dynamic search highlights, taskbar Chat/Task View clutter, Start recommendations, and Windows Spotlight lock screen overlays.",
                category: TweakCategory::DebloatAi,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Policies\Microsoft\Windows\Explorer",
                    "DisableSearchBoxSuggestions",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Search",
                    "BingSearchEnabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Search",
                    "CortanaConsent",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\SearchSettings",
                    "IsDynamicSearchBoxEnabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
                    "TaskbarMn",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
                    "ShowTaskViewButton",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
                    "Start_IrisRecommendations",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                    "RotatingLockScreenEnabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                    "RotatingLockScreenOverlayEnabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement",
                    "ScoobeSystemSettingEnabled",
                    0,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\CloudContent",
                    "DisableWindowsSpotlightFeatures",
                    1,
                    None,
                ),
            ],
            guard: None,
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn m1_debloat_catalog_integrity() {
        let items = tweaks();
        assert_eq!(items.len(), 12, "Module 1 must provide exactly 12 tweaks");

        let mut ids = HashSet::new();
        let mut numbers = Vec::new();

        for t in &items {
            let m = t.meta();
            assert_eq!(m.category, TweakCategory::DebloatAi);
            assert!(ids.insert(m.id), "Duplicate tweak id: {}", m.id);
            numbers.push(m.number);
        }

        numbers.sort_unstable();
        let expected: Vec<u16> = (1..=12).collect();
        assert_eq!(numbers, expected, "Tool numbers must cover 1..=12");
    }
}
