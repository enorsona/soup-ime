# 评测结果（自动生成）

命令：`soup-cli --eval eval/cases.tsv --mode pinyin|t9`，用例见 `cases.tsv`（常用词 65、多音字词 49、整句 41）。
首选命中要求第一项与目标完全相同，前五命中要求前五项中至少一项与目标完全相同。T9 评测把拼音每个字母换成数字键，一次输入、不选音节。
librime：随 app 打包的官方 1.18.0。

## 2026-12-25 · 全拼和九宫格方案 0.2

使用空白用户词库，组句时保留两种同音写法和最多四个整句。两种方案的首选命中数均未改变。41 条整句中，全拼前五命中从 21 条增至 35 条，九宫格从 10 条增至 21 条。

| 方案 | 全部首选 | 全部前五 | 整句首选 | 整句前五 | 引擎 p50 | 引擎 p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 全拼 | 84.5% | 95.5% | 51.2% | 85.4% | 0.019 ms | 0.333 ms |
| 九宫格 | 70.3% | 85.8% | 24.4% | 51.2% | 0.015 ms | 0.112 ms |

延迟仅统计 Release 构建的引擎按键处理，每种方案 1623 次。词组索引随引擎初始化，代价移至启动阶段。macOS 在后台完成这项工作。

## 历史结果

2026-12-06 09:05 JST 复测（末音节前缀补全 + 单字母置顶 / 过滤英文候选）：全拼与九宫格命中率与下面 07:08 的结果完全相同（全拼 top-1 84.5% / top-5 86.5%，九宫格 top-1 70.3% / top-5 78.1%）。每键引擎 p50 0.018 ms / p95 0.30 ms；首次查询会加载全拼词索引，单次约 80 ms，之后可忽略。

2026-12-06 08:55 JST 复测（去掉 n/ng/m/hm/hng 叹词读音、加英文单词候选 `table_translator@english`、第 5 位指名符号之后）：
全拼 top-1 84.5% / top-5 86.5%，九宫格 top-1 70.3% / top-5 78.1%，与下面的结果完全相同；每键引擎耗时 p50 0.017 ms / p95 0.29 ms（全拼）。

