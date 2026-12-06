# data/pinyin — 全拼词典数据说明

`soup_pinyin.dict.yaml` 由 `scripts/gen-pinyin-dict.sh` 生成，**请勿手工编辑**；改转换规则请改 `crates/soup-dictgen/src/pinyin.rs`。
只含 MIT / Unicode 许可的数据，不含任何 copyleft（GPL / LGPL / CC BY-SA）内容。

## 来源与许可（每个上游 LICENSE 都已核对并逐字保存）

| 数据 | 上游 | 固定版本 | 许可 | 文件 |
|---|---|---|---|---|
| 词表 + 词频 | [fxsjy/jieba](https://github.com/fxsjy/jieba) `jieba/dict.txt` | `67fa2e36e72f69d9134b8a1037b83fbb070b9775`（2020-02-15） | MIT © 2013 Sun Junyi | `LICENSE.jieba` |
| 单字读音 | [mozillazg/pinyin-data](https://github.com/mozillazg/pinyin-data) `pinyin.txt` | `056e333e26926c3f532519264ec32a6c71aafed2`（2026-11-29） | MIT © 2016 mozillazg；其中 Unihan 读音来自 Unicode 数据，Unicode License v3 | `LICENSE.pinyin-data`、`LICENSE.unicode` |
| 词语读音 | [mozillazg/phrase-pinyin-data](https://github.com/mozillazg/phrase-pinyin-data) `pinyin.txt` | `99b9fa87503f6598c94dd7c083c170b71675410b`（2026-11-22） | MIT © 2017 mozillazg | `LICENSE.phrase-pinyin-data` |

下载后逐文件校验 sha256，三份上游 LICENSE 也与仓库里保存的逐字比对，不符即中止（见脚本）。

### 为什么只取 `pinyin.txt`

- pinyin-data 的 `pinyin.txt` 由 Unihan（kHanyuPinyin、kXHC1983、kHanyuPinlu、kMandarin、kTGHZ2013）、《通用规范汉字表》8105 字常用读音、手工修正文件合并而成（见上游 `merge_unihan.py`，**不包含** `cc_cedict.txt`、`zdic.txt`）。
- phrase-pinyin-data 的 `pinyin.txt` = 作者手工整理的词语读音 + `overwrite.txt`，初始数据来自 hotoo/pinyin 与 mozillazg/python-pinyin（均为 MIT）。**刻意不用** 同仓库的 `large_pinyin.txt`、`cc_cedict.txt`、`zdic_cibs.txt`、`zdic_cybs.txt`：它们混入了 CC-CEDICT（CC BY-SA 4.0）和汉典数据。

### 已知的来源不确定性（请知悉）

- jieba 仓库以 MIT 发布，但**没有说明 `dict.txt` 词表/词频的语料来源**。我们依据仓库许可使用；如果将来对语料来源有顾虑，可以把词表换成自己的语料统计，生成器的输入格式（`词 词频 词性`）不变。
- jieba 词表主要是简体，但含少量繁体/异体词；输出不做繁简转换（没有引入 OpenCC 数据）。

## 转换（crates/soup-dictgen，`pinyin` 子命令）

- 读音一律无声调，ü 写作 v（nv、lv、lve），ê 写作 e。
- 单字：pinyin-data 里全部 CJK 字、全部读音；weight = jieba 单字词频 × 读音排名占比（1 : 0.25 : 0.1 : 0.05 …，第一个读音最常用）；jieba 没有的字 weight = 1。
- 词语：jieba 中只含汉字、词频 ≥ 3 的词，再加 phrase-pinyin-data 里有而 jieba 没有的词（weight = 5）。读音优先级：① phrase-pinyin-data 有该词的读音（`exact`）；② 否则用词典里更短词语的读音拼出整词（`composed`，如 银行卡 = 银行 + 卡，“行”读 hang）；③ 再不行逐字取读音（`chars`）。后两类中的多音字会保留占比最高的最多 3 个整词读音，避免“只能打出一种读法”。
- 生成时会在 stderr 打印每一类的数量；`chars` 且含多音字的词是读音最可能出错的部分。
- 最后所有 weight 统一乘以 3,000,000（`--weight-scale`）。librime 整句组词（Poet）对每个词有固定惩罚，权重放大等于降低“多分几个词”的惩罚；词频原值太小时整句会拆成很多生僻单字词。倍数由评测集扫描得到（平台期 3×10^5 ~ 10^7；≥10^8 整句反而变差）。
- 去掉含叹词音节 n / ng / m / hm / hng 的读音（42 条：嗯 n/ng、哼 hng、唔 m/ng、噷 hm 及含它们的词）。嗯、哼、唔仍可用 en / heng / wu 输入。
  否则 `gong'n` 里的 n 会被当成完整音节「嗯」，整句「共嗯」压过简拼「功能」（librime 在存在全由完整音节组成的切分时会丢弃简拼切分）。`--keep-interjections` 可保留。
- 输出按（读音，weight 降序，词）排序，结果完全确定。

## 重新生成

```bash
scripts/gen-pinyin-dict.sh        # 需要 curl、cargo；输出 data/pinyin/soup_pinyin.dict.yaml
git diff --stat data/pinyin       # 同一输入应得到逐字节相同的输出
```

## 再分发时

分发含此词典的任何产物，必须一并带上 `LICENSE`、`LICENSE.jieba`、`LICENSE.pinyin-data`、`LICENSE.phrase-pinyin-data`、`LICENSE.unicode` 和本文件。
