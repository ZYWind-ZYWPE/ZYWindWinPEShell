# res/font —— 内嵌字体（**不入库，需自行准备**）

本目录的两份字体文件**不包含在仓库里**：它们是 Microsoft YaHei 的子集化产物，版权归微软所有，公开分发有授权风险。因此 `.gitignore` 排除了 `res/font/*.ttf`。

但这两份文件是**编译必需**的——`src/fonts.rs` 用 `include_bytes!` 把它们打进 exe。缺任意一份，构建会直接停下并给出提示（`build.rs` 的前置检查）。

```
res/font/
├─ zhw.ttf        Regular 面，约 15.0 MB
└─ zhw_bold.ttf   Bold 面，约 12.3 MB
```

## 为什么必须两份

iced 0.13 的文字路径（cosmic-text）**不加载任何系统字体**，只认程序里 `include_bytes!` 进去的那几份；`Family::Name("Microsoft YaHei")` 是找不到的，找不到字形就渲染成豆腐块 □。

而且它**不做合成加粗**：请求 Bold 但库里只有 Regular 时，会回退到 iced 自带的图标字体（没有汉字），标题就全变方块。所以必须有一份**真 Bold 面**，并且和 Regular **同名**、字重不同，由 fontdb 按 `family + weight` 挑。

## 硬性要求

| 项 | 要求 |
|---|---|
| 文件名 | 必须是 `zhw.ttf` 与 `zhw_bold.ttf`（`src/fonts.rs` 写死） |
| family 名（nameID 1） | 两份都必须是 `ZYWUI`（`src/fonts.rs` 的 `FAMILY` 常量） |
| OS/2 字重 | Regular = 400，Bold = 700 |
| 字形覆盖 | GB2312 全字集 + ASCII + 通用标点 + 界面实际用字（见下） |
| 格式 | TrueType（`.ttf`） |

> 想换成别的字体（思源黑体、更纱黑体等）完全可以，只要把 family 名改成 `ZYWUI`、按上表补齐两份字重。若改了 family 名，记得同步 `src/fonts.rs` 的 `FAMILY`。

## 界面用到的字符集

除 GB2312 外，界面硬编码文案里还有这些容易漏的字，子集化时务必带上：

```
竹影清风 制作 出品 核心 内存 主板 固件 启动 容量 格式 类型 主题
我的电脑 备份还原 引导修复 分区工具 密码破解 浏览器 驱动总裁网卡版 更多工具
开始 所有工具 切换主题 刷新系统 网络管理 模块管理 退出
正在加载 等待执行 执行中 完成 失败 已连接 连接中 无 Internet
位置服务已关闭，无法扫描 WiFi 已保存的网络 打开设置 输入密码
音量 静音 未静音 输入法 中文 英文 电池 正在充电
来试试 Breeze10！一个全新外观，超低占用，轻盈如风的Win10
```

## 生成方法（fontTools）

```bash
pip install fonttools brotli

# 1) Regular：从系统 msyh.ttc 取第 0 面，子集化 + 改 family 名
pyftsubset msyh.ttc \
  --font-number=0 \
  --unicodes="U+0020-007E,U+00A0-00FF,U+2000-206F,U+3000-303F,U+FF00-FFEF" \
  --text-file=chars.txt \
  --output-file=zhw.ttf \
  --layout-features='*' --no-hinting --desubroutinize

# 2) 改名：nameID 1/4/16 改成 ZYWUI，OS/2 weight 改成 400
python - <<'PY'
from fontTools.ttLib import TTFont
f = TTFont("zhw.ttf")
for rec in f["name"].names:
    if rec.nameID in (1, 3, 4, 6, 16, 18):
        rec.string = "ZYWUI" if rec.nameID in (1, 16) else rec.string
f["OS/2"].usWeightClass = 400
f.save("zhw.ttf")
PY
```

Bold 面同理：`--font-number=1` 取粗体面，`usWeightClass = 700`，输出 `zhw_bold.ttf`。两份的 family 名必须**完全一致**。

> `--no-hinting` 能显著减小体积；`--text-file` 里放上面那份界面用字清单 + 常用汉字表，避免运行时缺字。

## 验证

```bat
cargo build --release
```

- 构建通过 → 字体已被打进 exe（`target\release\ZYWBoot.exe` 会比无字体时大约 24 MB）。
- 界面里汉字变方块 → 几乎都是 family 名不匹配（nameID 1 不等于 `ZYWUI`），或只有 Regular 没有 Bold。
- 标题变方块但正文正常 → 缺 Bold 面。
