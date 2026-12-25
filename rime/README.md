# rime/ —— 四端共享的 Rime 配置

soup-ime 启动时把这里的 yaml（以及 `../data/*/` 下的数据）同步到 Rime 用户目录，各平台行为完全一致。

| 文件 | 类型 | 作用 |
|---|---|---|
| `default.yaml` | 受管（会覆盖） | 自带的默认配置：方案列表（全拼、日文、九宫格）、Shift 切中英、F4 方案选单、页大小 |
| `soup_pinyin.schema.yaml` | 受管 | 原创全拼方案（默认中文）；词典是 `../data/pinyin/soup_pinyin.dict.yaml` |
| `soup_t9.schema.yaml` | 受管 | 原创九宫格方案，与全拼共用同一份词典 |
| `soup_japanese.schema.yaml` | 受管 | 原创日文方案；词典是 `../data/japanese/soup_japanese.dict.yaml` |
| `soup_punctuation.yaml` | 受管 | 统一标点（中文一份、日文变体一份） |
| `default.custom.yaml` | **桩文件**（只创建一次） | 只有注释和 `patch: {}`，你的个人补丁写在这里 |

规则：`*.custom.yaml` 是你的个人文件，soup-ime **只在不存在时创建，永不覆盖**；其余文件每次启动按内容同步。
旧版本留下的 `soup_default.yaml`、引用它的 `default.custom.yaml`、`luna_pinyin_simp.custom.yaml` 已无用，升级后手工删掉即可。

## 方案与数据来源（全部 MIT / 宽松许可，没有 copyleft）

- **中文全拼** `soup_pinyin`：无声调，ü 用 `v`；整句、首字母简拼（`nh`、`zhg`）、用户词频学习（`soup_pinyin.userdb`）、连续上屏学新词；`enable_correction: false`，没有模糊音/自动纠错规则。词典由 `scripts/gen-pinyin-dict.sh` 从 jieba + pinyin-data + phrase-pinyin-data 生成（均为 MIT，见 `../data/pinyin/NOTICE.md`）。不依赖 luna_pinyin / essay / opencc，也不读取鼠须管的共享数据。
- **九宫格** `soup_t9`：2=abc 3=def 4=ghi 5=jkl 6=mno 7=pqrs 8=tuv 9=wxyz，1 或空格是音节分隔。数字被输入占用，所以选词键是字母 `a s d f g h j`。同一份词典（table）、独立的 prism（`translator/prism: soup_t9`，否则会覆盖全拼的 prism——这是个坑）和独立的用户词库。当前数字串对应哪些拼音音节（给以后的“拼音选择栏”）由 `ime-core::t9` 提供，`soup-cli --t9 DIGITS` 可以看。桌面上 `Ctrl+Shift+T` 进入。
- **日文** `soup_japanese`：方案文件是原创的；词典由 `scripts/gen-japanese-dict.sh` 从固定版本的 Mozc 开源词典转换而来（许可见 `../data/japanese/`）。写法：Hepburn 为主，也认 si/ti/tu/hu/zi、sya/tya/zya、nn、`n'`；长音用 `-`；翻页用 PageUp/PageDown，或 `=` / `+`（日文里 `-` 是长音，不翻页）。
- **英文**：Rime 的 ascii 模式（单击 Shift），不需要单独方案。
- Rime 会记住上次用的方案（`user.yaml`），所以进过九宫格后下次启动还是九宫格；`Ctrl+Shift+Space` 回全拼。

## 全拼与九宫格的整句候选

方案 0.2 在组句时考虑两种同音写法（`translator/max_homophones: 2`），最多给出四个整句（`translator/max_sentences: 4`），方便在七项候选里继续分段选词。例如输入 `qingwencantingzainali` 时，除了“请问餐厅在那里”，还能直接选“请问餐厅在哪里”。具体顺序可能随用户词频变化。

在 librime 1.18.0 的空白用户词库上，`eval/cases.tsv` 的 41 条整句中，全拼前五命中从 21 条增至 35 条，九宫格从 10 条增至 21 条。两种输入方式的首选命中数均未变化。

## 用户目录

soup-ime 默认**不**和鼠须管共用 `~/Library/Rime`：两个前端同时打开同一个用户词库会抢 LevelDB 锁。
默认目录：

- macOS：`~/Library/Application Support/SoupIME/rime`
- Linux：`~/.local/share/soup-ime/rime`
- Windows：`%APPDATA%\SoupIME\rime`

想沿用现有词库，可在 `soup-ime.toml` 的 `[rime] user_data_dir` 指过去（前提是不再同时运行鼠须管）。
跨设备同步用户词典用 Rime 自带的 `sync_dir` + `installation.yaml`。
