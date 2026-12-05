# THIRD_PARTY — 第三方组件与许可

soup-ime 自身代码为 MIT（见 `LICENSE`，Copyright (c) 2026 Syllaris）。下面是随仓库分发或运行时使用的第三方内容。

## 随仓库分发

| 内容 | 位置 | 许可 | 说明 |
|---|---|---|---|
| 日文词典（Mozc 开源词典的衍生物） | `data/japanese/soup_japanese.dict.yaml` | BSD-3-Clause（Google）+ IPAdic（NAIST / ICOT）条款 + 冲绳词典（公共领域） | 全文见 `data/japanese/LICENSE.mozc`，说明见 `data/japanese/NOTICE.md`。**再分发必须带上这些文件。** 固定上游 commit `26a0f5ee9fafebf8524598194390d5510a51000c` |
| 全拼词典 | `data/pinyin/soup_pinyin.dict.yaml` | MIT（jieba）+ MIT（pinyin-data；读音数据源自 Unicode Unihan，Unicode License v3）+ MIT（phrase-pinyin-data） | 许可证原文：`data/pinyin/LICENSE.jieba`、`LICENSE.pinyin-data`、`LICENSE.phrase-pinyin-data`、`LICENSE.unicode`，来源、固定 commit、转换方式见 `data/pinyin/NOTICE.md`。**再分发必须带上这些文件。** jieba `67fa2e36e72f69d9134b8a1037b83fbb070b9775`；pinyin-data `056e333e26926c3f532519264ec32a6c71aafed2`；phrase-pinyin-data `99b9fa87503f6598c94dd7c083c170b71675410b` |
| 英文单词词典（SCOWL 的衍生物） | `data/english/soup_english.dict.yaml` | SCOWL 宽松许可（Kevin Atkinson；10–60 级的来源为公共领域数据 + WordNet 1.6 + VarCon，均为宽松许可） | 原文 `data/english/LICENSE.scowl`，说明 `data/english/NOTICE.md`。固定 `scowl-2020.12.07.tar.gz`（sha256 已固定）。**再分发必须带上许可文件。** |
| 指名符号表（编进 ime-core） | `data/symbols/soup_symbols.tsv` | Unicode License V3（CLDR release-49 zh 注释）+ BSD-3-Clause（Mozc `symbol.tsv`，同日文词典 commit）+ MIT（本项目 `extra.tsv`） | 原文 `data/symbols/LICENSE.cldr`、`LICENSE.mozc`，说明 `data/symbols/NOTICE.md`。**再分发（包括二进制）必须带上这些声明。** |

**IPAdic 要点**：版权声明为 “Copyright 2000, 2001, 2002, 2003 Nara Institute of Science and Technology. All Rights Reserved.”。允许使用、复制、再分发（原样或修改后），条件是每份拷贝必须包含该版权声明和其后的 NO WARRANTY 段落；词条大部分源自 ICOT Free Software，同样适用其免责条件。

**有意不使用**：
- JMdict（EDRDG，CC BY-SA 4.0）——会给词典加上署名与相同方式共享义务；Mozc 词典已够用。以后想加，需要单独放在 `data/` 下并附 EDRDG 许可声明。
- gkovacs/rime-japanese——上游没有 LICENSE，不分发、不复制其文本。
- 朙月拼音 rime-luna-pinyin、rime-prelude / essay（LGPL-3.0）——soup-ime 已不再使用，也不读取。
- CC-CEDICT（CC BY-SA）、Zdic、mozillazg 仓库里的 `large_pinyin.txt` / `cc_cedict.txt` / `zdic.txt`（来自上述 CC BY-SA 来源）——只用两个仓库的 `pinyin.txt`。
- wordfreq、Hermit Dave FrequencyWords、Wiktionary 词频（CC BY-SA）；SUBTLEX（非商用）——英文词典只用 SCOWL。
- 关于 jieba 词频语料：jieba 的 MIT 许可覆盖其代码与 `dict.txt` 文件本身，但上游没有公开 `dict.txt` 的语料出处（社区普遍认为来自人民日报等语料统计）。我们只取词语与词频这类事实性统计，不取任何文本；这是一个需要知晓的来源风险，见 `data/pinyin/NOTICE.md`。

## librime 与它静态链接的依赖

**随 macOS app 分发**（`platform/macos/vendor/` 里的下载缓存不进仓库，由 `scripts/fetch-librime-macos.sh` 获取并校验 sha256）。逐项许可见 `third_party/librime-macos/NOTICE.md`：librime BSD-3、Boost BSL-1.0、LevelDB BSD-3、yaml-cpp MIT、spdlog MIT、fmt MIT、OpenCC Apache-2.0、marisa-trie（BSD-2-Clause OR LGPL-2.1+，**选 BSD-2-Clause**）、darts-clone BSD-2、RapidJSON MIT。没有 copyleft。

## 运行时使用，不随仓库分发

| 组件 | 许可 | 说明 |
|---|---|---|
| librime（Rime 输入法引擎） | BSD-3-Clause | **macOS：随 app 打包**官方 release 1.18.0 的动态库（`SoupIME.app/Contents/Frameworks/librime.1.dylib`），已不再使用鼠须管的 librime。它静态链接了 Boost、LevelDB、yaml-cpp、spdlog/fmt、OpenCC、marisa-trie、darts-clone、RapidJSON，许可证原文在 `third_party/librime-macos/`（app 里是 `Resources/licenses/librime/`），清单和固定版本见该目录的 `NOTICE.md`。Linux / Windows：运行时 `dlopen` 系统的 `librime.so` / `rime.dll`，不随仓库分发 |

## Rust 依赖（编译进二进制）

直接依赖及其许可（均为宽松许可）：`tiny-skia`（BSD-3-Clause）、`cosmic-text`（MIT OR Apache-2.0）、`libloading`（ISC）、`serde`、`toml`、`tempfile`（MIT OR Apache-2.0）、`wayland-client`、`wayland-protocols-misc`、`calloop`、`calloop-wayland-source`、`xkbcommon`（MIT）。传递依赖的完整清单以 `Cargo.lock` 为准；**正式发布前**需要用 `cargo-license` / `cargo-about` 生成并核对一次。

## 字体

不打包任何字体；候选窗使用系统字体。
