<p align="center">
  <img src="src-tauri/icons/icon.png" alt="Tsuzuri" width="128" height="128" />
</p>

<h1 align="center">Tsuzuri</h1>

<p align="center">
  在自己的電腦上把影片與音訊轉成字幕，並翻譯、校對。
</p>

<p align="center">
  <a href="https://github.com/elct9620/tsuzuri/releases/latest"><img src="https://img.shields.io/github/v/release/elct9620/tsuzuri" alt="Release" /></a>
  <a href="https://github.com/elct9620/tsuzuri/actions/workflows/ci.yml"><img src="https://github.com/elct9620/tsuzuri/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/elct9620/tsuzuri" alt="License" /></a>
</p>

<p align="center">
  <a href="README.md">English</a> ·
  <a href="https://github.com/elct9620/tsuzuri/releases/latest">下載</a> ·
  <a href="https://portaly.cc/aotoki/product/lV2gJTEFE090h6x1zXhj">贊助</a>
</p>

![Tsuzuri 在影片與波形旁編輯雙語字幕](docs/images/screenshot.png)

## 功能

音訊與文字不會離開電腦，轉錄與翻譯引擎也隨 App 內建。

| 功能 | 內容 |
|---|---|
| 轉錄 | whisper.cpp，可開 VAD |
| 翻譯 | llama.cpp，依詞彙表翻譯 |
| 校對 | 波形、對照、版本 |
| 說話者 | 自動辨識或命名，一併匯出 |
| 匯出 | SRT 或純文字，可雙語 |
| 腳本 | 自己的巨集與匯出格式 |

## 安裝

