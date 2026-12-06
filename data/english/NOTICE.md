# data/english — 英文单词词典说明

`soup_english.dict.yaml` 由 `scripts/gen-english-dict.sh` 生成，**请勿手工编辑**；改规则请改 `crates/soup-dictgen/src/english.rs`。
用途：拼音 / 日文方案里的 `table_translator@english`，输入英文时给出英文单词候选（精确匹配 + ≥5 个字母的前缀补全）。

## 来源与许可（已核对，原文逐字保存为 `LICENSE.scowl`）

| 数据 | 上游 | 固定版本 | 许可 |
|---|---|---|---|
| 英文词表 + 常用度分级 | [SCOWL](http://wordlist.aspell.net/)（Kevin Atkinson） | `scowl-2020.12.07.tar.gz`，sha256 `5587667c…b859cc` | SCOWL 宽松许可（“Permission to use, copy, modify, distribute and sell … granted without fee”，需保留版权与许可声明） |

只用 10–60 级。按 `LICENSE.scowl`，这些级别来自公共领域数据（Moby Words II、Brian Kelk 词表、12Dicts、人口普查姓名表、Jargon File 词表）、
WordNet 1.6（Princeton，宽松许可，用于词形变化）和 VarCon（Kevin Atkinson，宽松许可）。
UKACD（需显著展示版权声明）只出现在 80 级以上，我们不用；`LICENSE.scowl` 仍整份保留。**没有 GPL / LGPL / CC BY-SA 内容。**

**刻意不用**：wordfreq、Hermit Dave FrequencyWords、Wiktionary 词频（CC BY-SA）；SUBTLEX（非商用）；Google n-gram 派生词频表（来源许可不清）。

## 转换（`soup-dictgen english`）

- 取 `final/{english,american}-{words,upper,proper-names,abbreviations,contractions}.{10…60}`；只收 ASCII 字母（可带撇号）的词，跳过所有格（`'s`）和带重音的词。
- 编码 = 去掉撇号的小写（`dont` → don't，`iphone` → iPhone，`ok` → OK）。
- SCOWL 没有词频，只有常用度分级：weight 按级别（10 级 100000 … 60 级 100），同级里超过 4 个字母每多一个字母 ×0.93；大写词 / 专名 / 缩写 / 缩约形式再 ×0.3（may 排在 May 前）。
  **排序只是近似**：同级内没有真实词频（例如 compu → compulsion 排在 computer 前）。
- 89,004 个词，约 2.0 MB。

## 重新生成

```bash
scripts/gen-english-dict.sh       # 需要 curl、tar、cargo
git diff --stat data/english      # 同一输入应得到逐字节相同的输出
```
