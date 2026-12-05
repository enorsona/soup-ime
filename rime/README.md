# rime/ —— 四端共享的 Rime 配置

这里的文件会被复制到 soup-ime 的 Rime 用户目录，各平台行为完全一致：

| 文件 | 作用 |
|---|---|
| `default.custom.yaml` | 方案列表（中文、日文）、Shift 切中英、`Ctrl+Shift+Space` 切中日、F4 方案选单 |
| `soup_punctuation.yaml` | 统一标点（中文一份、日文变体一份） |
| `luna_pinyin_simp.custom.yaml` | 中文方案引用统一标点 |
| `japanese.custom.yaml` | 日文方案引用统一标点 |

## 方案来源（没有自造词库）

- 中文：`luna_pinyin_simp`（朙月拼音·简化字），librime 官方方案，鼠须管 / 小狼毫 / fcitx5-rime 都自带。
  以后想换成雾凇拼音（iDvel/rime-ice）之类，只改 `default.custom.yaml` 的 `schema_list`。
- 日文：[gkovacs/rime-japanese](https://github.com/gkovacs/rime-japanese)（schema_id `japanese`），用东风破安装：

  ```bash
  bash rime-install gkovacs/rime-japanese   # https://github.com/rime/plum
  ```

  未安装时 Rime 部署会跳过它，中文照常可用。
- 英文：Rime 的 ascii 模式（单击 Shift），不需要单独方案。

## 用户目录

soup-ime 默认**不**和鼠须管共用 `~/Library/Rime`：两个前端同时打开同一个用户词库会抢 LevelDB 锁。
默认目录：

- macOS：`~/Library/Application Support/SoupIME/rime`
- Linux：`~/.local/share/soup-ime/rime`
- Windows：`%APPDATA%\SoupIME\rime`

想沿用现有词库，可在 `soup-ime.toml` 的 `[rime] user_data_dir` 指过去（前提是不再同时运行鼠须管）。
跨设备同步用户词典用 Rime 自带的 `sync_dir` + `installation.yaml`。
