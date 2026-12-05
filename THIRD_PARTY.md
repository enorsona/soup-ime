# THIRD_PARTY — 第三方组件与许可

soup-ime 自身代码为 MIT（见 `LICENSE`，Copyright (c) 2026 Syllaris）。下面是随仓库分发或运行时使用的第三方内容。

## 随仓库分发

| 内容 | 位置 | 许可 | 说明 |
|---|---|---|---|
| 日文词典（Mozc 开源词典的衍生物） | `data/japanese/soup_japanese.dict.yaml` | BSD-3-Clause（Google）+ IPAdic（NAIST / ICOT）条款 + 冲绳词典（公共领域） | 全文见 `data/japanese/LICENSE.mozc`，说明见 `data/japanese/NOTICE.md`。**再分发必须带上这些文件。** 固定上游 commit `26a0f5ee9fafebf8524598194390d5510a51000c` |

**IPAdic 要点**：版权声明为 “Copyright 2000, 2001, 2002, 2003 Nara Institute of Science and Technology. All Rights Reserved.”。允许使用、复制、再分发（原样或修改后），条件是每份拷贝必须包含该版权声明和其后的 NO WARRANTY 段落；词条大部分源自 ICOT Free Software，同样适用其免责条件。

**有意不使用**：
- JMdict（EDRDG，CC BY-SA 4.0）——会给词典加上署名与相同方式共享义务；Mozc 词典已够用。以后想加，需要单独放在 `data/` 下并附 EDRDG 许可声明。
- gkovacs/rime-japanese——上游没有 LICENSE，不分发、不复制其文本。

## 运行时使用，不随仓库分发

| 组件 | 许可 | 说明 |
|---|---|---|
| librime（Rime 输入法引擎） | BSD-3-Clause | 运行时 `dlopen`。macOS 默认只读加载鼠须管自带的 `librime.1.dylib`；Linux 用系统的 `librime.so`。soup-ime 不静态链接、不复制它。将来若随 app 一起打包 librime，需要附带其许可证 |
| **rime-luna-pinyin（朙月拼音，方案 `luna_pinyin_simp` 所依赖的数据）** | **LGPL-3.0** | **不放进本仓库。** macOS 上运行时读取鼠须管自带的 `SharedSupport`（只读）；Linux 上读取系统的 `rime-data`。因此 MIT 代码与 LGPL 数据之间没有再分发关系。将来如果要随 soup-ime 安装包一起分发中文词库，必须单独遵守 LGPL-3.0（提供许可证与对应源码、允许替换），或改用许可证更宽松的方案 |
| 鼠须管 Squirrel 的 `SharedSupport`（opencc、essay 等数据文件） | 各自许可（Squirrel 应用本体为 GPL-3.0，但 soup-ime 不使用它的代码，只读取数据文件） | 同上：只读引用，不复制 |

## Rust 依赖（编译进二进制）

直接依赖及其许可（均为宽松许可）：`tiny-skia`（BSD-3-Clause）、`cosmic-text`（MIT OR Apache-2.0）、`libloading`（ISC）、`serde`、`toml`、`tempfile`（MIT OR Apache-2.0）、`wayland-client`、`wayland-protocols-misc`、`calloop`、`calloop-wayland-source`、`xkbcommon`（MIT）。传递依赖的完整清单以 `Cargo.lock` 为准；**正式发布前**需要用 `cargo-license` / `cargo-about` 生成并核对一次。

## 字体

不打包任何字体；候选窗使用系统字体。