```
2026-12-06 07:08 JST
32bb011
== full pinyin input (eval/cases.tsv) — 155 cases
  polyphone words  n=49  top-1  93.9%  top-5  98.0%
  sentences        n=41  top-1  51.2%  top-5  51.2%
  common words     n=65  top-1  98.5%  top-5 100.0%
  ALL              n=155 top-1  84.5%  top-5  86.5%
  not top-1 (24):
  [w] zaijian                want 再见       rank=2     top: 在建 / 再见 / 再剪 / 再捡 / 再煎
  [p] huanqian               want 还钱       rank=2     top: 换钱 / 还钱 / 换签 / 欢洽 / 换卡
  [p] doushi                 want 都是       rank=miss  top: 斗士 / 斗室 / 斗式 / 投师 / 陡势
  [p] zhongjiang             want 中奖       rank=3     top: 中将 / 众将 / 中奖 / 终将 / 重奖
  [s] woxiangchipingguo      want 我想吃苹果    rank=miss  top: 我相持苹果 / 卧下 / 握下 / 我 / 窝
  [s] womenyiqiqichifanba    want 我们一起去吃饭吧 rank=miss  top: 我们一起起吃饭把 / 我们 / 我 / 窝 / 握
  [s] qingwenxishoujianzainali want 请问洗手间在哪里 rank=miss  top: 请问洗手间在那里 / 请问 / 晴雯 / 青眼 / 轻吻
  [s] zhegewentihennanhuida  want 这个问题很难回答 rank=miss  top: 这个问题很南回答 / 这个 / 这歌 / 摺合 / 这
  [s] yinhangjidiankaimen    want 银行几点开门   rank=miss  top: 银行机电开门 / 银行 / 引航 / 引吭 / 引狼
  [s] diannaochuleyidianwenti want 电脑出了一点问题 rank=miss  top: 电脑除了一点问题 / 电脑 / 殿内 / 滇南 / 狄安娜
  [s] qingbamenguanshang     want 请把门关上    rank=miss  top: 请把门观赏 / 请 / 清 / 情 / 轻
  [s] beijingshizhongguodeshoudu want 北京是中国的首都 rank=miss  top: 北京市中国的首都 / 北京市 / 北京 / 背景 / 贝京
  [s] zhejiacantingdecaihenhaochi want 这家餐厅的菜很好吃 rank=miss  top: 这家餐厅的才很好吃 / 这家 / 折价 / 遮架 / 折戟
  [s] womeitianzaoshangqidianqichuang want 我每天早上七点起床 rank=miss  top: 我每天早上起点起床 / 我 / 窝 / 握 / 卧
  [s] nihuishuoriyuma        want 你会说日语吗   rank=miss  top: 你会说日与吗 / 泥灰 / 妳会 / 腻虫 / 你
  [s] wozhengzaixiedaima     want 我正在写代码   rank=miss  top: 我正在携带吗 / 我 / 窝 / 握 / 卧
  [s] haizimenzaigongyuanliwan want 孩子们在公园里玩 rank=miss  top: 孩子们在公元里万 / 孩子 / 海子 / 海事 / 海滋
  [s] shijianguodezhenkuai   want 时间过得真快   rank=miss  top: 时间过的真快 / 时间 / 实践 / 事件 / 始建
  [s] qingnizaishuoyibian    want 请你再说一遍   rank=miss  top: 请你在说一边 / 请 / 清 / 情 / 轻
  [s] wodeshoujimeidianle    want 我的手机没电了  rank=miss  top: 我的手机煤电了 / 卧得 / 我 / 窝 / 握
  [s] womenqukandianyingba   want 我们去看电影吧  rank=miss  top: 我们去看电影把 / 我们 / 我 / 窝 / 握
  [s] tachanggechangdehenhaoting want 她唱歌唱得很好听 rank=miss  top: 他唱歌常德很好听 / 太常 / 踏查 / 太差 / 他
  [s] yishengrangwoduoxiuxi  want 医生让我多休息  rank=miss  top: 一声让我多休息 / 一声 / 医生 / 一生 / 失声
  [s] chongqingdehuoguohenyouming want 重庆的火锅很有名 rank=miss  top: 重庆的火锅很又名 / 重庆 / 崇庆 / 虫情 / 虫声
  latency (per key, engine only):
    key→engine       n=1623  p50=   0.017ms p95=   0.279ms max=   0.921ms

== T9 input (eval/cases.tsv) — 155 cases
  polyphone words  n=49  top-1  77.6%  top-5  93.9%
  sentences        n=41  top-1  24.4%  top-5  24.4%
  common words     n=65  top-1  93.8%  top-5 100.0%
  ALL              n=155 top-1  70.3%  top-5  78.1%
  not top-1 (46):
  [w] xiexie                 want 谢谢       rank=2     top: 这些 / 谢谢 / 歇歇 / 泄泻 / 写写
  [w] zaijian                want 再见       rank=3     top: 外交 / 在建 / 再见 / 外间 / 外校
  [w] shouji                 want 手机       rank=2     top: 手里 / 手机 / 收集 / 受理 / 首级
  [w] laoshi                 want 老师       rank=2     top: 考试 / 老师 / 老实 / 看似 / 老式
  [p] zhangda                want 长大       rank=2     top: 想法 / 长大 / 张大 / 掌法 / 章法
  [p] huanqian               want 还钱       rank=miss  top: 关山 / 官山 / 环山 / 观山 / 关平
  [p] faxian                 want 发现       rank=2     top: 发展 / 发现 / 大小 / 大笑 / 大战
  [p] doushi                 want 都是       rank=miss  top: 斗士 / 斗室 / 不失 / 斗式 / 投师
  [p] zhongjiang             want 中奖       rank=4     top: 重量 / 中将 / 众将 / 中奖 / 终将
  [p] xiaozhang              want 校长       rank=2     top: 现象 / 校长 / 县长 / 站长 / 潇湘
  [p] jiaqi                  want 假期       rank=2     top: 加以 / 假期 / 架起 / 假日 / 家私
  [p] xujia                  want 虚假       rank=2     top: 物价 / 虚假 / 御驾 / 余家 / 许家
  [p] chaoyang               want 朝阳       rank=2     top: 表扬 / 朝阳 / 变样 / 潮阳 / 阐扬
  [p] zhuanji                want 传记       rank=2     top: 专利 / 传记 / 转机 / 专机 / 专辑
  [p] zengjing               want 曾经       rank=miss  top: 曾另 / 叶密立 / 赠礼 / 憎嫉 / 增记
  [s] woaibeijingtiananmen   want 我爱北京天安门  rank=miss  top: 我此北京天安门 / 握笔 / 我 / 窝 / 握
  [s] jintiantianqihenhao    want 今天天气很好   rank=miss  top: 今天天气和年 / 今天天气 / 今天 / 金条 / 檩条
  [s] woxiangchipingguo      want 我想吃苹果    rank=miss  top: 我相持苹果 / 卧下 / 握下 / 窝子 / 瘟疫
  [s] womenyiqiqichifanba    want 我们一起去吃饭吧 rank=miss  top: 我们自己支持到把 / 我们 / 我 / 窝 / 握
  [s] tashiyigehenhaodelaoshi want 他是一个很好的老师 rank=miss  top: 他是一个个年的考试 / 塔斯之 / 踏实 / 太师 / 太史
  [s] qingwenxishoujianzainali want 请问洗手间在哪里 rank=miss  top: 请问洗手间在那里 / 请问 / 平稳 / 晴雯 / 平纹
  [s] zhegewentihennanhuida  want 这个问题很难回答 rank=miss  top: 这个问题根毛回答 / 这个 / 折合 / 以至 / 一叠
  [s] mingtianwoyaoqushanghaichuchai want 明天我要去上海出差 rank=miss  top: 明天我要素上海出差 / 明天 / 名条 / 名典 / 柠条
  [s] yinhangjidiankaimen    want 银行几点开门   rank=miss  top: 银行机电开门 / 银行界 / 银行 / 新港 / 姨娘
  [s] tayijingzoule          want 他已经走了    rank=miss  top: 他已经有了 / 太子 / 太医 / 塔西 / 塔伊
  [s] zhoumoniyoukongma      want 周末你有空吗   rank=miss  top: 周末你有空那 / 周末 / 移挪 / 吸掉 / 洗掉
  [s] wobuzhidaogaizenmeban  want 我不知道该怎么办 rank=miss  top: 我不知道还怎么办 / 我 / 窝 / 握 / 哟
  [s] xiexienidebangzhu      want 谢谢你的帮助   rank=miss  top: 这些你的帮助 / 血症 / 折征 / 契证 / 接征
  [s] diannaochuleyidianwenti want 电脑出了一点问题 rank=miss  top: 电脑除了一点问题 / 电脑 / 点卯 / 刁难 / 滇南
  [s] qingbamenguanshang     want 请把门关上    rank=miss  top: 情报恩观赏 / 情报 / 平板 / 情操 / 青草
  [s] beijingshizhongguodeshoudu want 北京是中国的首都 rank=miss  top: 北京市中国的首都 / 北京市 / 北京 / 背景 / 贝利尼
  [s] zhejiacantingdecaihenhaochi want 这家餐厅的菜很好吃 rank=miss  top: 这家餐厅的才很好吃 / 这家 / 谢家 / 折价 / 接驾
  [s] womeitianzaoshangqidianqichuang want 我每天早上七点起床 rank=miss  top: 我每天晚上起点起床 / 窝内 / 我 / 窝 / 握
  [s] nihuishuoriyuma        want 你会说日语吗   rank=miss  top: 你会说其余那 / 泥灰 / 密会 / 泥龟 / 妳会
  [s] wozhengzaixiedaima     want 我正在写代码   rank=miss  top: 我正在这代码 / 窝子 / 瘟疫 / 卧姿 / 我
  [s] haizimenzaigongyuanliwan want 孩子们在公园里玩 rank=miss  top: 孩子门外公元理由 / 海信 / 海印 / 海因 / 该款
  [s] shijianguodezhenkuai   want 时间过得真快   rank=miss  top: 时间获得真快 / 石炼化 / 时间 / 实践 / 事件
  [s] qingnizaishuoyibian    want 请你再说一遍   rank=miss  top: 四名在说一边 / 四名 / 四年 / 齐名 / 平米
  [s] jinniandongtiantebieleng want 今年冬天特别冷  rank=miss  top: 今年冬天特别了你 / 今年冬天 / 金面佛 / 今年 / 近年
  [s] wodeshoujimeidianle    want 我的手机没电了  rank=miss  top: 我得手近地点了 / 卧得 / 我 / 窝 / 握
  [s] womenqukandianyingba   want 我们去看电影吧  rank=miss  top: 我们去看电影把 / 我们 / 我 / 窝 / 握
  [s] tachanggechangdehenhaoting want 她唱歌唱得很好听 rank=miss  top: 他场合常德和年听 / 太常 / 踏查 / 太差 / 塌鼻
  [s] yishengrangwoduoxiuxi  want 医生让我多休息  rank=miss  top: 一声让我多主席 / 一声 / 医生 / 一生 / 牺牲
  [s] gongsidefuwuqichuguzhangle want 公司的服务器出故障了 rank=miss  top: 公司的服务器出互相了 / 洪其德 / 公社 / 公设 / 共切
  [s] chongqingdehuoguohenyouming want 重庆的火锅很有名 rank=miss  top: 重庆德国过很又名 / 重庆 / 崇庆 / 虫情 / 虫声
  [s] xuexiaodexiaozhanghennianqing want 学校的校长很年轻 rank=miss  top: 学校的现象很年轻 / 学校 / 血战 / 雪线 / 越战
  latency (per key, engine only):
    key→engine       n=1623  p50=   0.015ms p95=   0.090ms max=   0.173ms

```
