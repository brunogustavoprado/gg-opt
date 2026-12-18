# GG-OPT — Master Architecture & 56-Tool Specification

## 1. Philosophy
Transform Windows 10/11 into a lean, low-latency, Linux-like workstation and gaming platform using a **single native Rust `.exe`** (~6–12 MB, < 30 MB idle RAM) with **zero Electron/WebView2/.NET dependencies**, full **Dry-Run Diff Preview**, **Windows System Restore Points**, and **1-Click JSON + `.reg` Emergency Rollback**.

## 2. Crate Architecture
- `gg-opt-win32`: Direct Win32 / `ntdll.dll` / `SetupAPI` / `SCM` / `Advapi32` FFI layer.
- `gg-opt-sysinfo`: Hardware & OS guards (Win10 vs Win11 24H2+, RAM size, Laptop vs Desktop, GPU vendor, NVMe detection).
- `gg-opt-core`: `Tweak` trait, `DeclarativeTweak`, `ProfileTier` (`Safe`, `Gamer`, `ProLinuxMinimal`, `Extreme`), `SnapshotEngine`.
- `gg-opt-telemetry`: Background 1 Hz sampler (CPU, RAM, Timer Resolution, Process Count) + ISLC Standby Auto-Cleaner & ProBalance daemons.
- `gg-opt-tweaks`: 7 modules containing 56 native optimization tools.
- `gg-opt-ui`: Native dark-mode `egui` / `eframe` dashboard with live sparklines, module tabs, Monitor OC calculator, DNS benchmarker, and Diff Preview modal.
- `gg-opt-app`: Final binary entrypoint supporting both GUI and `--list` / `--audit` / `--profile <tier> --dry-run` CLI modes.

## 3. Complete 56-Tool Catalog
1. **Module 1 — Debloat & AI (#1–#12)**: Recall Stripper, Copilot Blocker, Edge Debloater/EEA Uninstaller, OneDrive Uninstaller, UWP/AppX Allowlist Manager, Widgets/Feeds/Cortana, DiagTrack/AutoLogger Telemetry, Ads/ContentDeliveryManager, Scheduled Tasks, 3rd-Party Telemetry, Classic Explorer/Context Menu, Start Menu Bing/Taskbar/Lock Screen.
2. **Module 2 — Kernel, RAM & CPU (#13–#24)**: ISLC Auto-Cleaner, Mem Reduct Multi-List Cleaner, Kernel Paging (`DisablePagingExecutive`) & Fixed Pagefile, Memory Compression & SysMain, ProBalance Restraint, Hybrid CPU/AMD X3D CPU Sets, Background I/O/Page/EcoQoS, Game Mode Process/Service Suspender, `Win32PrioritySeparation`, Services Stripper (Manual/Minimal/Extreme), Timer Resolution 0.5ms + `MeasureSleep`, Core Parking/C-States & GG-OPT Power Plan.
3. **Module 3 — GPU & Monitor OC (#25–#35)**: Monitor OC & Safe EDID Override (CVT-RB2 + 15s watchdog), QFT/LVT Calculator, FreeSync/VRR Range Editor, SetupAPI GPU Hot-Restarter, DWM/MPO/HAGS/FSO/Flip Model, Presentation Mode Auditor (ETW), NVIDIA NVAPI DRS, GPU Power-State Stabilizer (P0/ULPS), sRGB Clamp & Per-Game Vibrance, DDC/CI Monitor OSD, DisplayConfig/HDR Switcher + Shader Cache Cleaner.
4. **Module 4 — Network Latency (#36–#41)**: NIC Advanced Properties, TCP/IP + MMCSS + Nagle, DNS Latency Benchmarker & DoH, Game QoS/DSCP 46, Telemetry Firewall Blocker, Bufferbloat/Jitter & Path MTU.
5. **Module 5 — Input, USB & DPC (#42–#47)**: PCIe MSI Mode, Topology-Aware Interrupt Affinity, USB Power & xHCI Topology, HID Queue & MarkC 1:1 Mouse Curve, BCDedit Clock & Anti-HPET Guard, DPC/ISR Latency Profiler & Audio MMCSS.
6. **Module 6 — Storage & Boot (#48–#52)**: NVMe APST & PCIe ASPM, NTFS Write-Amplification, SSD TRIM & SMART Health, Fast Startup/`hiberfil.sys` & Boot Event 100, Autoruns-Style Startup & ShellEx Quarantine.
7. **Module 7 — Updates & Safety (#53–#56)**: Windows Update Security-Only Policy, VBS/HVCI Toggle, CPU Mitigations & Defender Privacy, Pre-Flight Safety Engine & Driver-Update Guard.
