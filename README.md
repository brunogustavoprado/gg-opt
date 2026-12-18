<div align="center">

<a href="https://github.com/brunogustavoprado/gg-opt">
  <img src="docs/assets/banner.png" alt="GG-OPT Hero Banner" width="100%" />
</a>

<br/><br/>

<!-- Animated Typing Header -->
<a href="https://github.com/brunogustavoprado/gg-opt">
  <img src="https://readme-typing-svg.demolab.com?font=Inter&weight=700&size=22&duration=2800&pause=900&color=5E72FF&center=true&vCenter=true&multiline=false&width=760&height=42&lines=100+Ferramentas+Nativas+para+Windows+10%2F11;3.6+MB+%C2%B7+Bin%C3%A1rio+%C3%9Anico+em+Rust+%C2%B7+Zero+Electron;Overclock+de+Monitor+EDID+%2B+Watchdog+15s;Exterminador+IFEO+Anti-Respawn+%2B+Regedit+Profundo;Snapshot+JSON+%2B+Rollback+1-Clique+e+WinRE+.reg" alt="GG-OPT Highlights" />
</a>

<br/>

<!-- Status & Tech Badges -->
<p>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/RUST-100%25_NATIVO-5E72FF?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" /></a>
  <a href="https://github.com/brunogustavoprado/gg-opt/releases"><img src="https://img.shields.io/badge/EXE_SIZE-3.64_MB-2DD4A0?style=for-the-badge&logo=windows&logoColor=white" alt="3.64 MB" /></a>
  <img src="https://img.shields.io/badge/FERRAMENTAS-100_REAIS-5E72FF?style=for-the-badge&logo=lightning&logoColor=white" alt="100 Ferramentas" />
  <img src="https://img.shields.io/badge/TESTES-52%2F52_PASSANDO-2DD4A0?style=for-the-badge&logo=checkmarx&logoColor=white" alt="52 Testes Passando" />
  <a href="https://github.com/brunogustavoprado/gg-opt/actions"><img src="https://img.shields.io/github/actions/workflow/status/brunogustavoprado/gg-opt/release.yml?branch=main&style=for-the-badge&label=CI%20BUILD&color=2DD4A0" alt="CI Status" /></a>
  <a href="https://github.com/brunogustavoprado/gg-opt/releases/latest"><img src="https://img.shields.io/github/v/release/brunogustavoprado/gg-opt?style=for-the-badge&label=RELEASE&color=5E72FF" alt="Latest Release" /></a>
  <a href="https://github.com/brunogustavoprado/gg-opt/stargazers"><img src="https://img.shields.io/github/stars/brunogustavoprado/gg-opt?style=for-the-badge&color=F5B041" alt="GitHub Stars" /></a>
</p>

<br/>

<!-- Custom SVG Download Button -->
<a href="https://github.com/brunogustavoprado/gg-opt/releases/latest">
  <img src="docs/assets/download-button.svg" alt="Baixar GG-OPT v3.2 EXE Nativo" width="440" />
</a>

<br/>

<sub>
  <a href="https://github.com/brunogustavoprado/gg-opt/releases/latest"><b>Download Direto (Releases)</b></a>
  &nbsp;&nbsp;•&nbsp;&nbsp;
  <a href="https://github.com/brunogustavoprado/gg-opt/actions"><b>Builds do CI (Artifacts)</b></a>
  &nbsp;&nbsp;•&nbsp;&nbsp;
  <a href="#-catálogo-completo-das-100-ferramentas"><b>Ver as 100 Ferramentas</b></a>
  &nbsp;&nbsp;•&nbsp;&nbsp;
  <a href="#-segurança--rollback-winre"><b>Segurança & Rollback</b></a>
</sub>

</div>

<br/>
<p align="center"><img src="docs/assets/divider.svg" width="100%" alt="divider" /></p>
<br/>

## ⚡ Por que o GG-OPT existe?

