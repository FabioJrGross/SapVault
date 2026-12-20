<div align="center">

# 🔐 SAP Vault

**Encrypted local vault and one-click connection launcher for SAP GUI**

<p>
  <a href="./README.md">
    <img src="https://img.shields.io/badge/🇺🇸_English-2ecc9a?style=for-the-badge" alt="English" />
  </a>
  <a href="./README.pt-BR.md">
    <img src="https://img.shields.io/badge/🇧🇷_Português-1a263e?style=for-the-badge" alt="Português" />
  </a>
</p>

<p>
  <img src="https://img.shields.io/badge/Rust-2024_Edition-orange?style=flat-square&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/GUI-egui_/_eframe-2ecc9a?style=flat-square" alt="egui" />
  <img src="https://img.shields.io/badge/Platform-Windows-0078D6?style=flat-square&logo=windows" alt="Windows" />
  <img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="MIT License" />
</p>

</div>

---

## 💡 The Problem

Consultants, developers, and key users who work with multiple SAP systems (ECC, S/4HANA, Fiori, Solution Manager, etc.) across DEV, QAS, and PRD environments end up typing credentials repeatedly or resorting to insecure spreadsheets and plain-text notes.

**SAP Vault** solves this with a single, lightweight, portable desktop app: it stores your credentials in a strongly encrypted local file and launches SAP GUI directly into the chosen system, client, language, and optional transaction with one click.

> **📸 Landing screen:**
> ![SAP Vault Main Screen](docs/main-screen.png)

---

## ✨ Key Features

- **Organized by System & Environment:** Group connections by system (e.g., `ECC`, `S/4HANA`, `Solman`) and tabs (`DEV`, `QAS`, `PRD`).
- **Drag-and-Drop Reordering:** Reorder systems vertically and environment tabs horizontally.
- **Context Menu Actions:** Right-click any system or environment tab to **Rename** or **Delete** (with confirmation dialog).
- **One-Click SAP GUI Launch:** Launches `saplogon.exe` / `saplgpad.exe` or `sapshcut.exe` (when an optional SAP description / `sysname` is set).
- **Optional Transaction & Language Selection:** Quick buttons for `PT`, `EN`, `ES`, and `ZH`, plus a collapsible section for custom language codes, SID, client, transaction, and `sysname`.
- **Safe Team Templates (JSON):** Export your system/environment structure **without** usernames or passwords so teammates can import the layout and fill in only their own credentials.
- **Encrypted Backups (`.svlt`):** Export and import your full encrypted vault easily.
- **Multilingual UI:** Switch the interface between **Portuguese, English, Spanish, and Chinese** at any time.
- **Portable Executable:** Single `.exe` file with zero external runtime dependencies.

---

## 🛡️ Architecture & Security Highlights

All sensitive data stays **100% local** on your machine (`%LOCALAPPDATA%\SAP Vault\vault.svlt`).

- **Authenticated Encryption:** The vault payload is encrypted using **XChaCha20-Poly1305** with a random 24-byte nonce generated via OS CSPRNG (`getrandom`).
- **Key Derivation:** The encryption key is derived from your master password (minimum 10 characters) using **Argon2id** (`v0x13`, 64 MiB memory, 3 iterations, 1 lane) and a random 16-byte salt.
- **Additional Authenticated Data (AAD):** Vault metadata/format is bound via AAD to detect tampering. Any modified byte in the ciphertext prevents decryption.
- **Memory Hygiene:** Uses `zeroize` (`Zeroizing` + `Drop` implementations) to wipe keys, plaintext buffers, and passwords from memory when locked or dropped.
- **Undo History Protection:** Password fields explicitly clear `egui`'s undo buffer (`clear_undoer`) to prevent `Ctrl+Z` leaks.
- **Atomic File Writes:** Vault and settings files are saved via `atomicwrites` to avoid file corruption on unexpected shutdowns.
- **No Telemetry / No Launch Logs:** The app makes no network requests and writes no command-line logs to disk.

