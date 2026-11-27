# EasyQuickTextPaste

[English](README.en.md)

**回信時，還要翻舊郵件找簽名檔嗎？** EasyQuickTextPaste 是 Windows 免安裝的常用文字貼上工具。把簽名、客服回覆或表單備註存一次，以後在輸入欄按 **Ctrl＋波浪號鍵**，選一組就能貼上整段，連空行也會保留。

**[下載 Windows 11 x64 免安裝 ZIP](https://github.com/timestoprun/EasyQuickTextPaste/releases/download/v0.4.0/EasyQuickTextPaste-v0.4.0-Windows-x64.zip)** · [v0.4.0 候選版說明](https://github.com/timestoprun/EasyQuickTextPaste/releases/tag/v0.4.0)

## 試貼第一段客服回覆

1. 解壓縮 ZIP，執行 `EasyQuickTextPaste.exe`。在工作列通知區打開工具圖示的選單，選「設定」。
2. 按「＋ 新增文字組」，把下面兩行存成第 1 組，按「儲存」。

   ```text
   您好，已收到您的來信。
   請提供訂單編號，方便我們查詢進度。
   ```

3. 在郵件回覆欄按 **Ctrl＋波浪號鍵**（一般美式鍵盤上數字 1 左邊那顆鍵，免按 Shift），放開後按 **1**。兩行回覆就會貼在游標位置。

還可以把簽名檔存成第 2 組、表單備註存成第 3 組。第 1 到 9 組都能按數字鍵選取，所有組都能用滑鼠或方向鍵加 Enter 選取。空白組會略過，其他組號照原順序保留。按 Esc 可關閉選單。

## 設定與剪貼簿

設定內可修改快捷鍵、切換繁體中文或英文，以及啟用登入 Windows 後自動啟動。啟用後若搬動執行檔，從新位置開啟程式並再按一次「儲存」，即可更新自動啟動路徑。移除工具前可先在設定中關閉自動啟動。

設定以純文字 JSON 儲存在 `%LOCALAPPDATA%\QuickTextPaste\settings.json`。選取文字組時會取代目前的剪貼簿內容。若 Windows 無法將焦點交還原欄位或目標程式權限較高，可回到輸入位置後按 Ctrl+V 手動貼上。

在通知區選單開啟「關於」即可查看版本與發行日期。[變更紀錄](CHANGELOG.md)

## 分享給同事

> 如果你每天都在重打同一段客服回覆，可以試試 EasyQuickTextPaste。在 Windows 按快捷鍵選一段，整段回覆就會貼好，換行也在。解壓即可用，文字組存在自己的電腦。[GitHub 介紹與下載](https://github.com/timestoprun/EasyQuickTextPaste)
>
> #Windows工具 #工作效率 #開源軟體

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
