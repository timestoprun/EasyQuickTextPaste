# EasyQuickTextPaste

[繁體中文](README.md)

**Paste frequently used text with a keyboard shortcut.** EasyQuickTextPaste is a portable Windows text snippet tool. Save support replies, email sign-offs, or multiline notes as text groups. Press **Ctrl + the tilde key**, pick a group, and paste it where you were typing.

- **Keep the line breaks.** Add text groups as needed. Each group keeps its original line breaks and blank lines.
- **Choose with the keyboard or mouse.** Use number keys for the first nine groups, or use the arrows or mouse to select any group.
- **Set it up your way.** Change the shortcut, choose English or Traditional Chinese, and decide whether to start the app at Windows sign-in. Text groups are stored locally.

[Download the v0.4.0 portable ZIP for Windows 11 x64](https://github.com/timestoprun/EasyQuickTextPaste/releases/download/v0.4.0/EasyQuickTextPaste-v0.4.0-Windows-x64.zip). The source is [MIT-licensed](LICENSE) and open to forks, changes, and redistribution.

## How to use

1. Extract the Windows x64 ZIP and run `EasyQuickTextPaste.exe`. Use the app's notification-area icon to open Settings or quit.
2. In Settings, select **+ Add text group** and enter or paste your text. Add as many groups as needed, then select **Save**.
3. Put your cursor where the text should go and press **Ctrl plus the tilde key**. On a standard US keyboard, this is the key to the left of `1`. Shift is unnecessary.
4. Press `1` to `9`, click a group, or select it with the arrow keys and press Enter. Scroll to find groups 10 and above. The picker skips blank groups and keeps all other group numbers. Press Esc to close it.

Settings lets you change the shortcut, switch between Traditional Chinese and English, or start the app when you sign in to Windows. If you move the executable with startup enabled, launch it from its new location and save Settings to update the startup path. You can turn off startup from Settings before removing the app.

Settings are stored locally as plain-text JSON at `%LOCALAPPDATA%\QuickTextPaste\settings.json`. Choosing a group replaces the current clipboard contents. If Windows cannot return focus to the original field or the target app runs at a higher privilege level, return to the field and press Ctrl+V to paste manually.

Open **About** from the tray menu to see the version and release date. [Changelog](CHANGELOG.md)

## Build from source

Use the Rust 1.100.0 GNU toolchain and the llvm-mingw 20261117 msvcrt x86_64 package on Windows 11 x64. Extract llvm-mingw and add its `bin` directory to the current PowerShell PATH so `windres` and `dlltool` are available. [Rust windows-gnu target](https://doc.rust-lang.org/rustc/platform-support/windows-gnu.html) · [llvm-mingw 20261117](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261117)

```powershell
rustup toolchain install 1.100.0-x86_64-pc-windows-gnu
$rustSysroot = rustup run 1.100.0-x86_64-pc-windows-gnu rustc --print sysroot
$env:Path = "$(Join-Path $rustSysroot 'lib/rustlib/x86_64-pc-windows-gnu/bin');$env:Path"
Get-Command windres, dlltool
$env:RUSTFLAGS = '-C linker=rust-lld -C linker-flavor=ld.lld -C link-self-contained=yes'
rustup run 1.100.0-x86_64-pc-windows-gnu cargo test --locked
rustup run 1.100.0-x86_64-pc-windows-gnu cargo build --locked --release
```

Find the build at `target\release\easy-quick-text-paste.exe`. The packaged executable can be named `EasyQuickTextPaste.exe`.

## Contributing

Open an issue to report a bug or suggest a feature. For bug reports, include the version shown in About, your Windows version, and the steps to reproduce the issue. To contribute code, fork the repository, run the tests above, and open a pull request.

Releases take their version from `Cargo.toml` and their date from `RELEASE_DATE`. To show a GitHub link in About, set `EASY_QUICK_TEXT_PASTE_REPOSITORY` to the project's GitHub repository URL before building.

## License

Project source is available under the MIT License. [MIT License](LICENSE) · [Third-party notices](THIRD-PARTY-NOTICES.txt)
