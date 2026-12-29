[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Result,
    [Parameter(Mandatory=$true)][string]$Before
)
$ErrorActionPreference='Stop'

function Read-StudyJson([string]$Folder, [string]$Name) {
    Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $Folder $Name) | ConvertFrom-Json
}
function Encode-StudyText([string]$Value) {
    [System.Net.WebUtility]::HtmlEncode($Value)
}
function Get-StudyPath([string]$Path,[string]$Extension) {
    if (!$Path -or !$Path.EndsWith(".$Extension",[StringComparison]::OrdinalIgnoreCase)) { return '' }
    $parts=$Path.Replace('\','/').Split('/')
    foreach ($part in $parts) {
        if (!$part -or $part -ne $part.Trim() -or $part -match '[. ]$|[\x00-\x1f<>:"|?*#%]|^(con|prn|aux|nul|com\d|lpt\d)(\.|$)') { return '' }
    }
    return (($parts | ForEach-Object { [Uri]::EscapeDataString($_) }) -join '/')
}
function Get-StudyImage($Path,$Caption,$Prefix) {
    $src=Get-StudyPath $Path 'png'
    if (!$src) { return '<span class="empty">未提供圖片</span>' }
    $alt=Encode-StudyText $Caption
    return "<a class='image' href='./$Prefix$src' target='_blank' rel='noopener'><img src='./$Prefix$src' alt='$alt' title='放大檢視'></a>"
}
function Get-StudyProject($Path,$Prefix) {
    $src=Get-StudyPath $Path 'irsp'
    if ($src) { return "<a class='project' href='./$Prefix$src' download>開啟 .irsp</a>" }
}
function Get-StudyCopy($Id,$Text) {
    $safe=Encode-StudyText $Text
    return "<span class='copytext' id='$Id'>$safe</span> <button type='button' data-copy='$Id' hidden>複製</button>"
}
function Get-StudyDeck($Row,[string]$Key,[int]$Pick,[bool]$Old) {
    $group=$Key+'-now'
    $prefix=''
    $name='新版'
    if ($Old) { $group=$Key+'-old'; $prefix='before/'; $name='原版' }
    $items=@($Row.candidates | Where-Object { $_ })
    if (!$items.Count) {
        $errorText=Encode-StudyText $Row.error
        return "<div class='empty'>無候選構圖 $errorText</div>"
    }
    if ($Pick -lt 0 -or $Pick -ge $items.Count) { $Pick=0 }
    '<div class="deck" role="group" aria-label="'+$name+'鏡頭">'
    for ($i=0; $i -lt $items.Count; $i++) {
        $item=$items[$i]
        $n=$i+1
        $checked=if ($i -eq $Pick) {'checked'} else {''}
        $image=Get-StudyImage $item.file "$Key $name 鏡頭 $n" $prefix
        $project=Get-StudyProject $item.irsp $prefix
        $summary=Encode-StudyText $item.summary
        $framing=Encode-StudyText $item.framing
        $issues=Encode-StudyText ($item.issues -join '、')
        $missing=Encode-StudyText ($item.missing -join '、')
        $camera=Encode-StudyText "水平 $($item.yaw)°　俯仰 $($item.pitch)°　視角 $($item.fov)°　旋轉 $($item.roll)°"
        "<input class='switch' type='radio' name='$group' id='$group-$n' $checked><label for='$group-$n' aria-label='$name 鏡頭 $n'>$n</label>"
        "<div class='shot'>$image<div class='facts'><p>$framing</p><div class='links'>$project<details><summary>鏡頭資料</summary><p>$summary</p><p>$camera</p>"
        if ($issues) { "<p class='warn'>初檢　$issues</p>" }
        if ($missing) { "<p class='warn'>未符合　$missing</p>" }
        '</details></div></div></div>'
    }
    '</div>'
}
$current=@(Read-StudyJson $Result 'report.json')
$previous=@(Read-StudyJson $Before 'report.json')
$reviews=Read-StudyJson $Result 'review.json'

$rows=foreach ($n in 1..6) {
    $num=$n.ToString('00')
    $key="six-$num"
    $row=$current | Where-Object { $_.id -eq $key }
    $old=$previous | Where-Object { $_.id -eq $key }
    $review=$reviews.$key
    if (@($row).Count -ne 1 -or @($old).Count -ne 1 -or !$review) { throw "Missing or duplicate data for $key" }
    if ($row.text -cne $old.text) { throw "Different source prompts for $key" }
    $pick=[int]$review.pick
    $original=Get-StudyCopy "prompt-$num" $row.text
    $guide=Get-StudyCopy "guide-$num" $review.guide
    $after=Get-StudyImage $review.after "$key 引導後" ''
    $project=Get-StudyProject $review.file ''
    $note=Encode-StudyText $review.note
    $effect=Encode-StudyText $review.effect
    "<tr><th scope='row'><div class='num'>$num</div><div class='prompt'>$original</div><p class='note'>$note</p></th>"
    "<td class='compare'><input class='switch' type='checkbox' id='toggle-$num'><label class='toggle' for='toggle-$num'><span>原版</span><span>回新版</span></label>"
    '<div class="new">'
    Get-StudyDeck $row $key $pick $false
    '</div><div class="old">'
    Get-StudyDeck $old $key $pick $true
    '</div></td>'
    "<td><div class='follow'><div class='result'>$after$project</div><div><div class='guide'><span class='marker'>引導</span> $guide</div><p class='effect'>$effect</p></div></div></td></tr>"
}
$head=@'
<!doctype html>
<html lang="zh-Hant">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>Irism｜六句原文與構圖實測</title>
<style>
*{box-sizing:border-box}
:root{font:15px/1.48 "Segoe UI","Microsoft JhengHei",sans-serif;color:#203639;background:#f3f5f2;--line:#d9e1dc;--green:#096653;--muted:#506668}
body{margin:0}
main{width:min(1500px,97%);margin:14px auto 28px}
header,footer,.bar,.links{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
header{margin:0 0 12px;gap:6px 24px}
h1,p{margin:0}
h1{font-size:1.36rem;letter-spacing:.02em}
h1 span{color:var(--green);margin-right:10px;letter-spacing:.08em}
header p,footer,.facts,.effect,.note{font-size:.89rem;color:var(--muted)}
table{width:100%;border-spacing:0;table-layout:fixed;background:white;border:1px solid var(--line);border-radius:13px;overflow:hidden;text-align:left;overflow-wrap:anywhere}
thead{background:#203c40;color:white;font-size:.88rem}
thead th:first-child{width:24%}
thead th:nth-child(2){width:39%}
th,td{padding:10px 14px;font-weight:400;vertical-align:middle}
thead th{padding-top:7px;padding-bottom:7px;font-weight:600}
tbody tr+tr>*{border-top:1px solid var(--line)}
tbody td{border-left:1px solid #e7ede9}
tbody tr:nth-child(even){background:#f9fbfa}
.prompt,.guide{font-weight:600;line-height:1.55}
.copytext{white-space:pre-wrap}
.num,.marker{display:inline-block;color:var(--green);font-weight:700;font-size:.79rem;background:#e0f1e9;padding:2px 7px;border-radius:6px}
.num{float:left;margin:1px 7px 0 0}
.note,.effect{margin-top:5px}
button,summary,label,a{cursor:pointer;color:var(--green)}
button,.toggle,.deck label{background:#fff;border:1px solid #cad8d3;border-radius:7px;padding:4px 8px;font-weight:600;line-height:1.4}
button{font:inherit;font-size:.79rem;font-weight:500;padding:1px 6px;vertical-align:middle}
button:hover,label:hover{background:#e5f4ed}
a{font-size:.85rem;text-underline-offset:3px}
.switch{position:absolute;width:1px;height:1px;opacity:0}
input:focus-visible+label,:focus-visible{outline:3px solid #c87b19;outline-offset:2px}
.compare{position:relative;vertical-align:top}
.toggle{position:absolute;z-index:1;right:14px;top:10px;font-size:.85rem}
.old,.toggle span+span,.compare>input:checked~.new,.compare>input:checked+label span:first-child{display:none}
.compare>input:checked~.old,.compare>input:checked+label span+span{display:block}
.compare>input:checked+label{background:#ffe9cc;color:#803e10;border-color:#f4cca2}
.deck{display:grid;grid-template-columns:48% repeat(3,31px) 1fr;grid-template-rows:auto 1fr;column-gap:5px;align-items:start}
.deck label{grid-row:1;text-align:center;padding:4px;font-size:.86rem}
.deck label:first-of-type{grid-column:2}
.deck label:nth-of-type(2){grid-column:3}
.deck label:nth-of-type(3){grid-column:4}
.deck input:checked+label{color:white;background:var(--green);border-color:var(--green)}
.old .deck input:checked+label{background:#894311;border-color:#894311}
.shot{display:none}
.deck input:checked+label+.shot{display:contents}
.shot>.image,.shot>.empty{grid-area:1 / 1 / 3 / 2;margin-right:6px}
.facts{grid-area:2 / 2 / 3 / -1;margin-top:9px}
.links{gap:3px 10px;margin-top:6px}
details[open]{width:100%}
details p{margin:4px 0}
.warn{color:#924b20}
.image,.empty{display:grid;place-items:center;border-radius:7px;background:#e9efed;overflow:hidden}
.empty{font-size:.86rem;color:var(--muted);min-height:78px}
.image{cursor:zoom-in}
.image img{display:block;width:100%;height:clamp(104px,8vw,128px);object-fit:contain}
.image:hover{box-shadow:0 0 0 2px var(--green)}
.follow{display:grid;grid-template-columns:39% 1fr;align-items:center;gap:12px}
.result{text-align:center}
.result img{height:clamp(86px,6.8vw,109px)}
.result .project{display:inline-block;margin-top:2px}
footer{margin:10px 0}
dialog{border:none;border-radius:12px;background:#132729;color:white;width:96vw;height:94vh;padding:14px}
dialog[open]{display:flex;flex-direction:column}
dialog::backdrop{background:#071516d9}
dialog img{min-height:0;flex:1;width:100%;object-fit:contain}
.bar{margin-bottom:8px}
.bar a{margin-left:auto;color:white}
.bar button{padding:6px 14px}
@media(max-width:1150px){
th,td{padding:10px}
.toggle{right:8px;top:10px;padding:4px}
.deck{grid-template-columns:45% repeat(3,27px) 1fr;column-gap:3px}
.follow{gap:8px}
}
@media(max-width:920px){
main{width:95%}
table,tbody,tr,td,th{display:block;width:100%;border:0;background:transparent}
thead{display:none}
tbody tr,tbody tr:nth-child(even){display:grid;grid-template-columns:1fr 1fr;background:white;border:1px solid var(--line);border-radius:12px;margin-bottom:12px}
tbody th{grid-column:1/-1}
tbody tr+tr>*{border-top:0}
tbody td,tbody tr+tr td{border-top:1px solid var(--line)}
td.compare{border-left:0}
.follow{grid-template-columns:43% 1fr}
}
@media(max-width:675px){
tbody tr,tbody tr:nth-child(even){display:block}
tbody td{border-left:0}
.deck{grid-template-columns:48% repeat(3,30px) 1fr}
.image img{height:115px}
.result img{height:96px}
label,.deck label,button,.toggle,.project,summary{min-height:32px;line-height:1.7}
.toggle{top:10px;right:10px}
}
@media(max-width:375px){
.deck{grid-template-columns:42% repeat(3,25px) 1fr}
}
</style>
</head>
<body>
<main>
<header><h1><span>Irism</span>六句原文與構圖實測</h1><p>按 1、2、3 切換鏡頭，點圖放大。選「原版」查看更新前的結果。</p></header>
<table aria-label="六組原文、實際構圖與引導後結果">
<thead><tr><th>原文與實測觀察</th><th>原句產生的構圖　／　三個鏡頭</th><th>追加引導與畫面變化</th></tr></thead>
<tbody>
'@
$tail=@'
</tbody>
</table>
<footer>這些畫面是構圖參考。人偶和場景以簡化幾何體代理，請自行確認人物接觸、遮擋與透視。欄位命中不代表畫面好或已理解全文。下載 .irsp 後可用 Irism 開啟編輯。</footer>
</main>
<dialog id="view"><div class="bar"><span></span><a target="_blank" rel="noopener">另開原圖</a><button>關閉 ×</button></div><img alt=""></dialog>
<script>
const view=document.querySelector('#view');
if(view.showModal){
  view.querySelector('button').onclick=()=>view.close();
  for(const link of document.querySelectorAll('a.image')){
    link.addEventListener('click',event=>{
      if(event.ctrlKey||event.metaKey||event.altKey||event.shiftKey)return;
      const img=link.querySelector('img');
      view.querySelector('img').src=img.src;
      view.querySelector('span').textContent=img.alt;
      view.querySelector('a').href=link.href;
      view.showModal();
      event.preventDefault();
    });
  }
}
for(const button of document.querySelectorAll('[data-copy]')){
  button.hidden=false;
  button.onclick=async()=>{
    const source=document.getElementById(button.dataset.copy);
    try{
      await navigator.clipboard.writeText(source.textContent);
      button.textContent='已複製';
    }catch{
      const selection=getSelection(),range=document.createRange();
      range.selectNodeContents(source);selection.removeAllRanges();selection.addRange(range);
      button.textContent='請手動複製';
      try{if(document.execCommand('copy'))button.textContent='已複製'}catch{}
    }
    setTimeout(()=>button.textContent='複製',1900);
  };
}
</script>
</body>
</html>
'@
$destination=Join-Path (Get-Item -LiteralPath $Result).FullName 'index.html'
[System.IO.File]::WriteAllText($destination, ($head + ($rows -join [Environment]::NewLine) + $tail), [System.Text.UTF8Encoding]::new($false))
Write-Output $destination
