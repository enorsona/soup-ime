# rime/ —— 四端共享的 Rime 配置

soup-ime 启动时把这里的 yaml（以及 `../data/*/` 下的数据）同步到 Rime 用户目录，各平台行为完全一致。

| 文件 | 类型 | 作用 |
|---|---|---|
| `soup_default.yaml` | 受管（会覆盖） | 方案列表（中文、日文）、Shift 切中英、`Ctrl+Shift+Space` 切中日、F4 方案选单、页大小 |
| `soup_punctuation.yaml` | 受管 | 统一标点（中文一份、日文变体一份） |
| `soup_japanese.schema.yaml` | 受管 | 原创日文方案；词典是 `../data/japanese/soup_japanese.dict.yaml` |
| `default.custom.yaml` | **桩文件**（只创建一次） | `__include: soup_default:/patch`，你的个人补丁写在它后面 |
| `luna_pinyin_simp.custom.yaml` | **桩文件** | 中文方案引用统一标点 |

规则：`*.custom.yaml` 是你的个人文件，soup-ime **只在不存在时创建，永不覆盖**；其余文件每次启动按内容同步。

## 方案与数据来源

- **中文**：`luna_pinyin_simp`（朙月拼音·简化字）。数据来自 librime / 鼠须管自带的 rime-data，运行时只读引用，**不放进本仓库**（rime-luna-pinyin 是 LGPL-3.0，见 `../THIRD_PARTY.md`）。以后想换雾凇拼音等，只改 `soup_default.yaml` 的 `schema_list`（注意对方的许可证）。
- **日文**：`soup_japanese`，方案文件是原创的；词典由 `scripts/gen-japanese-dict.sh` 从固定版本的 Mozc 开源词典转换而来（许可见 `../data/japanese/`）。写法：Hepburn 为主，也认 si/ti/tu/hu/zi、sya/tya/zya、nn、`n'`；长音用 `-`；翻页用 PageUp/PageDown 或 `=`（`-` `,` `.` 在日文里不翻页）。
- **英文**：Rime 的 ascii 模式（单击 Shift），不需要单独方案。

## 用户目录

soup-ime 默认**不**和鼠须管共用 `~/Library/Rime`：两个前端同时打开同一个用户词库会抢 LevelDB 锁。
默认目录：

- macOS：`~/Library/Application Support/SoupIME/rime`
- Linux：`~/.local/share/soup-ime/rime`
- Windows：`%APPDATA%\SoupIME\rime`

想沿用现有词库，可在 `soup-ime.toml` 的 `[rime] user_data_dir` 指过去（前提是不再同时运行鼠须管）。
跨设备同步用户词典用 Rime 自带的 `sync_dir` + `installation.yaml`。
