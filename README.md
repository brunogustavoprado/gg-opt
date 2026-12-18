# GG-OPT v3.0 — Mega Suite Nativa de Otimização Windows

**GG-OPT** é um aplicativo `.exe` nativo em **Rust + egui + Win32 API**, projetado para transformar o Windows 10/11 com responsividade e leveza estilo Linux — sem Electron, sem WebView2, sem bloatware e sem placebos da era XP.

## Novidades da v3.0 (Mega Update — 100 Ferramentas + Exterminador IFEO + Regedit Profundo)
- **100 Ferramentas Nativas em 10 Módulos** (zero placebos: todas validadas para Windows 10/11):
  - **Módulo 8 — Regedit Kernel, GPU & UI (#57–#68)**: Consolidação dinâmica `SvcHostSplitThresholdInKB`, `DistributeTimers`, `CoalescingTimerInterval`, `PowerThrottlingOff`, `CrashDumpEnabled=0`, UI instantânea (`MenuShowDelay=0`, `WaitToKillAppTimeout=2000`, `AutoEndTasks`, `VisualFXSetting=2`), `DisableOverlays=1` (Win11 24H2), `TdrDelay`, `DpiMapIommuContiguous`, NVIDIA HDCP/DPC, AMD `StutterMode/DeLag/FlipQueueSize` e Escudo IFEO.
  - **Módulo 9 — Regedit Rede AFD & Storage (#69–#78)**: `AFD` UDP fast-path (`FastSendDatagramThreshold=1500`, `DoNotHoldNicBuffers=1`), `TcpAckFrequency/TCPNoDelay` apenas em interfaces ativas, `Dnscache` sem cache negativo, `LanmanWorkstation`, `NtfsDisableLastAccessUpdate=0x80000001`, `stornvme IdlePowerMode=0` e `StorPort` telemetry off.
  - **Módulo 10 — Linux-Lean, AutoLoggers & Power GUIDs (#79–#100)**: 20+ **ETW AutoLoggers** (`Start=0`), GUIDs ocultos (`PERFEPP=0`, `PERFBOOSTPOL=100`, `LATENCYHINTPERF=100`, `SUB_INTSTEER MODE=4`), matriz profunda de serviços Win32 + templates por usuário (`CDPUserSvc`, `WpnUserService`, `OneSyncSvc`, `cbdhsvc`) e remoção de Features/Capabilities via DISM.
- **Exterminador de Processos Ruins & Bloqueio IFEO Anti-Respawn** (`exterminator.rs`): Encerra processos inúteis (`Widgets.exe`, `CompatTelRunner.exe`, `WerFault.exe`, `PhoneExperienceHost.exe`, `OneDrive.exe`, `MicrosoftEdgeUpdate.exe`, `GoogleUpdate.exe`, `AdobeARM.exe`, `CCXProcess.exe`, `Overwolf.exe`, `EpicWebHelper.exe`, etc.), desativa serviços/tarefas que os ressuscitam e aplica bloqueio `Image File Execution Options` (`Debugger=%windir%\System32\systray.exe`), mantendo uma lista blindada para nunca tocar em `WmiPrvSE.exe`, `TextInputHost.exe`, `msedgewebview2.exe`, `NVDisplay.Container.exe`, etc.
- **Aba Regedit Profundo**: Visualização ao vivo de `Chave Regedit : Valor Atual -> Valor Otimizado` com aplicação individual ou pacotes 1-clique (`Regedit Seguro` / `Linux-Lean`).

## Novidades da v2.0 (Cockpit Pro em PT-BR)
- **Processos & Killer Ao Vivo**: Lista processos ordenados por RAM (MB) / Threads / Nome, com ações imediatas de **Matar (`TerminateProcess`)**, **Suspender/Resumir (`NtSuspendProcess`)**, **Trim Working Set**, **Prioridade**, **Afinidade por Núcleo** e **Modo Foco (Matar/Reviver `explorer.exe`)**.
- **Limpeza Profunda (GB)**: Scanner real de 8 categorias (`%TEMP%`, `Windows\Temp`, `Prefetch`, `SoftwareDistribution`, `DeliveryOptimization`, `CrashDumps/Minidump`, `Shader Caches` NVIDIA/AMD/DX, `WER`) com cálculo de tamanho exato e limpeza segura.
- **Gerenciadores Reais**: Desinstalador individual de Apps UWP/AppX (com proteção para Store/Winget/VCLibs), controle direto de Serviços Win32 e Quarentena estilo Autoruns (`AutorunsDisabled`) para inicialização.
- **Overclock de Monitor + VRR + DDC/CI**: Leitura automática do EDID nativo (`W x H @ Hz`), gerador **CVT-RB2 / QFT LVT** com **Watchdog 15s**, editor de faixa **FreeSync/VRR (`0xFD`)** e sliders reais de **Brilho/Contraste DDC/CI (`dxva2.dll`)**.
- **Tabela Interativa PCIe MSI & Interrupt Affinity**: Toggle direto de MSI Mode (`MSISupported`) + grade visual de núcleos `C0..CN` para GPU, USB xHCI, Rede e NVMe, além de **Benchmark DNS** com aplicação 1-clique.
- **Auto-Game Boost Persistente**: Salva preferências e watchlist de jogos em `%ProgramData%\GG-OPT\config.json` e dispara limpeza de Standby RAM + Timer 0.5 ms automaticamente quando o jogo abre.

## Destaques
- **Binário único nativo**: Compilado com `LTO=fat` e `panic=abort`, consumindo ~15–28 MB de RAM em idle.
- **56 Ferramentas Nativas em 7 Módulos**:
  1. **Debloat Mestre, IA & Telemetria** (#1–#12): Recall, Copilot, Edge, OneDrive, AppX Allowlist, Widgets, DiagTrack, Ads, Scheduled Tasks, Classic Explorer.
  2. **RAM, Kernel & Processos** (#13–#24): ISLC Auto-Cleaner, Mem Reduct (`NtSetSystemInformation`), `DisablePagingExecutive`, Memory Compression/SysMain, ProBalance, Hybrid CPU/X3D CPU Sets, EcoQoS/IO Priority, Game Mode Suspender, `Win32PrioritySeparation`, Services Stripper, Timer Resolution 0.5ms + `MeasureSleep`, Core Parking & GG-OPT Power Plan.
  3. **GPU, Display & Overclock de Monitor** (#25–#35): CRU-Lite (`EDID_OVERRIDE` + CVT-RB2 + Watchdog 15s), QFT / Large Vertical Total, VRR Range Editor, SetupAPI Hot-Restarter, DWM/MPO/HAGS/FSO, Presentation Mode Auditor, NVAPI DRS, AMD ULPS / NVIDIA P0, sRGB Clamp & Vibrance, DDC/CI OSD, DisplayConfig & Shader Cache Cleaner.
  4. **Rede Ultra-Baixa Latência** (#36–#41): NIC Advanced Properties, TCP/IP + MMCSS + Nagle, DNS Benchmarker & DoH, QoS DSCP 46, Telemetry Firewall Blocker, Bufferbloat/Jitter & Path MTU.
  5. **Input, USB, Áudio & Kernel Boot** (#42–#47): PCIe MSI Mode, Interrupt Affinity Mapper, USB Power & xHCI Topology, MarkC 1:1 Mouse Curve & HID Queue, BCDedit Kernel Clock + Anti-HPET Guard, DPC/ISR Latency Profiler & Audio MMCSS.
  6. **Storage, Filesystem & Boot Limpo** (#48–#52): NVMe APST & ASPM, NTFS Write-Amplification, TRIM & SMART Health, Fast Startup / `hiberfil.sys` & Boot Event 100, Autoruns-Style Startup & ShellEx Quarantine.
  7. **Updates, Segurança & Motor Anti-Quebra** (#53–#56): Windows Update Security-Only, VBS/HVCI Toggle, CPU Mitigations & Defender Privacy, Pre-Flight Safety Engine & Driver-Update Guard.
- **Segurança First**: Dry-Run Diff Preview antes de aplicar qualquer mudança, Ponto de Restauração nativo (`SRSetRestorePointW`), Snapshot JSON + `emergency_rollback.reg` utilizável no WinRE/Safe Mode.

## Build (Windows x86_64 MSVC)
```powershell
cargo test --workspace
cargo build --release
```

O binário final será gerado em `target\release\gg-opt.exe`.

## Uso CLI
```powershell
gg-opt.exe --list
gg-opt.exe --profile safe --dry-run
gg-opt.exe --audit
```
