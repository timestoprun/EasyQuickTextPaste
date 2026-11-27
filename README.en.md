# EasyQuickTextPaste

[繁體中文](README.md)

**Still opening an old email to copy your signature?** EasyQuickTextPaste is a portable Windows text snippet tool. Save your signature, support replies, or form notes once. Next time, press **Ctrl + the tilde key** in the field where you're typing and pick a snippet. Line breaks and blank lines come with it.

**[Download the portable ZIP for Windows 11 x64](https://github.com/timestoprun/EasyQuickTextPaste/releases/download/v0.4.0/EasyQuickTextPaste-v0.4.0-Windows-x64.zip)** · [v0.4.0 release candidate notes](https://github.com/timestoprun/EasyQuickTextPaste/releases/tag/v0.4.0)

## Try it with a support reply

1. Extract the ZIP and run `EasyQuickTextPaste.exe`. Open **Settings** from the app's notification-area icon.
2. Select **+ Add text group**, paste these two lines into group 1, then select **Save**.

   ```text
   Thanks for getting in touch.
   Could you send your order number so we can check its status?
   ```

3. In an email reply, press **Ctrl + the tilde key** (to the left of 1 on a US keyboard, with no Shift), release the keys, then press **1**. Both lines appear at the cursor.

Try saving your signature in group 2 and a form note in group 3. Number keys select groups 1 through 9. For any group, you can click it or use the arrow keys and Enter. The picker skips empty groups and keeps the other group numbers. Press Esc to close it.

## Settings and clipboard

Settings lets you change the shortcut, switch between Traditional Chinese and English, or start the app when you sign in to Windows. If you move the executable with startup enabled, launch it from its new location and save Settings to update the startup path. You can turn off startup from Settings before removing the app.

Settings are stored locally as plain-text JSON at `%LOCALAPPDATA%\QuickTextPaste\settings.json`. Choosing a group replaces the current clipboard contents. If Windows cannot return focus to the original field or the target app runs at a higher privilege level, return to the field and press Ctrl+V to paste manually.

Open **About** from the tray menu to see the version and release date. [Changelog](CHANGELOG.md)

## Share with a teammate

> If you keep typing the same support reply, try EasyQuickTextPaste. Press a shortcut in Windows, pick your saved reply, and paste it with the line breaks intact. Unzip it to get started. Your snippets stay on your computer. [Get EasyQuickTextPaste on GitHub](https://github.com/timestoprun/EasyQuickTextPaste)
>
> #Windows #Productivity #OpenSource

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
