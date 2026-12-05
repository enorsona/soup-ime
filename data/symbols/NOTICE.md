# data/symbols — 指名符号表说明

输入串正好拼出一个符号名时（拼音 `youjiantou` → →，罗马字 `yajirushi` → →），这个符号**固定显示在第 5 个候选**
（候选不足 5 个时放在最后）。实现在 `crates/ime-core/src/symbols.rs` 与 `state.rs`（Rust 层插入，不用 lua 插件），
表 `soup_symbols.tsv` 由 `scripts/gen-symbols.sh` 生成并用 `include_str!` 编进二进制，**请勿手工编辑**；要加自己的名称改 `extra.tsv`。

## 来源与许可（已核对，原文逐字保存）

| 数据 | 上游 | 固定版本 | 许可 | 文件 |
|---|---|---|---|---|
| 中文符号名 | [Unicode CLDR](https://github.com/unicode-org/cldr) `common/annotations/zh.xml`（`type="tts"` 名称） | `release-49`，sha256 `820de503…e560a282` | Unicode License V3（仓库 LICENSE 顶部的限制只针对 UTS #35 规范正文，数据部分为 Unicode License V3） | `LICENSE.cldr` |
| 日文符号读音 | [google/mozc](https://github.com/google/mozc) `src/data/symbol/symbol.tsv` | `26a0f5ee9fafebf8524598194390d5510a51000c`（与日文词典相同） | BSD-3-Clause | `LICENSE.mozc` |
| 补充名称 | 本项目 `extra.tsv` | — | MIT | — |

**没有 GPL / LGPL / CC BY-SA 内容。**

## 规则（`soup-dictgen symbols`）

- zh：CLDR tts 名称，只取单个码位且 < U+1F000 的符号（不收 emoji 与组合序列）；另加去掉「的」、去掉开头「向」的变体（向右的箭头 → 右箭头）。
  名称须全为汉字且 ≥ 2 字；用全拼词典转拼音（切成片段最少的词，每段取最常用读音）。不用 CLDR 的关键词（keywords），它们太宽（如 大概 → ≈）。
- ja：Mozc symbol.tsv 中 POS 为 記号 / 括弧開 / 括弧閉 的行，只取第一个平假名读音（主名称，如 やじるし），≥ 2 字，跳过泛称 きごう；
  句読点、数字、字母类不收。运行时把输入的罗马字转成平假名再查。
- 优先级：extra.tsv > CLDR / Mozc 文件顺序；同一个名称只显示第一个符号。
- 只在第一页、尚未选词（预编辑里没有已选汉字）、非英文模式时插入；九宫格不插。按 5 上屏符号，之后的候选标签顺延（第一页多显示一个）。

## 重新生成

```bash
scripts/gen-symbols.sh            # 需要 curl、cargo；先有 data/pinyin/soup_pinyin.dict.yaml
```