O Windows 10 e o Windows 11 vêm carregados de telemetria, serviços em segundo plano, *ETW AutoLoggers* gravando no SSD, *Widgets/WebView2* devorando RAM e configurações de energia conservadoras que geram micro-stutters e input lag.

O **GG-OPT** nasceu para transformar o Windows em uma estação de trabalho e jogos com a **leveza e responsividade do Linux**, sem instalar bloatware para remover bloatware:

- **Zero Electron, zero WebView2, zero .NET Runtime:** binário único de **3,64 MB** escrito em **Rust + `egui` + Win32 / NT API**, consumindo ~18–28 MB de RAM.
- **Zero placebos da era Windows XP:** cada uma das **100 ferramentas** foi auditada contra a documentação do Windows 10/11 — chaves mortas/nocivas como `LargeSystemCache=1`, `DisablePagingExecutive=1`, `csrss.exe` Realtime, `EnablePreemption=0` e `TcpDelAckTicks` foram **intencionalmente banidas**.
- **Transparência cirúrgica:** antes de gravar qualquer bit, você vê o **Dry-Run Diff** exato (`Antes -> Depois`), cria automaticamente um **Ponto de Restauração** + **Snapshot JSON** + **`emergency_rollback.reg`** para recuperação via Modo de Segurança / WinRE, e acompanha tudo com **Barra de Progresso Ao Vivo**.

---

## 🎨 Visual Showcase — "Carbon & Precision"

<div align="center">
<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/assets/preview-dashboard.png" alt="Dashboard Carbon & Precision" width="100%" />
      <br/>
      <b>Cockpit de Performance</b><br/>
      <sub>Medidores radiais de 240°, Score do Sistema, sparklines ao vivo, perfis 1-clique e Auto-Game Boost</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/assets/preview-modules.png" alt="Módulos Avançados GG-OPT" width="100%" />
      <br/>
      <b>Módulos Interativos de Hardware</b><br/>
      <sub>PCIe MSI & Core Grid, Overclock EDID/VRR + DDC/CI, Exterminador IFEO e Regedit Diff</sub>
    </td>
  </tr>
</table>
</div>

---

## ⚔️ Comparativo: GG-OPT vs. Outras Soluções

| Critério | **GG-OPT v3.2** | Apps em Electron / WebView2 | Scripts `.bat` / `.ps1` Cegos |
| :--- | :---: | :---: | :---: |
| **Tamanho & Consumo** | **3,64 MB (`~20 MB RAM`)** | 120–300 MB (`~250 MB RAM`) | Leve, porém sem interface |
| **API Nativa Win32 / `ntdll`** | ✅ **Direto no Kernel/SCM/SetupAPI** | ❌ Depende de WebView2 | ❌ Spawn de dezenas de shells |
| **Overclock de Monitor (CVT-RB2 / QFT / VRR)** | ✅ **EDID_OVERRIDE + Watchdog 15s** | ❌ | ❌ |
| **Controle Hardware DDC/CI (`dxva2.dll`)** | ✅ **Sliders Brilho / Contraste** | ❌ | ❌ |
| **Exterminador IFEO Anti-Respawn** | ✅ **18 alvos + lista blindada** | ⚠️ Básico | ❌ Quebra apps críticos |
| **Prévia Dry-Run + Snapshot `.reg` WinRE** | ✅ **Automático em toda ação** | ⚠️ Parcial | ❌ Irreversível |
| **Barra de Progresso & Relatório por Item** | ✅ **Streaming ao vivo** | ⚠️ Genérico | ❌ Texto corrido |

---

## 🏛️ Arquitetura Nativa em 7 Crates

