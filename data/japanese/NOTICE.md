# data/japanese — 日文词典数据说明

`soup_japanese.dict.yaml` 由 `scripts/gen-japanese-dict.sh` 生成，是 Mozc 开源词典的衍生物。**请勿手工编辑**，改转换规则请改 `crates/soup-dictgen`。

## 来源

| 项目 | 内容 |
|---|---|
| 上游 | [google/mozc](https://github.com/google/mozc) `src/data/dictionary_oss/dictionary00.txt` … `dictionary09.txt` |
| 固定版本 | commit `26a0f5ee9fafebf8524598194390d5510a51000c`（2026-12-01） |
| 校验 | 每个文件的 sha256 写在 `scripts/gen-japanese-dict.sh`，下载后校验，不符即中止 |
| 上游许可 | Mozc 为 BSD-3-Clause；词典内容基于 IPAdic（mecab-ipadic-2.7.0-20070801，NAIST / ICOT 条款，要求保留版权与免责声明）；冲绳词典（Okinawa Dictionary）为公共领域。三份声明全文见 `LICENSE.mozc`（取自该 commit 的 Mozc `LICENSE`，sha256 同样校验） |

Mozc 的 README 对该词典的说明（要点）：词汇基本与 IPAdic 相同；用冲绳词典补充专有名词；Google 人工补充了部分形容词/动词和大量片假名词、复合词；**不含**网络语料生成的大词汇集，也不含邮编词典。

## 转换（crates/soup-dictgen）

- 只取读音为平假名（可含「ー」）的条目，丢弃约 600 条带「・」、数字、拉丁字母的读音；
- 同一（读音，表记）取最低 cost；丢弃 cost > 8500 的低频条目（控制体积，约 33 MB）；
- 读音转 Hepburn 罗马字作为 Rime 的编码；weight = round(exp((9000 − cost)/500))；
- 对不超过 7 个假名的常用读音补充「平假名 / 片假名」写法；
- 输出确定性排序。没有任何手写词条，也没有使用 Mozc 的连接代价表（Rime 不使用它）。

## 重新生成

```bash
scripts/gen-japanese-dict.sh        # 需要 curl、cargo；输出 data/japanese/soup_japanese.dict.yaml
git diff --stat data/japanese       # 同一输入应得到逐字节相同的输出
```

## 再分发时

分发含此词典的任何产物（安装包、bundle），必须一并带上 `LICENSE`、`LICENSE.mozc` 和本文件。
