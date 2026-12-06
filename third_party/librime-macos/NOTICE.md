# 随 SoupIME.app 打包的 librime（macOS）

`SoupIME.app/Contents/Frameworks/librime.1.dylib` 是 **rime/librime 官方 release 1.18.0 的 macOS universal 构建**，原样使用（只做了两步：
`lipo -thin` 取出本机架构的那一份以减小体积，然后重新 ad-hoc 签名）。没有任何 Squirrel（鼠须管）文件，没有任何插件。

| 项 | 值 |
|---|---|
| 来源 | https://github.com/rime/librime/releases/tag/1.18.0 ，资产 `rime-1.18.0-macOS-universal.tar.bz2` |
| tarball sha256 | `e82c4986b4efae96887d25097cbf712b6f47ab1cb27a36d4222dff9ff597568e`（与 GitHub 公布的 digest 一致） |
| `librime.1.18.0.dylib` sha256 | `e8b44d60ca4a082e8e1a50060d9e3712ad1546bf5dede493781375029a30c0f9` |
| librime 源码 commit | `1c0a468e7fff2b2763400abe1e892ed66d08b00e`（tag 1.18.0） |
| 获取脚本 | `scripts/fetch-librime-macos.sh`（固定版本，校验 sha256） |

## 这个动态库里静态链接了什么

动态库只依赖系统的 `libSystem` 和 `libc++`（`otool -L` 可验证）；其余依赖都**静态编进了它**，所以这些许可证对随 app 分发的二进制同样适用，原文都在本目录：

| 组件 | 版本 / 固定 commit | 许可 | 文件 |
|---|---|---|---|
| librime | 1.18.0 | BSD-3-Clause | `LICENSE.librime` |
| Boost（header-only 部分 + interprocess 等） | 1.92.0（`action-versions.sh` 固定，sha256 `c4a3b310…fd296ce`） | BSL-1.0 | `LICENSE.boost` |
| LevelDB | `bb74ef739973a70ca9f0d90788a1da89b788c0ad` | BSD-3-Clause | `LICENSE.leveldb` |
| yaml-cpp | 0.9.0，`56e3bb550c91fd7005566f19c079cb7a503223cf` | MIT | `LICENSE.yaml-cpp` |
| spdlog（取代了 glog） | `79524ddd08a4ec981b7fea76afd08ee05f83755d` | MIT | `LICENSE.spdlog` |
| fmt（spdlog 自带） | 12.1.0 | MIT（含“嵌入目标代码时可不带声明”的例外） | `LICENSE.fmt` |
| OpenCC | `025f371dc76b598d77384fbdab90c937471844d8` | Apache-2.0（无 NOTICE 文件） | `LICENSE.opencc` |
| marisa-trie（OpenCC 内置 0.3.1；librime 自己的 `deps/marisa-trie` 同为 `3e87d53b…`） | 0.3.1 | **BSD-2-Clause OR LGPL-2.1-or-later，我们选 BSD-2-Clause** | `LICENSE.marisa` |
| darts-clone（librime `include/darts.h` 与 OpenCC 内置） | 0.32h | BSD-2-Clause | `LICENSE.darts-clone` |
| RapidJSON（OpenCC 内置，头文件库） | 1.1.0 | MIT | `LICENSE.rapidjson` |

说明：
- **marisa-trie 双许可**：上游是 “BSD-2-Clause OR LGPL-2.1-or-later”。我们按 BSD-2-Clause 使用，不触发 LGPL。
- **RapidJSON 的许可证文件**里除了 MIT，还列了仓库里 `bin/jsonchecker/` 测试数据的 “JSON License”（含 “shall be used for Good, not Evil” 条款）。那部分只是上游仓库里的测试程序，**不在 librime 的二进制里**，所以实际适用的是 MIT；为了保持与上游一致，文件原样附上。
- googletest、pybind11、tclap、google-benchmark 只用于测试/工具，没有链接进动态库，不列。
- librime 的三个官方插件（librime-lua MIT、librime-octagram、librime-predict）**没有打包**，动态库本体里也没有它们的代码（检查过符号和字符串）。octagram 是整句语言模型插件，目前不用；以后要用时先单独核对它和模型数据的许可。
- 没有任何 copyleft 组件被选用。