```mermaid
flowchart LR
    UI["gg-opt-ui<br/>(egui Carbon & Precision)"] --> CORE["gg-opt-core<br/>(Trait Tweak · Diff · Snapshot)"]
    UI --> TEL["gg-opt-telemetry<br/>(ISLC · ProBalance · Game Boost)"]
    CORE --> TWEAKS["gg-opt-tweaks<br/>(10 Módulos · 100 Ferramentas)"]
    TWEAKS --> SYS["gg-opt-sysinfo<br/>(OS · RAM · Laptop · GPU · NVMe)"]
    CORE --> WIN32["gg-opt-win32<br/>(Registry · SCM · ntdll · SetupAPI · dxva2)"]
    TWEAKS --> WIN32
    TEL --> WIN32
    APP["gg-opt-app<br/>(EXE 3.64 MB + CLI + UAC)"] --> UI
    APP --> CORE
```

---

## 🧩 Destaques das 10 Abas do Cockpit

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>🎯 Exterminador IFEO & Killer Ao Vivo</h3>
      <ul>
        <li><b>Exterminador Anti-Respawn (18 alvos):</b> mata <code>Widgets.exe</code>, <code>CompatTelRunner.exe</code>, <code>WerFault.exe</code>, <code>PhoneExperienceHost.exe</code>, <code>OneDrive.exe</code>, <code>MicrosoftEdgeUpdate.exe</code>, <code>GoogleUpdate.exe</code>, <code>AdobeARM.exe</code>, <code>CCXProcess.exe</code>, <code>Overwolf.exe</code>, <code>EpicWebHelper.exe</code> e aplica trava IFEO.</li>
        <li><b>Blindagem Rígida:</b> recusa bloquear processos vitais (<code>WmiPrvSE.exe</code>, <code>TextInputHost.exe</code>, <code>msedgewebview2.exe</code>, <code>NVDisplay.Container.exe</code>, <code>dwm.exe</code>).</li>
        <li><b>Processos Ao Vivo:</b> barra visual de RAM, Matar, Pausar/Resumir (<code>NtSuspendProcess</code>), Trim Working Set, Prioridade e Afinidade CPU + <b>Modo Foco (Matar/Reviver <code>explorer.exe</code>)</b>.</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>🖥️ Display OC, VRR, PCIe MSI & Limpeza</h3>
      <ul>
        <li><b>Monitor Overclock (CRU-Lite):</b> lê resolução/Hz nativos do EDID, calcula <b>CVT-RB2</b> e <b>QFT (Large Vertical Total)</b>, grava <code>EDID_OVERRIDE</code> e reinicia a GPU via <b>SetupAPI</b> com <b>Watchdog de 15s</b>.</li>
        <li><b>VRR & DDC/CI:</b> edita limites FreeSync/VRR (<code>0xFD</code>) e ajusta Brilho/Contraste físico direto no monitor via <code>dxva2.dll</code>.</li>
        <li><b>PCIe MSI & Core Grid:</b> toggle de MSI Mode + grade visual <code>C0..CN</code> para isolar GPU/USB/Rede fora do Núcleo 0.</li>
        <li><b>Limpeza Profunda (GB):</b> scanner de 8 diretórios reais (Temp, Prefetch, Windows Update, CrashDumps, Shader Caches) + <b>Benchmark DNS</b> 1-clique.</li>
      </ul>
    </td>
  </tr>
</table>

> [!IMPORTANT]
> **Leveza Real no Windows ("Linux-Lean"):** Além dos ajustes de interface (`MenuShowDelay="0"`, `WaitToKillAppTimeout="2000"`, `AutoEndTasks="1"`, `VisualFXSetting=2`), o **Módulo 10** desativa 20+ **ETW AutoLoggers** (`Start=0`), consolida `SvcHostSplitThresholdInKB` conforme sua RAM, ajusta GUIDs ocultos de energia (`PERFEPP=0`, `SUB_INTSTEER MODE=4`, `LATENCYHINTPERF=100`) e gerencia serviços por usuário (`CDPUserSvc`, `WpnUserService`, `OneSyncSvc`, `cbdhsvc`).

> [!WARNING]
> **Perfil `Extreme` e Anti-Cheats:** O perfil `Extreme` inclui toggles como **VBS / HVCI** (`#54`) e **Mitigações Spectre/Meltdown** (`#55`). Anti-cheats de kernel modernos (como **Valorant Vanguard** e **FACEIT AC**) podem exigir HVCI/VBS ativados no Windows 11 — revise a prévia antes de confirmar e reinicie o PC após aplicar alterações de Kernel/Registro.

