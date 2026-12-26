<p align="center">
  <a href="https://github.com/fluffysnaff/fluffy-injector/releases/latest">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/hero-dark.png">
      <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/hero-light.png">
      <img src="docs/assets/readme/hero-dark.png" alt="The word fluffy in pink and violet fur, with a syringe labeled injector pushing hooks.dll into it as the running process notepad.exe" width="100%">
    </picture>
  </a>
</p>

<h3 align="center">Soft name. Sharp needle.</h3>

<p align="center">
  Load your DLL into a running Windows program.<br>
  Change the code, rebuild, and inject again without closing it.
</p>

<p align="center">
  <a href="https://github.com/fluffysnaff/fluffy-injector/releases/latest"><b>Download for Windows</b></a> |
  <a href="#inject-something-in-30-seconds">Quick start</a> |
  <a href="docs/cli.md">Command line</a> |
  <a href="docs/building.md">Build from source</a>
</p>

<p align="center">
  <a href="https://github.com/fluffysnaff/fluffy-injector/releases/latest"><img src="https://img.shields.io/github/v/release/fluffysnaff/fluffy-injector?color=a855f7&label=release" alt="Latest release"></a>
  <a href="https://github.com/fluffysnaff/fluffy-injector/releases"><img src="https://img.shields.io/github/downloads/fluffysnaff/fluffy-injector/total?color=2aa6ff&label=downloads" alt="Total downloads"></a>
  <a href="https://github.com/fluffysnaff/fluffy-injector/actions/workflows/rust.yml"><img src="https://github.com/fluffysnaff/fluffy-injector/actions/workflows/rust.yml/badge.svg" alt="Build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-ff5fb8" alt="MIT license"></a>
</p>

## Rebuild while your DLL is loaded

Windows locks a DLL while a program has it loaded, so your next build fails until you close that program. Turn on **Copy on inject** and the program loads a temporary copy. Your build output stays free.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/rebuild-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/rebuild-light.png">
    <img src="docs/assets/readme/rebuild-dark.png" alt="Plain inject: the running program holds overlay.dll and the rebuild fails with linker error LNK1104. Copy on inject: the program holds a temporary copy, the rebuild exits with code 0, and the program is still running." width="100%">
  </picture>
</p>

Both results come from the released executable. [See the test and run it yourself](docs/measurements.md).

## Inject something in 30 seconds

Get the portable executable. There is nothing to install.

```powershell
$url = "https://github.com/fluffysnaff/fluffy-injector/releases/latest/download/fluffy_injector.exe"
irm $url -OutFile fluffy_injector.exe
```

**With the app:** open `fluffy_injector.exe`, select a process, drag in your DLLs, and select **Inject**.

**From a terminal:**

```powershell
.\fluffy_injector.exe --copy notepad.exe C:\hooks.dll | Out-Host
```

Want it on your PATH and in the Start menu? Use `FluffyInjector-<version>-setup.exe` from the [latest release](https://github.com/fluffysnaff/fluffy-injector/releases/latest).

## Faster than you can switch windows

One executable under 2 MB is both the desktop app and the command line.

| Inject command | Median time, start to exit |
| --- | --- |
| Plain | **13.1 ms** |
| With `--copy` | **29.9 ms** |

[30 runs each on a Ryzen 9 9950X](docs/measurements.md#time-for-one-command), with a small DLL.

## It follows your program through restarts

<p align="center">
  <img src="assets/screenshot.png" alt="Fluffy Injector with a favorite process selected, two DLLs checked, and Copy on inject turned on" width="682">
</p>

Your program crashed and restarted? The process list refreshes twice a second, and Fluffy Injector selects the new process by name. If several processes share the name, it asks you to choose.

Your DLL list, checked files, favorites, last target, and window layout are saved. Check several DLLs to inject them together. Right-click a process to pin it to the top or block it from the list. `Ctrl+O` adds a DLL and `Ctrl+F` filters processes.

## Put it in your build script

One line after your build loads the new DLL into the program you are testing. This uses the command that the setup program adds to your PATH.

```powershell
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

fluffy_injector --copy my_app.exe target\release\overlay.dll | Out-Host
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
```

`| Out-Host` makes PowerShell wait for the result. Exit code `0` means every DLL is loaded, `1` means an injection failed, and `2` means the arguments or the process name need fixing. The [command-line guide](docs/cli.md) has every option.

Two things to know about `--copy`:

- Each new version loads next to the old one. If two versions cannot run together, make your DLL unload itself before you inject again.
- Windows keeps the copy locked while it is loaded, so you will normally see a `Could not remove temp DLL` warning. The injection still worked. You can delete the copies in `%TEMP%\fluffy-injector` after the program closes.

## How the needle works

Fluffy Injector uses the documented Windows loader. All of it is in one short file, [`injector.rs`](src/core/injector.rs):

1. Open the target process with only the five access rights that injection needs.
2. If a DLL with the same file name is already loaded, report success and stop. `--copy` uses a new name, so it always loads your latest build.
3. Write the DLL path into the target's memory.
4. Start a thread there that calls `LoadLibraryW` with that path.
5. Wait up to 30 seconds for the thread, then report success or the error.

**Know the limits.** It loads 64-bit DLLs into 64-bit processes. If the target runs as administrator, run Fluffy Injector as administrator too. It does not manually map DLLs, hide them, or bypass protected processes and anti-cheat software. Use it on programs you own or have permission to modify.

## Join in

Found a bug or have an idea? [Open an issue](https://github.com/fluffysnaff/fluffy-injector/issues). Please open one before a pull request, so we can agree on the change first. The [changelog](CHANGELOG.md) lists what is new.

If Fluffy Injector saves you a restart today, give it a star so the next person finds it.

Built in Rust with [taut](https://crates.io/crates/taut), [wraith-rs](https://crates.io/crates/wraith-rs), and [windows-rs](https://github.com/microsoft/windows-rs). Released under the [MIT License](LICENSE).