從 [Releases](https://github.com/elct9620/tsuzuri/releases) 下載對應平台的安裝檔。

| 平台 | 下載 | 內建的 whisper.cpp、llama.cpp |
|---|---|---|
| Windows x64 | NSIS 安裝檔（`*-setup.exe`）或 MSI | Vulkan 版 |
| macOS（Apple Silicon） | `.dmg` | Metal 版 |
| Linux x64 | `.deb` 或 `.rpm` | Vulkan 版 |

安裝檔也內建 ffmpeg。顯示卡驅動程式不支援 Vulkan，或想改用 CUDA 等版本時，請在 App 裡指定執行檔。Tsuzuri 沒有程式碼簽章，第一次開啟時會出現警告。

### 驗證下載

每個版本都附上 `SHA256SUMS`，列出每個檔案的校驗碼。在下載的資料夾執行：

```bash
shasum -a 256 -c SHA256SUMS --ignore-missing   # macOS、Linux
Get-FileHash <檔案>                            # Windows PowerShell
```

Windows 請把印出的校驗碼與 `SHA256SUMS` 裡該檔案那一行比對。

### macOS

App 沒有經過 Apple 公證，macOS 會擋下第一次開啟。把 App 移到「應用程式」後，在終端機執行一次，移除隔離標記：

```bash
xattr -dr com.apple.quarantine /Applications/Tsuzuri.app
```

### Windows

Windows 第一次開啟時可能遇到兩種情況：

| 情況 | 做法 |
|---|---|
| 出現「Windows 已保護您的電腦」 | 點「其他資訊」，再選「仍要執行」 |
| App 打不開 | 安裝 [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)（Windows 11 已內建） |

### Linux

套件已宣告內建引擎需要的 libgomp、libvulkan 等函式庫，用套件管理員安裝就會一併裝好：

```bash
sudo apt install ./Tsuzuri_<version>_amd64.deb      # Debian、Ubuntu
sudo dnf install ./Tsuzuri-<version>-1.x86_64.rpm   # Fedora
```

### 更新

| 時機 | 會發生什麼 |
|---|---|
| 開啟 Tsuzuri | 檢查有沒有新版本 |
| 任何時候 | 設定 →「版本與更新」→「檢查更新」 |
| 按下「更新」 | 下載、驗證、安裝、重啟 |
| 任務進行中 | 無法更新 |
| 不想啟動時檢查 | 在「版本與更新」關閉 |

啟動時會到 tsuzuri.aotoki.me 檢查所選更新通道，有新版本就以通知提供「更新」。更新會下載與你安裝時同一種的安裝檔，驗證簽章後才停止引擎並安裝；按下「更新」之前不會下載任何東西。Linux 安裝時會像 `apt`、`dnf` 一樣詢問密碼。

#### 更新通道

| 更新通道 | 會收到 |
|---|---|
| 穩定版（預設） | 正式發布的版本 |
| 預覽版 | 每次開發建置與正式版 |

在設定 →「版本與更新」切換通道。預覽版會標示以哪個正式版為基礎與建置時間。從預覽版切回穩定版後，會等下一個正式版再更新；也可以按「立即退回穩定版」馬上裝回目前的正式版。rpm 套件只有穩定版。

## 開始使用

```
  開啟 ▾ → 目錄 ─▶ 選資源 ─▶ 轉錄 ─▶ 翻譯 ─▶ 校對 ─▶ 匯出 ▾
```

| 步驟 | 位置 |
|---|---|
| 開啟目錄 | 「開啟」→「開啟目錄」 |
| 選影片 | 左側資源清單 |
| 轉錄 | 「轉錄」後「開始轉錄」 |
| 翻譯 | 「翻譯」後選語言 |
| 校對 | 點一段字幕就從那裡播 |
| 匯出 | 「匯出」→ 選格式 |

開啟的目錄即為專案，檔名相同的影片、音訊與字幕歸成同一份資源。模型在第一次使用時下載，見[模型](#模型)。

## 模型

在設定選擇模型；下表的預設模型在第一次使用時下載。

| 用途 | 格式 | 預設模型 |
|---|---|---|
| 轉錄 | whisper.cpp GGML（`.bin`） | [Breeze-ASR-25](https://huggingface.co/tsuzuri-app/Breeze-ASR-25-ggml)（中文）、[Whisper large-v3-turbo 與 large-v3](https://huggingface.co/ggerganov/whisper.cpp) |
| VAD（開啟時） | whisper.cpp GGML（`.bin`） | [Silero v6.2.0](https://huggingface.co/ggml-org/whisper-vad) |
| 翻譯 | GGUF | [Qwen3-4B-Instruct-2507](https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF)、[PLaMo 3 Translate 2B](https://huggingface.co/pfnet/plamo-3-translate-2b-GGUF) 與 [0.8B](https://huggingface.co/pfnet/plamo-3-translate-0.8b-GGUF) |
| 說話者辨識 | GGUF | [Nemotron-3-Diarization](https://huggingface.co/nvidia/Nemotron-3-Diarization) |

PLaMo 只會翻譯，所以用它時沒有自我檢查與滾動摘要。它的檔案較小，需要的記憶體也較少。

### PLaMo 授權

Built with PLaMo。PLaMo 模型採用 [PLaMo Community License](https://plamo.preferredai.jp/info/plamo-community-license-en)，第一次下載前 Tsuzuri 會顯示條款並請你同意。

| 用途 | 條款的要求 |
|---|---|
| 個人或學術 | 不必登記 |
| 工作、營利或公司內部 | [先登記](https://forms.gle/mTL8tBLrMYXKNZD56)，年營收不超過 10 億日圓 |
| 公開譯文 | 不必標示，書籍、論文這類長篇除外 |

以條款全文為準，這張表只是摘要。

### 模型來源

| 來源 | 做法 |
|---|---|
| 預設模型 | 下載到 Hugging Face 快取 |
| 電腦上的檔案 | 這個用途格式的任一檔案 |
| Hugging Face repository | 這個用途能用的任一檔案 |
| 需要登入的 repository | 使用 `hf auth login` 的 token |
| 單一專案 | 另外指定轉錄與翻譯模型 |

Hugging Face 快取和其他 Hugging Face 工具共用，已經在裡面的檔案不會再下載。專案可以依語言選自己的模型，例如日文專案用日文模型。

## 腳本

用 Ruby 腳本加上自己的巨集與匯出格式，例如訪談逐字稿的版面。把 `.rb` 檔放進 **設定** → **整體** → **腳本** → **開啟資料夾** 打開的資料夾。

| 範例 | 加上 |
|---|---|
| [`merge_runs.rb`](examples/scripts/merge_runs.rb) | 合併說話者連續段落的巨集 |
| [`translate_sentences.rb`](examples/scripts/translate_sentences.rb) | 把切開的句子接回再翻譯的巨集 |
| [`transcribe_interview.rb`](examples/scripts/transcribe_interview.rb) | 從錄音做到譯文的巨集 |
| [`export_interview_transcript.rb`](examples/scripts/export_interview_transcript.rb) | 從錄音做到逐字稿的巨集 |
| [`tsv_numbered.rb`](examples/scripts/tsv_numbered.rb) | 依說話者編號的 TSV 匯出 |
| [`transcript.rb`](examples/scripts/transcript.rb) | 依說話者分輪的逐字稿匯出 |

腳本讀到字幕的複本，回傳新的段落或文字，由 Tsuzuri 檢查後寫入，每次編輯算一步復原。巨集也能轉錄、辨識說話者、翻譯、執行其他巨集與匯出。腳本碰不到檔案與網路。腳本 API 見 [docs/design.md](docs/design.md) 第 14 章。

### 專案的腳本

專案可以帶著自己的腳本，分享專案資料夾時會一起過去。

```
talks/
├── .tsuzuri/scripts/lab.rb
└── ep01.mp4
```

在 **設定** → **整體** → **腳本** 信任之前都不會執行，可以先查看內容。信任只記在你的電腦，腳本改過就要再信任一次。

### 腳本除錯

腳本印出的內容寫進專案資料夾裡的檔案，每次執行都重新開始，執行後的通知可以直接開啟。錯誤會寫出檔名與行號，例如 `interview.rb:12: undefined method`。

```ruby
# interview.rb
p context.snapshot.segments.size   # .tsuzuri/logs/interview.rb.log 裡是 42
```

## 參與開發

建置、執行與測試的方式見 [CONTRIBUTING.zh-TW.md](CONTRIBUTING.zh-TW.md)。

## 贊助

| 位置 | 連結 |
|---|---|
| Portaly | [贊助 Tsuzuri](https://portaly.cc/aotoki/product/lV2gJTEFE090h6x1zXhj) |
| App 裡 | 設定 →「關於」→「贊助」 |

Tsuzuri 免費且開放原始碼，贊助讓開發能持續下去。

## 授權

Tsuzuri 以 [Apache License 2.0](LICENSE) 授權。內建引擎與隨附一切的授權，收錄在設定 →「關於」的授權頁。模型各有自己的條款，PLaMo 的見 [PLaMo 授權](#plamo-授權)。