---

<details>
<summary><b>📦 Catálogo Completo das 100 Ferramentas (Clique para expandir os 10 Módulos)</b></summary>

<br/>

| Módulo | Faixa | Ferramentas & Escopo | Arquivo |
| :--- | :---: | :--- | :--- |
| **1. Debloat Mestre & IA** | `#01 – #12` | Recall & Click-To-Do, Copilot, Edge Policy, OneDrive, UWP/AppX Allowlist, Widgets/Cortana, DiagTrack, Ads/ContentDeliveryManager, Scheduled Tasks, Telemetria NVIDIA/Office, Explorer Clássico, Start Menu/Bing | [`m1_debloat.rs`](crates/gg-opt-tweaks/src/m1_debloat.rs) |
| **2. Kernel, RAM & CPU** | `#13 – #24` | ISLC Standby Auto-Cleaner, Mem Reduct (`NtSetSystemInformation`), Paging Executive, SysMain/Compression, ProBalance, `HeteroPolicy`, EcoQoS, Game Mode Trimmer, `Win32PrioritySeparation`, Services Stripper, Timer `0.5 ms` + `MeasureSleep`, Core Parking | [`m2_kernel_ram.rs`](crates/gg-opt-tweaks/src/m2_kernel_ram.rs) |
| **3. GPU & Monitor OC** | `#25 – #35` | EDID Override CVT-RB2 + Watchdog 15s, QFT/LVT, VRR Range Auditor, SetupAPI GPU Hot-Restart, DWM/MPO/HAGS/FSO, PresentMon Auditor, NVIDIA DRS, GPU P0 / AMD ULPS & Deep Sleep, sRGB/Vibrance, DDC/CI, Shader Cache Cleaner | [`m3_gpu_display.rs`](crates/gg-opt-tweaks/src/m3_gpu_display.rs) |
| **4. Rede Ultra-Baixa Latência** | `#36 – #41` | NIC Advanced (EEE/FlowControl/InterruptMod/RSS), TCP/IP + MMCSS, DNS Benchmarker & Win11 DoH, QoS DSCP 46, Firewall `GGOpt Telemetry`, Bufferbloat & Path MTU | [`m4_network.rs`](crates/gg-opt-tweaks/src/m4_network.rs) |
| **5. Input, USB & DPC** | `#42 – #47` | PCIe MSI Mode Scanner, Interrupt Affinity Mapper, USB Selective Suspend & xHCI Power, MarkC 1:1 Raw Mouse, BCDedit Kernel Clock + Anti-HPET Guard, Áudio MMCSS | [`m5_input_usb.rs`](crates/gg-opt-tweaks/src/m5_input_usb.rs) |
| **6. Storage & Boot Limpo** | `#48 – #52` | NVMe APST & PCIe ASPM, NTFS Write-Amp, SSD TRIM & SMART, Clean Cold Boot (`HiberbootEnabled=0`) & `hiberfil.sys`, Startup/ShellEx Audit | [`m6_storage_boot.rs`](crates/gg-opt-tweaks/src/m6_storage_boot.rs) |
| **7. Updates & Segurança** | `#53 – #56` | Windows Update Security-Only + Block Driver Overwrites, VBS/HVCI Toggle, CPU Mitigations & Defender Spynet Privacy, Pre-Flight Safety Engine & Driver Guard | [`m7_system_safety.rs`](crates/gg-opt-tweaks/src/m7_system_safety.rs) |
| **8. Regedit Kernel, GPU & UI** | `#57 – #68` | `SvcHostSplitThresholdInKB` dinâmico, `DistributeTimers`, `CoalescingTimerInterval=0`, `PowerThrottlingOff`, `CrashDumpEnabled=0`, `MenuShowDelay="0"` / `AutoEndTasks="1"`, `VisualFXSetting=2`, Hooks Acessibilidade, `DisableOverlays=1` (24H2), `TdrDelay`/`DpiMapIommuContiguous`, `dxgkrnl` Power, NVIDIA HDCP/DPC, AMD `StutterMode/DeLag/FlipQueueSize`, Escudo IFEO | [`m8_regedit_kernel_ui.rs`](crates/gg-opt-tweaks/src/m8_regedit_kernel_ui.rs) |
| **9. Regedit Rede AFD & Disco** | `#69 – #78` | `AFD` UDP fast-path (`FastSendDatagramThreshold=1500`, `DoNotHoldNicBuffers=1`), `TcpAckFrequency/TCPNoDelay` por placa ativa, `Dnscache` sem cache negativo, `LanmanWorkstation/Server`, `NtfsDisableLastAccessUpdate=0x80000001`, `stornvme IdlePowerMode=0`, `StorPort` telemetry off, `EnablePrefetcher=0`, LockScreen/TabTip off, WU no-wake | [`m9_regedit_net_storage.rs`](crates/gg-opt-tweaks/src/m9_regedit_net_storage.rs) |
| **10. Linux-Lean & AutoLoggers** | `#79 – #100` | 20+ ETW AutoLoggers (`Start=0`), `PERFEPP=0`, `PERFBOOSTPOL=100`, `LATENCYHINTPERF=100`, `SUB_INTSTEER MODE=4`, `SUB_SLEEP`, Serviços Tier 1/2/3 + Templates por usuário, DISM Optional Features & Capabilities, Políticas Chrome/Edge/UWP/SmartScreen | [`m10_linux_lean.rs`](crates/gg-opt-tweaks/src/m10_linux_lean.rs) |