---

## ⚠️ Limitations & Trade-offs

- **Windows-Only Launch:** While the UI compiles with `egui`, SAP GUI launching (`saplogon.exe` / `sapshcut.exe`) is implemented for Windows.
- **Command-Line Password Passing:** To auto-logon into SAP GUI, the app passes `-pw="..."` as a command-line argument to `saplogon.exe` / `sapshcut.exe`. On Windows, other processes running under the same user or with administrative privileges (e.g., EDR/monitoring tools) can inspect process launch arguments. This is a limitation of SAP GUI's shortcut mechanism.
- **No Master Password Recovery:** If you forget your master password, there is no backdoor or recovery mechanism—the encrypted vault cannot be opened.
- **Unsigned Executable:** Release binaries are not code-signed, so Windows Defender SmartScreen or corporate antivirus tools may show an "unknown publisher" warning on first run.
- **Not a Replacement for Enterprise SSO:** Always follow your organization's information security policies before using credential helpers in production environments.

---

## 🚀 Installation

### Option 1: Portable Release (Recommended)

1. Go to the **[Releases](https://github.com/FabioJrGross/SapVault/releases/tag/v1.0)** page.
2. Download **`sap-vault.exe`** (and optionally the generic **`sap-vault-template.json`**).
3. Place `sap-vault.exe` in any folder you prefer and double-click to run—no installer or Rust runtime required.
4. On first launch, SAP Vault will automatically scan `C:\` for `saplogon.exe` / `saplgpad.exe` (or prompt you to select it manually).

*Prerequisites:* Windows 10/11 and **SAP GUI for Windows** installed.

<details>
<summary><b>Option 2: Build from Source (Rust)</b></summary>

Make sure you have [Rust](https://www.rust-lang.org/tools/install) (2024 edition) installed:

```powershell
git clone [https://github.com/FabioJrGross/SapVault.git](https://github.com/FabioJrGross/SapVault.git)
cd SapVault
cargo test
cargo build --release
```

The portable binary will be generated at `target\release\sap-vault.exe`.

</details>

---

## 📖 Usage Guide

1. **Create or Unlock Your Vault:** Set a master password (at least 10 characters) on first run, or import an existing `.svlt` backup.
   > **📸 New Vault:**
   > ![Unlock Vault](docs/new-vault.png)
   
2. **Add Systems & Environments (or Import a Template):**
   - Click **`+ Add system`** in the left sidebar (or **`Import template (.json)`** if your vault is empty).
   - Click **`+ New environment`** to create tabs like `DEV`, `QAS`, and `PRD`.
   - Use **`Show all fields`** to configure `SID`, `Client`, optional `Transaction`, optional `SAP description (sysname)`, and `Password`.

3. **Launch SAP GUI:**
   - Select the system and environment tab, choose your logon language (`PT`, `EN`, `ES`, `ZH`, or custom), and click **`Launch SAP`**.

4. **Organize & Maintain:**
   - **Drag and drop** systems or environment tabs to reorder them.
   - **Right-click** any item to **Rename** or **Delete**.
   - Use **`Export template`** to share your environment layout safely with colleagues (usernames and passwords are always stripped).
   - Use **`Lock vault`** when stepping away.

> **📸 All fields visible:**
> ![Environment Details](docs/all-fields.png)

---

## 🤖 About This Project (AI-Assisted Learning)

This project was built **with the assistance of AI** as a hands-on learning exercise exploring two goals:
1. Using **AI as a software development copilot**—iterating on architecture, security reviews, UI/UX refinements, and debugging.
2. Learning **Rust** (`egui`/`eframe`, cryptography crates, Windows process spawning) to build fast, lightweight, modern desktop applications.

---

## 📄 License

Distributed under the **MIT License**. See `LICENSE` for more information.