"""Generate the Linux list labels from the shared Irism catalogs."""
import json
from pathlib import Path

root=Path(__file__).resolve().parents[1]/'core'
src=(root/'src/brush_library/essentials.rs').read_text('utf8')
labels=json.JSONDecoder().raw_decode(src.split('const LABELS:',1)[1].split('=',1)[1].lstrip())[0]
assert len(labels)==16
print("static const char *const essentials[16][5]={")
for label in labels:
    print("{"+",".join(json.dumps(label[i],ensure_ascii=False) for i in (0,2,3,1,4))+"},")
print("};")
names = "Normal|Multiply|Screen|Overlay|Darken|Lighten|Soft light|Hard light|Colour dodge|Colour burn|Add|Subtract|Difference|Exclusion|Linear burn|Hue|Saturation|Colour|Luminosity|Hard mix|Vivid light|Linear light|Pin light|Lighter colour|Darker colour|Divide|Glow dodge|Add (Glow)|Pass through".split('|')
translations = [
    "正常|色彩增值|濾色|覆蓋|變暗|變亮|柔光|實光|加亮顏色|加深顏色|加法|減法|差異化|排除|線性加深|色相|飽和度|顏色|明度|實色疊印|強烈光源|線性光源|小光源|淺色|深色|除以|加亮顏色（發光）|加法（發光）|穿透".split("|"),
    "通常|乗算|スクリーン|オーバーレイ|比較（暗）|比較（明）|ソフトライト|ハードライト|覆い焼きカラー|焼き込みカラー|加算|減算|差の絶対値|除外|焼き込み（リニア）|色相|彩度|カラー|輝度|ハードミックス|ビビッドライト|リニアライト|ピンライト|カラー比較（明）|カラー比較（暗）|除算|覆い焼き（発光）|加算（発光）|通過".split("|"),
    "正常|正片叠底|滤色|叠加|变暗|变亮|柔光|强光|颜色减淡|颜色加深|相加|相减|差值|排除|线性加深|色相|饱和度|颜色|明度|实色混合|亮光|线性光|点光|浅色|深色|划分|颜色减淡（发光）|相加（发光）|穿透".split("|"),
    "표준|곱하기|스크린|오버레이|어둡게|밝게|소프트라이트|하드라이트|색상닷지|색상번|더하기|빼기|차이|제외|선형번|색조|채도|색상|광도|하드믹스|비비드라이트|선형라이트|핀라이트|밝은색|어두운색|나누기|발광닷지|더하기(발광)|통과".split("|"),
]
translations.insert(2,names)
print('static const char *const blends[5][29]={')
for row in translations:
    assert len(row)==29
    print("{"+",".join(json.dumps(x,ensure_ascii=False) for x in row)+"},")
print('};')
import sys
sys.path.insert(0,str(root.parent/'tools'))
from desktop_ui import header
header()

# Only embed messages actually used in this host. Reject a missing translation
# while building so it cannot turn into an unlabeled button in another locale.
import re
folder = Path(__file__).parent
words = [line.split("\t") for line in (root/'resources/lab-ui.tsv').read_text("utf8").splitlines()]
table = {w[0]:w for w in words if len(w)==5}
keys = sorted({s for item in folder.iterdir() if item.suffix in (".inc",".c")
               for s in re.findall(r'\bL\("([^"]+)"\)',item.read_text('utf8'))})
keys=sorted(set(keys)|set(re.findall(r'\{"[a-zA-Z0-9]+",\s*"([^"]+)"', (folder/'input-map.inc').read_text('utf8'))))
print("static const char *const desk_messages[][5]={")
for key in keys:
    assert key in table and all(table[key]),key
    print("{"+",".join(json.dumps(x,ensure_ascii=False) for x in table[key])+"},")
print("{0}};")