</details>

---

## 💻 Modo CLI & Compilação Local

> [!TIP]
> Você pode auditar todo o seu sistema ou visualizar o diff exato de qualquer perfil **sem alterar nada** usando o modo CLI:

```powershell
# Listar todas as 100 ferramentas nativas
.\gg-opt.exe --list

# Auditar o status atual (Applied / Partial / Default) no seu PC
.\gg-opt.exe --audit

# Prévia completa (Dry-Run) de um perfil sem modificar o Windows
.\gg-opt.exe --profile safe --dry-run
.\gg-opt.exe --profile extreme --dry-run

# Abrir a interface gráfica em modo somente leitura (sem prompt UAC)
.\gg-opt.exe --no-elevate
```

### Build a partir do código-fonte (Windows 10/11 x64 MSVC)
```powershell
git clone https://github.com/brunogustavoprado/gg-opt.git
cd gg-opt
cargo test --workspace
cargo build --release
# Binário gerado em: target\release\gg-opt.exe
```

---

## 🛡️ Segurança & Rollback WinRE

Toda alteração executada em lote gera automaticamente em `%ProgramData%\GG-OPT\snapshots\<timestamp>_<perfil>\`:
1. **`manifest.json`** — registro com hash **SHA-256** e o estado exato anterior de cada chave, serviço ou tarefa.
2. **`emergency_rollback.reg`** — arquivo padrão do Registro do Windows para restaurar tudo em 1 clique até mesmo pelo **Modo de Segurança / WinRE**.
3. **`emergency_rollback.cmd`** — script de restauração rápida offline.

---

<p align="center"><img src="docs/assets/divider.svg" width="100%" alt="divider" /></p>

<div align="center">

Feito em **Rust puro** com foco obsessivo em performance real, segurança e transparência.<br/>
Se o **GG-OPT** deixou o seu Windows mais leve e rápido, deixe uma ⭐ no repositório!

<br/>

<a href="https://github.com/brunogustavoprado/gg-opt/stargazers">
  <img src="https://img.shields.io/badge/DEIXAR_UMA_ESTRELA-⭐_GG--OPT-5E72FF?style=for-the-badge" alt="Star GG-OPT" />
</a>

</div>
