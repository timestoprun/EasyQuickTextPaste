# EasyQuickTextPaste

[English](README.en.md)

**用快捷鍵貼上常用文字。** EasyQuickTextPaste 是一款 Windows 免安裝工具。把每天要用的客服回覆、郵件結尾或多行表單備註存成文字組，要用時按 **Ctrl＋波浪號鍵** 叫出選單，選中一組便能貼回正在編輯的欄位。

EasyQuickTextPaste is a portable Windows text snippet tool for pasting saved multiline text with a keyboard shortcut.

- **可以存多行。** 依需要新增文字組，保存原本的換行和空行。
- **鍵盤就能完成。** 前九組可按數字鍵直選，所有組都能用滑鼠或方向鍵選取。
- **依習慣設定。** 支援繁中與英文、自訂快捷鍵，以及選擇是否在登入 Windows 時自動啟動。文字組儲存在本機。

使用 Windows 11 x64，可[下載 v0.4.0 免安裝 ZIP](https://github.com/timestoprun/EasyQuickTextPaste/releases/download/v0.4.0/EasyQuickTextPaste-v0.4.0-Windows-x64.zip) 直接試用。原始碼採 [MIT 授權](LICENSE)，歡迎 fork、修改與分享。

## 使用方式

1. 解壓 Windows x64 版 ZIP，執行 `EasyQuickTextPaste.exe`。設定和結束功能都在工作列通知區的工具圖示選單。
2. 開啟「設定」，按「＋ 新增文字組」輸入或貼入文字，可依需求增加多組。按「儲存」套用。
3. 把游標放到要貼上的欄位，按 **Ctrl＋波浪號鍵**。在一般美式鍵盤上是數字 1 左側的按鍵，免按 Shift。
4. 按 `1`～`9`、點選文字組，或用方向鍵選取後按 Enter。第 10 組起可捲動點選。空白組會略過，其他編號照原順序保留。按 Esc 可關閉選單。

設定內可修改快捷鍵、切換繁體中文或英文，以及啟用登入 Windows 後自動啟動。啟用後若搬動執行檔，從新位置開啟程式並再按一次「儲存」，即可更新自動啟動路徑。移除工具前可先在設定中關閉自動啟動。

設定以純文字 JSON 儲存在 `%LOCALAPPDATA%\QuickTextPaste\settings.json`。選取文字組時會取代目前的剪貼簿內容。若 Windows 無法將焦點交還原欄位或目標程式權限較高，可回到輸入位置後按 Ctrl+V 手動貼上。

在通知區選單開啟「關於」即可查看版本與發行日期。[變更紀錄](CHANGELOG.md)

## 從原始碼建置

在 Windows 11 x64 上使用 Rust 1.100.0 的 GNU 工具鏈及 llvm-mingw 20261117 的 msvcrt x86_64 套件。解壓 llvm-mingw 並把其 `bin` 目錄加入目前 PowerShell 的 PATH，使 `windres` 和 `dlltool` 可用。[Rust windows-gnu 目標](https://doc.rust-lang.org/rustc/platform-support/windows-gnu.html) · [llvm-mingw 20261117](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261117)

```powershell
rustup toolchain install 1.100.0-x86_64-pc-windows-gnu
$rustSysroot = rustup run 1.100.0-x86_64-pc-windows-gnu rustc --print sysroot
$env:Path = "$(Join-Path $rustSysroot 'lib/rustlib/x86_64-pc-windows-gnu/bin');$env:Path"
Get-Command windres, dlltool
$env:RUSTFLAGS = '-C linker=rust-lld -C linker-flavor=ld.lld -C link-self-contained=yes'
rustup run 1.100.0-x86_64-pc-windows-gnu cargo test --locked
rustup run 1.100.0-x86_64-pc-windows-gnu cargo build --locked --release
```

產物位於 `target\release\easy-quick-text-paste.exe`。打包時可用 `EasyQuickTextPaste.exe` 作為執行檔名稱。

## 參與開發

歡迎開 Issue 回報問題或提出建議。回報時請附上「關於」畫面的版本、Windows 版本和重現步驟。要提交改動，可 fork 儲存庫，執行上面的測試，再開 Pull Request。

發行時從 `Cargo.toml` 取得版本，從 `RELEASE_DATE` 取得日期。若要在「關於」顯示 GitHub 連結，建置前將 `EASY_QUICK_TEXT_PASTE_REPOSITORY` 設為專案的 GitHub 儲存庫網址。

## 授權

專案原始碼採 MIT 授權。[MIT 授權全文](LICENSE) · [第三方授權聲明](THIRD-PARTY-NOTICES.txt)
