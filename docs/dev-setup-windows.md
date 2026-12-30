# Windows Development Setup Guide (`libpush3`)

> **Target Toolchain:** Rust `stable-x86_64-pc-windows-gnu` + MSYS2 `MINGW64` GCC  
> **Why GNU instead of MSVC?** Using `x86_64-pc-windows-gnu` avoids installing 6+ GB of Visual Studio Build Tools and matches the exact MinGW-w64 ABI required by VCV Rack 2 (`vcv-push3`), so **one toolchain builds everything**.

---

## 1. Prerequisites (CLI-First Install)

### 1.1 Install Git & MSYS2

In **PowerShell**:

```powershell
winget install Git.Git
winget install MSYS2.MSYS2
```

*(Accept the default MSYS2 installation directory: `C:\msys64`.)*

### 1.2 Install MinGW-w64 GCC & Build Tools

Launch the **MSYS2 MINGW64** shell:
- Start Menu → search **`MSYS2 MINGW64`**, **or** run directly:
  ```powershell
  C:\msys64\mingw64.exe
  ```
- **Important:** Always use **`MSYS2 MINGW64`** — *not* `MSYS2 MSYS` and *not* `MSYS2 UCRT64`.

Inside the `MSYS2 MINGW64` shell, update packages and install the toolchain:

```bash
pacman -Syu
# If pacman asks to close the terminal after core updates, reopen MSYS2 MINGW64 and continue:
pacman -S --needed mingw-w64-x86_64-toolchain make git zip unzip zstd
```

### 1.3 Add MinGW-w64 to Windows User `PATH`

Back in **PowerShell**:

```powershell
$currentPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($currentPath -notlike "*C:\msys64\mingw64\bin*") {
    [Environment]::SetEnvironmentVariable("Path", "$currentPath;C:\msys64\mingw64\bin", "User")
}
```

**Close and reopen PowerShell** so the updated `PATH` takes effect.

### 1.4 Install Rust (`rustup`) & Switch Default Toolchain to GNU

```powershell
winget install Rustlang.Rustup
```

Close and reopen PowerShell, then switch Rust to the GNU toolchain (this avoids the MSVC `linker 'link.exe' not found` error and uses MSYS2's `gcc` linker):

```powershell
rustup default stable-x86_64-pc-windows-gnu
```

### 1.5 Install Local Dev & Quality-Gate Tools

```powershell
cargo install just cargo-deny cbindgen
```

*(Optional for local code coverage reports:)*

```powershell
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov
```

---

## 2. Verify Your Toolchain

Run in a fresh **PowerShell** window:

```powershell
rustc --version
cargo --version
rustup show active-toolchain
gcc --version
just --version
cargo deny --version
cbindgen --version
cargo clippy --version
cargo fmt --version
```

Expected highlights:
- `rustup show active-toolchain` → `stable-x86_64-pc-windows-gnu (default)`
- `gcc --version` → `gcc.exe (... Built by MSYS2 project) ...`

---

## 3. Ableton Push 3 Driver Check (No Zadig!)

> **CRITICAL:** **Do NOT use Zadig** to overwrite Ableton's official Push 3 display driver. Doing so breaks Ableton Live's Push 3 display integration. `libpush3` uses `nusb` to talk directly to Microsoft's native **WinUSB** driver already installed by Ableton Live.

1. Connect Push 3 via USB-C and power it on in **Controller Mode**.
2. Close **Ableton Live** when running Direct USB/MIDI tools (`push3-probe`, `hil` tests) so the USB display interface and MIDI Live Port are free.
3. Verify Windows detects Push 3 (`VID_2982&PID_1969`) and that the display interface is bound to `WINUSB`:

```powershell
Get-PnpDevice | Where-Object { $_.InstanceId -match 'VID_2982' } | ForEach-Object {
    $svc = (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName 'DEVPKEY_Device_Service' -ErrorAction SilentlyContinue).Data
    [PSCustomObject]@{ Status = $_.Status; Class = $_.Class; Service = $svc; Name = $_.FriendlyName; Id = $_.InstanceId }
} | Format-Table -AutoSize
```

If the Push 3 display interface shows a missing driver (no `WINUSB` service) and you have Ableton Live installed, run Ableton's official redistributable installer as Administrator:
`C:\ProgramData\Ableton\Live <Version>\Redist\push2-display-driver-installer.exe` (or the Push 3 installer in that folder).

---

## 4. Common Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| `error: linker 'link.exe' not found` | Rust is using `stable-x86_64-pc-windows-msvc` without Visual Studio Build Tools. | Run `rustup default stable-x86_64-pc-windows-gnu` and verify `gcc --version` works in PowerShell. |
| `gcc` not found in PowerShell | `C:\msys64\mingw64\bin` not in User `PATH` or PowerShell not restarted. | Re-run Step 1.3 and open a new PowerShell window. |
| `Push3Error::DeviceBusy` | Ableton Live (or another MIDI/USB app) holds exclusive access to Push 3. | Close Ableton Live for Direct USB mode, or use `AbletonM4LBridgeTransport` inside Live (M2). |
