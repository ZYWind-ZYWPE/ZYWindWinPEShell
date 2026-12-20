# res/font —— 内嵌字体（Noto Sans SC，**不入库，需自行准备**）

本目录的两份字体文件**不包含在仓库里**，`.gitignore` 排除了 `res/font/*.ttf`。字体使用 **Noto Sans SC**（SIL Open Font License 1.1）。

这两份文件是**编译必需**的——`src/fonts.rs` 用 `include_bytes!` 把它们打进 exe。缺任意一份，构建会直接停下并给出提示（`build.rs` 的前置检查）。

```text
res/font/
├─ NotoSansSC-Regular.ttf   Regular 面（wght=400），约 10.1 MB
└─ NotoSansSC-Bold.ttf      Bold 面（wght=700），约 10.1 MB
```

## 为什么必须是「静态 TTF」

iced 0.13 的文字路径（cosmic-text）**不加载任何系统字体**，只认程序里 `include_bytes!` 进去的字体；`Family::Name("Noto Sans SC")` 找不到就会渲染成豆腐块 □。

并且它**不做合成加粗**：请求 Bold 但库里只有 Regular 时，会回退到 iced 自带的图标字体（没有汉字），标题会变方块。所以必须有一份**真 Bold 面**，并且和 Regular **同名**、字重不同。

> ⚠️ 不要直接放 `NotoSansSC-VF.ttf` 可变字体，也不要用 Windows 自带的 CFF 版 `Noto Sans SC (TrueType).otf`：
> - 可变字体默认轴是 Thin(100)，iced 0.13 不会按字重实例化，Bold 面会缺失；
> - CFF 版 OTF 在 iced 0.13 的 glyph 缓存下会出现文字残缺/发粗发黑（顶部面板文字只剩碎片）。
>
> 正确的做法是从可变字体**实例化两份静态 glyf 轮廓 TTF**（见下）。

## 硬性要求

| 项 | 要求 |
|---|---|
| 文件名 | `NotoSansSC-Regular.ttf` 与 `NotoSansSC-Bold.ttf`（`src/fonts.rs` 写死） |
| family 名（nameID 1 / 16） | 两份都必须是 `Noto Sans SC`（`src/fonts.rs` 的 `FAMILY` 常量） |
| OS/2 字重 | Regular = 400，Bold = 700 |
| 字形覆盖 | 完整 Noto Sans SC（覆盖 GB2312 / 界面全部中英文与符号） |
| 格式 | 静态 TrueType（`glyf` 轮廓，去掉 `fvar`/`gvar`/`HVAR`） |

> 若换了 family 名，记得同步 `src/fonts.rs` 的 `FAMILY`。

## 生成方法（从 Noto Sans SC 可变字体实例化）

```python
# pip install fonttools
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

src = r"C:\Windows\Fonts\NotoSansSC-VF.ttf"   # 或从 Google Fonts 下载的 NotoSansSC[wght].ttf
dst = r"res\font"

for w, style, fn in [(400, "Regular", "NotoSansSC-Regular.ttf"),
                     (700, "Bold",    "NotoSansSC-Bold.ttf")]:
    inst = instantiateVariableFont(TTFont(src), {"wght": w}, updateFontNames=True)
    inst["OS/2"].usWeightClass = w
    for t in ("fvar", "gvar", "HVAR", "avar", "STAT"):
        if t in inst:
            del inst[t]
    nm = inst["name"]
    for nid, val in [(1, "Noto Sans SC"), (2, style),
                     (4, f"Noto Sans SC {style}"), (6, f"NotoSansSC-{style}"),
                     (16, "Noto Sans SC"), (17, style)]:
        nm.setName(val, nid, 3, 1, 0x409)
        nm.setName(val, nid, 1, 1, 0)
    inst.save(f"{dst}\\{fn}")
```

字体来源：<https://fonts.google.com/noto/specimen/Noto+Sans+SC>（Static 字重或可变字体均可，可变字体按上面脚本实例化）。

## 验证

```bat
cargo build --release
```

- 构建通过 → 字体已被打进 exe。
- 界面里汉字变方块 → family 名不匹配（nameID 1 / 16 不等于 `Noto Sans SC`），或只有 Regular 没有 Bold。
- 标题变方块但正文正常 → 缺 Bold 面。
- 文字发粗、顶部面板只剩碎片 → 用成了 CFF 版 OTF，换成静态 glyf TTF。