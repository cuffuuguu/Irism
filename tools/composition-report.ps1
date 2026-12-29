[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Result,
    [string]$Before
)
$ErrorActionPreference = 'Stop'

# Keep the source JSON intact, including one-item arrays and non-ASCII prompts.
function Read-CompositionData([string]$Folder) {
    $file = Join-Path $Folder 'report.json'
    $json = (Get-Content -LiteralPath $file -Raw -Encoding UTF8).Trim()
    if (-not $json.StartsWith('[')) { throw "Expected a JSON array in $file" }
    $null = ConvertFrom-Json -InputObject $json
    # No input can end the non-executable script element.
    return $json.Replace('<', '\u003c')
}

$current = Read-CompositionData $Result
$previous = if ($Before) { Read-CompositionData $Before } else { 'null' }
$html = @'
<!doctype html>
<html lang="zh-Hant">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; object-src 'none'">
<title>Irism · 構圖測試報告</title>
<style>
:root{font:15px/1.58 "Segoe UI","Microsoft JhengHei",sans-serif;color:#1e313b;background:#f2f4f3;--muted:#536975;--edge:#d9e2e2;--ink:#15313a;--accent:#116b60}
*{box-sizing:border-box}
body,h1,h2,h3,p{margin:0}
body{overflow-wrap:anywhere}
main{width:min(1320px,94%);margin:22px auto 60px}
button,select,input,a{font:inherit;color:inherit}
button,select,input,.btn{min-width:0;min-height:39px;padding:7px 11px;border:1px solid #cbd8da;border-radius:9px;background:#fff;text-decoration:none}
button,a,select{cursor:pointer}
button:hover,.btn:hover,button[aria-pressed=true]{background:#e5f5ed;border-color:var(--accent);color:#124d42}
:focus-visible{outline:3px solid #df8422;outline-offset:2px}
header{display:grid;grid-template-columns:3fr 2fr;background:var(--ink);color:#fff;border-radius:20px;overflow:hidden}
.intro{padding:clamp(20px,3vw,42px);align-self:center}
.brand{color:#9ae9cb;letter-spacing:.12em;font-size:.84rem;font-weight:700}
h1{font-size:clamp(1.75rem,3.3vw,3rem);letter-spacing:.02em;line-height:1.25;margin:12px 0}
.note{color:#d3e4e7;font-size:.94rem}
#overview{margin:16px 0 6px;color:#d1f9ec;font-weight:600}
#hero{position:relative;padding:0;border:0;border-radius:0;background:#28444e;overflow:hidden;cursor:zoom-in}
#hero img{display:block;width:100%;height:100%;position:absolute;inset:0;object-fit:contain}
#hero span{position:absolute;bottom:10px;left:12px;background:#142931d9;color:white;padding:4px 10px;border-radius:8px;font-size:.83rem}
header.solo{display:block}
#stats{display:grid;grid-template-columns:repeat(6,1fr);gap:9px;margin:14px 0}
#stats button{display:flex;flex-direction:column;text-align:left;padding:12px 16px;border-radius:13px}
#stats strong{font-size:1.75rem;line-height:1.35;font-variant-numeric:tabular-nums}
small,.muted,#count,label,.hint{font-size:.85rem;color:var(--muted)}
#stats small{margin-top:3px}
.tag{display:inline-block;padding:3px 9px;background:#edf1f4;color:#425968;border-radius:7px;font-size:.84rem;font-weight:600}
.full{color:#105c4e;background:#daf3e9}
.part{color:#835516;background:#fff0c8}
.fail{color:#a33231;background:#ffe5df}
.reject{color:#3b518e;background:#e6ebff}
.controls{display:grid;grid-template-columns:2fr repeat(3,1fr) auto;gap:10px;align-items:end}
label{display:grid;gap:3px;min-width:0}
input,select{color:var(--ink);width:100%;height:41px}
.bar,.row,.actions,.nav{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.bar{justify-content:space-between;margin:16px 0 10px}
#cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,485px),1fr));gap:15px;align-items:start}
article{min-width:0;padding:17px;border:1px solid var(--edge);background:white;border-radius:16px;box-shadow:0 3px 7px #1c354707}
h2{font-size:1.05rem;line-height:1.55;margin:10px 0;white-space:pre-wrap}
.row strong{font:600 .9rem ui-monospace,monospace;margin-right:auto}
.actions{margin:10px 0}
.actions>*{font-size:.87rem;min-height:35px}
.preview{display:block;position:relative;width:100%;padding:0;background:#e9eeee;border:0;overflow:hidden;cursor:zoom-in}
.preview img{display:block;width:100%;height:clamp(175px,22vw,320px);object-fit:contain}
.strip{display:flex;gap:6px;overflow:auto;margin:8px 0;padding:3px}
.strip button{flex:none;padding:4px 9px;font-size:.85rem}
.strip img{display:inline-block;height:42px;width:62px;object-fit:contain;vertical-align:middle;margin-right:6px}
.hint{padding:9px 0}
.warn,.error{margin:6px 0;padding:6px 10px;border-radius:6px;font-size:.9rem;color:#7b4e0b;background:#fff6e2}
.error{color:#902421;background:#ffece9}
.summary{white-space:pre-wrap;font-size:.93rem;margin-top:8px}
#bottom{justify-content:center;margin:18px 0}
button:disabled{cursor:default;opacity:.45}
dialog{background:#11242c;color:#fff;width:96vw;height:94vh;border:0;border-radius:14px;padding:12px}
dialog[open]{display:flex;flex-direction:column}
dialog::backdrop{background:#07131ed9}
dialog img{width:100%;flex:1;min-height:0;object-fit:contain}
dialog a{color:white}
dialog button{color:var(--ink)}
dialog .bar{margin:0 0 8px}
textarea{display:block;width:100%;min-height:85px;font:inherit}
@media(max-width:800px){
#stats{grid-template-columns:repeat(3,1fr)}
.controls{grid-template-columns:1fr 1fr}
.controls label:first-child{grid-column:1/-1}
#hero{min-height:180px}
}
@media(max-width:620px){
main{margin-top:10px}
header{display:block}
#hero{width:100%;display:block}
#hero[hidden]{display:none}
#stats{gap:6px}
#stats button{padding:9px}
#stats strong{font-size:1.45rem}
#stats small{font-size:.76rem}
article{padding:13px}
.preview img{height:235px}
input,select{font-size:16px}
}
</style>
</head>
<body>
<main>
<header class="solo">
<div class="intro">
<div class="brand">IRISM　/　構圖測試</div>
<h1>文字構圖測試報告</h1>
<p class="note">欄位命中不代表畫面好或有理解全文。請逐張檢查人物、視線、遮擋與取景。</p>
<p id="overview"></p>
<p class="note" id="diff"></p>
</div>
<button id="hero" hidden><img alt="draw-01 構圖預覽"><span>draw-01　查看原圖 ↗</span></button>
</header>
<section id="stats" aria-label="依結果篩選"></section>
<p class="muted" style="margin:0 0 14px">「全符合」表示每張候選都符合指定欄位。未解析詞另列，不計入缺漏。切換候選縮圖可逐張檢查，點大圖看原圖。</p>
<div class="controls">
<label>搜尋<input id="query" type="search" placeholder="編號、提示詞、候選摘要或問題"></label>
<label>分類<select id="group"></select></label>
<label>語言<select id="lang"></select></label>
<label>排序<select id="order"><option value="source">原始順序</option><option value="issues">問題優先</option><option value="id">編號</option><option value="group">分類</option><option value="many">候選數多到少</option></select></label>
<button id="reset">清除篩選</button>
</div>
<div class="bar"><span id="count" aria-live="polite"></span><div id="top" class="nav"></div></div>
<section id="cards" aria-label="測試案例"></section>
<div id="bottom" class="nav"></div>
</main>
<dialog id="viewer"><div class="bar"><span id="caption"></span><a target="_blank" rel="noopener noreferrer">另開原圖 ↗</a><button>關閉 ×</button></div><img alt="候選原圖"></dialog>
<script id="now" type="application/json">
'@
$html += $current + '</script><script id="before" type="application/json">' + $previous + '</script>'
$html += @'
<script>
'use strict';
const $=id=>document.getElementById(id);
const now=JSON.parse($('now').textContent), before=JSON.parse($('before').textContent);
const types={all:'全部',full:'全符合',part:'局部符合',fail:'錯誤',reject:'預期拒絕',other:'其他'};
const list=a=>Array.isArray(a)?a:[];
function status(r){
  if(r.ok) return r.rejected?'reject':'full';
  if(r.rejected||r.error) return 'fail';
  if(list(r.candidates).length && (list(r.missing).length||r.candidates.some(c=>list(c.missing).length))) return 'part';
  return 'other';
}
const el=(tag,text,cls)=>{
  const n=document.createElement(tag);
  if(text!=null)n.textContent=String(text);
  if(cls)n.className=cls;
  return n;
};
const button=(text,fn)=>{const n=el('button',text);n.onclick=fn;return n};
// Encode each component and exclude drives, absolute paths, dot segments,
// scheme delimiters, device names and encoded separators.
function localPath(v,project=false){
  if(typeof v!=='string'||!v)return '';
  const parts=v.replace(/\\/g,'/').split('/');
  if(parts.some(s=>!s||s!==s.trim()||/[. ]$|[\x00-\x1f<>:"|?*#%]/.test(s)||/^(?:con|prn|aux|nul|com\d|lpt\d)(?:\.|$)/i.test(s)))return '';
  if(!(project?/\.irsp$/i:/\.(?:png|jpe?g|webp|gif|bmp)$/i).test(v))return '';
  return './'+parts.map(encodeURIComponent).join('/');
}
function stats(rows){
  const s={all:rows.length,full:0,part:0,fail:0,reject:0,other:0,images:0,alerts:0};
  for(const r of rows){
    s[status(r)]++;
    for(const c of list(r.candidates)){s.images++; if(list(c.issues).length)s.alerts++}
  }
  return s;
}
const totals=stats(now), old=before?stats(before):null;
const sign=n=>n>0?'+'+n:n<0?'−'+Math.abs(n):'±0';
const pass=s=>s.full+s.reject;
const rate=s=>s.all?(100*pass(s)/s.all).toFixed(1)+'%':'—';
$('overview').textContent='符合預期 '+pass(totals)+' / '+totals.all+'（'+rate(totals)+'）　候選 '+totals.images+' 張，'+totals.alerts+' 張有初檢提醒';
$('diff').textContent=old?'前次 '+pass(old)+' / '+old.all+'（'+rate(old)+'）　符合預期 '+sign(pass(totals)-pass(old))+' 筆，含預期拒絕。下列差異依兩次總數計算。':'符合預期包含全符合與預期拒絕。點選統計卡篩選結果。';
const viewer=$('viewer');
function zoom(path,caption){
  viewer.querySelector('img').src=path;
  viewer.querySelector('a').href=path;
  $('caption').textContent=caption;
  viewer.showModal();
}
viewer.querySelector('button').onclick=()=>viewer.close();
const hero=$('hero'), cover=list(now.find(r=>r.id==='draw-01')?.candidates).map(c=>localPath(c.file)).find(Boolean);
if(cover){
  hero.hidden=false;
  hero.parentElement.className='';
  hero.onclick=()=>zoom(cover,'draw-01');
  const image=hero.querySelector('img');
  image.onerror=()=>{hero.hidden=true;hero.parentElement.className='solo'};
  image.src=cover;
}
let active='all',page=0;
const pageSize=12,collator=new Intl.Collator('zh-Hant',{numeric:true});
const compare=(a,b)=>collator.compare(a,b);
for(const key of Object.keys(types)){
  const b=button('',()=>{active=key;update()});
  b.dataset.status=key;
  b.append(el('span',types[key],'tag '+key),el('strong',totals[key]));
  if(old)b.append(el('small','前次 '+old[key]+'（'+sign(totals[key]-old[key])+'）'));
  $('stats').append(b);
}
for(const k of ['group','lang']){
  const choices=[...new Set(now.map(r=>r[k]).filter(Boolean))].sort(compare);
  $(k).add(new Option(k==='lang'?'所有語言':'所有分類',''));
  for(const v of choices)$(k).add(new Option(v,v));
}
const blind=now.filter(r=>r.blind);
if(blind.length){
  const blindStats=stats(blind),b=button('留出測試　'+pass(blindStats)+' / '+blind.length+' 符合預期',()=>{
    b.setAttribute('aria-pressed',String(b.getAttribute('aria-pressed')!=='true'));
    update();
  });
  b.id='blind';b.setAttribute('aria-pressed','false');
  const note=el('div',null,'row');
  note.append(b,el('small','留出題未參與規則設計。點選只看這組。'));
  $('stats').after(note);
  note.style.marginBottom='12px';
}
function message(parent,label,arr,cls='warn'){
  if(list(arr).length)parent.append(el('p',label+'　'+arr.join('、'),cls));
}
function candidatePanel(r,card){
  const cs=list(r.candidates);
  if(!cs.length)return;
  const preview=el('div'),strip=el('div',null,'strip'),meta=el('div');
  card.append(preview,strip,meta);
  function choose(i){
    const c=cs[i],path=localPath(c.file),project=localPath(c.irsp,true);
    const caption=r.id+' · 候選 '+(i+1)+' / '+cs.length;
    preview.replaceChildren();meta.replaceChildren();
    [...strip.children].forEach((b,j)=>b.setAttribute('aria-pressed',String(i===j)));
    if(path){
      const b=button('',()=>zoom(path,caption)),image=el('img');
      b.className='preview';b.title='點擊檢視原圖';
      image.alt=caption;image.loading='lazy';
      image.onerror=()=>b.replaceWith(el('p','圖片讀取失敗，請確認檔案與報告放在一起。','warn'));
      image.src=path;b.append(image);preview.append(b);
    }else preview.append(el('p',c.file?'圖片路徑無效':'此候選未輸出圖片','hint'));
    const row=el('div',null,'actions');
    row.append(el('strong','候選 '+(i+1)+' / '+cs.length));
    if(project){
      const link=el('a','下載 .irsp','btn');
      link.href=project;link.download='';row.append(link);
    }else if(c.irsp)row.append(el('small','樣本路徑無效'));
    meta.append(row);
    if(c.summary)meta.append(el('p',c.summary,'summary'));
    const data=[c.framing];
    for(const [key,name] of Object.entries({yaw:'水平',pitch:'俯仰',roll:'旋轉',distance:'距離',fov:'視角'})){
      if(Number.isFinite(c[key]))data.push(name+' '+Number(c[key].toFixed(2))+(key==='distance'?'':'°'));
    }
    meta.append(el('p',data.filter(Boolean).join(' · '),'muted'));
    message(meta,'此候選缺漏',c.missing,'error');
    message(meta,'構圖初檢',c.issues);
  }
  if(cs.length>1)cs.forEach((c,i)=>{
    const b=button(String(i+1),()=>choose(i)),path=localPath(c.file);
    if(path){
      const img=el('img');img.alt='';img.loading='lazy';img.onerror=()=>img.remove();
      img.src=path;b.prepend(img);
    }
    b.title='查看候選 '+(i+1);
    strip.append(b);
  });
  else strip.remove();
  choose(0);
}
async function copyPrompt(b,text){
  try{await navigator.clipboard.writeText(text);b.textContent='已複製';setTimeout(()=>b.textContent='複製提示詞',1600)}
  catch{
    let area=b.parentElement.querySelector('textarea');
    if(!area){
      area=el('textarea');area.readOnly=true;area.value=text;b.parentElement.append(area);
    }
    area.focus();area.select();b.textContent='已選取，請手動複製';
    try{if(document.execCommand('copy')){area.remove();b.textContent='已複製'}}catch{}
  }
}
function card(r){
  const box=el('article'),head=el('div',null,'row'),key=status(r);
  head.append(el('strong',r.id),el('span',r.group,'tag'),el('span',r.lang,'tag'),el('span',types[key],'tag '+key));
  if(r.blind)head.append(el('span','留出','tag'));
  const actions=el('div',null,'actions'),copy=button('複製提示詞',()=>copyPrompt(copy,r.text));
  actions.append(copy,el('small','預期　'+(r.expect||'未指定')));
  box.append(head,el('h2',r.text),actions);
  if(r.error)box.append(el('p',r.error,key==='reject'?'hint':'error'));
  message(box,'缺漏欄位',r.missing,'error');
  message(box,'未解析詞',r.unknown);
  candidatePanel(r,box);
  return box;
}
const searchText=now.map(r=>[
  r.id,r.lang,r.group,r.text,r.expect,r.error,...list(r.missing),...list(r.unknown),
  ...list(r.candidates).flatMap(c=>[c.summary,c.framing,...list(c.missing),...list(c.issues)])
].join(' ').toLowerCase());
const priority={fail:0,part:1,other:2,full:3,reject:4};
const sorts={
  id:(a,b)=>compare(a.id,b.id),
  group:(a,b)=>compare(a.group,b.group)||compare(a.id,b.id),
  many:(a,b)=>list(b.candidates).length-list(a.candidates).length,
  issues:(a,b)=>priority[status(a)]-priority[status(b)]||issueCount(b)-issueCount(a)
};
function issueCount(r){return list(r.candidates).reduce((sum,c)=>sum+list(c.issues).length,0)}
function update(index=0){
  page=index;
  const query=$('query').value.trim().toLowerCase(),group=$('group').value,lang=$('lang').value;
  const blindOnly=$('blind')?.getAttribute('aria-pressed')==='true';
  const hits=now.filter((r,i)=>(active==='all'||status(r)===active)&&(!blindOnly||r.blind)&&
    (!group||group===r.group)&&(!lang||lang===r.lang)&&(!query||searchText[i].includes(query)));
  const sort=sorts[$('order').value];if(sort)hits.sort(sort);
  for(const b of $('stats').children)b.setAttribute('aria-pressed',String(b.dataset.status===active));
  const start=page*pageSize,subset=hits.slice(start,start+pageSize);
  $('count').textContent=hits.length?types[active]+'　顯示 '+(start+1)+'–'+(start+subset.length)+' / '+hits.length+' 筆':'沒有符合條件的案例，請調整篩選。';
  $('cards').replaceChildren(...subset.map(card));
  for(const id of ['top','bottom']){
    const nav=$(id);nav.replaceChildren();
    if(hits.length<=pageSize)continue;
    const jump=n=>{update(n);$('count').scrollIntoView({block:'start'})};
    const prev=button('上一頁',()=>jump(page-1)),next=button('下一頁',()=>jump(page+1));
    prev.disabled=page===0;next.disabled=start+pageSize>=hits.length;
    nav.append(prev,el('small',(page+1)+' / '+Math.ceil(hits.length/pageSize)),next);
  }
}
for(const key of ['lang','group','order'])$(key).onchange=()=>update();
$('query').oninput=()=>update();
$('reset').onclick=()=>{
  active='all';$('query').value='';
  for(const id of ['lang','group','order'])$(id).selectedIndex=0;
  $('blind')?.setAttribute('aria-pressed','false');
  update();
};
update();
</script>
</body>
</html>
'@
$outputFile = Join-Path (Get-Item -LiteralPath $Result).FullName 'index.html'
[System.IO.File]::WriteAllText($outputFile, $html, [System.Text.UTF8Encoding]::new($false))
Write-Output $outputFile
