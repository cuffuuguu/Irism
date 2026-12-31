//! Per-workspace memory policy. No change to an artist's Windows paging
//! settings. Scratch data is local, disposable and independent of recovery.
use super::*;
use crate::{migration::tr,publishing::{Form,Panel,caption,value}};
use irism_core::memory::{self as ram,MIB};
use serde::{Serialize,Deserialize};
use std::{fs,io,os::windows::fs::OpenOptionsExt};
use windows_sys::Win32::{System::SystemInformation::{MEMORYSTATUSEX,GlobalMemoryStatusEx},Storage::FileSystem::GetDriveTypeW};

pub(super) const COMMAND:&str="device.memory";
const PREF:&str="resources-v1.json";
const AMOUNT:i32=101;
const AUTO:i32=102;
const FOLDER:i32=103;
const SELECT:i32=104;
const DEFAULT:i32=105;
const USED:i32=106;
const DISK:i32=107;
const PATH_HINT:i32=108;
const LABEL:i32=109;

fn physical()->(usize,usize){
    let mut s=MEMORYSTATUSEX{dwLength:size_of::<MEMORYSTATUSEX>() as u32,..Default::default()};
    if unsafe{GlobalMemoryStatusEx(&mut s)}==0{return (8192,4096)}
    ((s.ullTotalPhys/MIB as u64) as usize,(s.ullAvailPhys/MIB as u64) as usize)
}
fn limit(total:usize)->usize{
    (total.saturating_mul(3)/4).clamp(ram::MIN_MIB,ram::MAX_MIB)
}
fn suggested((total,free):(usize,usize))->usize{
    (total/2).min(free.saturating_mul(2)/3).clamp(ram::MIN_MIB,limit(total))
}
fn local_path(p:&Path)->bool{
    use std::path::{Component,Prefix};
    let Some(Component::Prefix(prefix))=p.components().next() else{return false};
    let Prefix::Disk(drive)=prefix.kind() else{return false};
    let drive=wide(&format!("{}:\\",drive as char));
    // Fixed / removable / RAM disk. Reparse targets are checked after resolving.
    matches!(unsafe{GetDriveTypeW(drive.as_ptr())},2|3|6)
}
fn usable(p:&Path)->bool{
    if !p.is_absolute()||!local_path(p){return false}
    let Ok(real)=p.canonicalize() else{return false};
    let Some(raw)=real.to_str().and_then(|s|s.strip_prefix(r"\\?\")) else{return false};
    if !local_path(Path::new(raw))||!p.is_dir(){return false}
    let name=format!(".irism-scratch-{}-{}.tmp",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
    fs::OpenOptions::new().write(true).create_new(true).share_mode(0).custom_flags(0x04000000).open(p.join(name)).is_ok()
}
#[derive(Clone,Default,Debug,Serialize,Deserialize,PartialEq)]
struct Prefs{
    mib:Option<usize>,
    scratch:Option<PathBuf>,
}
impl Prefs {
    fn load(dir:&Path)->Self{
        let path=dir.join(PREF);
        if !fs::symlink_metadata(&path).is_ok_and(|m|m.is_file()&&m.len()<=8192){return Self::default()}
        fs::read(path).ok().and_then(|v|serde_json::from_slice(&v).ok()).unwrap_or_default()
    }
    fn save(&self,dir:&Path)->io::Result<()>{
        let path=dir.join(PREF);
        let temp=dir.join(format!(".resources-{}-{}.tmp",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
        let bytes=serde_json::to_vec(self).map_err(io::Error::other)?;
        use std::io::Write;
        let mut file=fs::File::create_new(&temp)?;
        let result=(||{
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp,&path)
        })();
        if result.is_err(){let _=fs::remove_file(temp);}
        result
    }
}
pub(super) struct Resources{
    prefs:Prefs,
    scratch:Option<PathBuf>,
    limit:usize,
    pressure:bool,
    near:bool,
    last:Option<Instant>,
}
impl Resources{
    pub(crate) fn low_memory(&self)->bool{self.pressure||self.near}
    pub(super) fn read(dir:&Path)->Self{
        Self::new(Prefs::load(dir))
    }
    fn new(prefs:Prefs)->Self{
        let size=physical();
        let limit=prefs.mib.unwrap_or_else(||suggested(size)).clamp(ram::MIN_MIB,limit(size.0));
        let folder=prefs.scratch.clone().unwrap_or_else(std::env::temp_dir);
        let scratch=usable(&folder).then_some(folder);
        ram::configure_mib(limit);
        Self{prefs,scratch,limit,pressure:false,near:false,last:None}
    }
}

pub(super) fn title(l:Lang)->&'static str{
    tr(l,["記憶體與暫存","内存与暂存","メモリと作業用ディスク","Memory and scratch disk","메모리 및 작업 디스크"])
}
fn default_path(l:Lang)->&'static str{
    tr(l,["系統暫存資料夾","系统临时文件夹","システムの一時フォルダー","System temporary folder","시스템 임시 폴더"])
}
fn disk_issue(l:Lang)->&'static str{
    tr(l,["暫存位置無法寫入，請選擇本機資料夾。","暂存位置不可写，请选择本地文件夹。","作業用ディスクに書き込めません。別のローカルフォルダーを選択してください。","Choose a writable folder on a local drive.","쓰기 가능한 로컬 폴더를 선택하세요."])
}
fn summary(l:Lang,live:usize,undo:usize,stored:usize)->String{
    let a=tr(l,["畫稿預算用量","画稿预算用量","作画用の見積もり","Document estimate","작품 예상치"]);
    let b=tr(l,["復原","撤销","取り消し","Undo","실행 취소"]);
    let c=tr(l,["暫存檔","暂存文件","一時ファイル","Scratch","임시 파일"]);
    format!("{a} {} MiB    ·    {b} {} MiB    ·    {c} {} MiB",live.div_ceil(MIB),undo.div_ceil(MIB),stored.div_ceil(MIB))
}
struct Dialog{
    l:Lang,
    prefs:Prefs,
    size:(usize,usize),
    stats:String
}
impl Dialog{
    fn path(&self)->String{
        self.prefs.scratch.as_ref().map_or_else(||default_path(self.l).to_owned(),|p|p.to_string_lossy().into_owned())
    }
    fn form(&self)->Form{
        let l=self.l;
        let mut f=Form::new(title(l),360,173);
        let memory=tr(l,["記憶體預算","内存预算","メモリの割り当て","Memory budget","메모리 할당량"]);
        f.label(LABEL,[12,16,116,15],memory);
        f.edit(AMOUNT,[131,12,56,17],&self.prefs.mib.map_or_else(String::new,|m|m.to_string()));
        f.label(110,[192,16,34,13],"MiB");
        f.button(AUTO,[226,10,122,20],&format!("{} ({} MiB)",tr(l,["自動","自动","自動","Auto","자동"]),suggested(self.size)));
        f.label(USED,[12,38,336,22],&self.stats);
        f.label(DISK,[12,63,220,15],tr(l,["復原暫存位置","撤销缓存位置","取り消し履歴の保存先","Undo scratch folder","작업 기록 임시 폴더"]));
        f.control(0x81,FOLDER,0x0800|0x0080|WS_BORDER,[12,79,269,17],&self.path());
        f.button(SELECT,[285,78,63,19],tr(l,["瀏覽…","浏览…","参照…","Browse…","찾아보기…"]));
        f.label(PATH_HINT,[12,103,336,31],tr(l,["預算由所有開啟的作品共用。留空為自動。關閉作品後會移除復原暫存檔。","所有作品共享预算。留空为自动。关闭作品后将移除撤销缓存。","開いている作品で共有します。空欄で自動設定。作品を閉じると一時ファイルは削除されます。","Shared across open documents. Leave blank for automatic sizing. Closing a document removes its undo files.","열려 있는 모든 작품에서 공유합니다. 비우면 자동으로 설정하며 작품을 닫으면 임시 파일이 삭제됩니다."]));
        f.button(DEFAULT,[12,141,94,20],tr(l,["恢復預設","恢复默认","初期設定に戻す","Reset defaults","기본값 복원"]));
        f.button(IDCANCEL,[200,141,70,20],tr(l,["取消","取消","キャンセル","Cancel","취소"]));
        f.button(IDOK,[278,141,70,20],tr(l,["套用","应用","適用","Apply","적용"]));
        f
    }
    fn parse(&self,amount:&str)->Result<Option<usize>,String>{
        if amount.trim().is_empty(){return Ok(None)}
        let range=ram::MIN_MIB..=limit(self.size.0);
        amount.trim().parse::<usize>().ok().filter(|n|range.contains(n)).map(Some)
            .ok_or_else(||format!("{} – {} MiB",range.start(),range.end()))
    }
}
impl Panel for Dialog {
    unsafe fn event(&mut self,h:HWND,m:u32,w:WPARAM,_:LPARAM)->isize{
        let id=(w&65535) as i32;
        let l=self.l;
        match (m,id){
            (WM_COMMAND,IDOK)=>{
                match self.parse(&value(h,AMOUNT)){
                    Ok(n)=>self.prefs.mib=n,
                    Err(e)=>{msg(h,&e,MB_ICONWARNING);return 1}
                }
                if let Some(p)=&self.prefs.scratch && !usable(p){msg(h,disk_issue(l),MB_ICONWARNING);return 1}
                EndDialog(h,1);
            }
            (WM_COMMAND,SELECT)=>{
                if let Some(dir)=migration::choose_folder(h,title(l)){
                    if usable(&dir){self.prefs.scratch=Some(dir);caption(h,FOLDER,&self.path());}
                    else{msg(h,disk_issue(l),MB_ICONWARNING);}
                }
            }
            (WM_COMMAND,AUTO|DEFAULT)=>{
                if id==DEFAULT{self.prefs.scratch=None;caption(h,FOLDER,&self.path());}
                caption(h,AMOUNT,"")
            }
            (WM_COMMAND,IDCANCEL)|(WM_CLOSE,_)=>{EndDialog(h,0);}
            _=>return 0
        }
        1
    }
}

impl App{
    fn memory_usage(&self)->(usize,usize,usize){
        self.parked_engines().chain(std::iter::once(&self.work.e)).fold((0usize,0usize,0usize),|(used,h,c),e|{
            let (hot,cold)=e.history_usage();
            (used.saturating_add(e.doc().total_tiles().saturating_mul(BYTES+96)),h.saturating_add(hot),c.saturating_add(cold))
        })
    }
    pub(super) unsafe fn resource_settings(&mut self,h:HWND)->Result<(),String>{
        let l=self.work.lang();
        let (used,hot,cold)=self.memory_usage();
        let dir=self.session.parent().ok_or_else(||disk_issue(l).to_owned())?.to_owned();
        let mut ui=Dialog{l,prefs:Prefs::load(&dir),size:physical(),stats:summary(l,used,hot,cold)};
        if ui.form().show(h,self.painter(),&mut ui)?!=1{return Ok(())}
        ui.prefs.save(&dir).map_err(|_|disk_issue(l).to_owned())?;
        self.resources=Some(Resources::new(ui.prefs));
        self.work.e.retry_scratch();
        self.parked_engines_mut().for_each(Engine::retry_scratch);
        self.update_resources();
        Ok(())
    }
    pub(super) fn update_resources(&mut self){
        let Some(mut r)=self.resources.take()else{return};
        if self.work.busy()||self.drag!=Drag::Idle{
            self.resources=Some(r);return;
        }
        // Conservative logical occupancy also accounts for masks, pigments
        // and off-canvas pixels. Physical usage can be lower with shared tiles.
        let parked=self.parked_engines().map(|e|e.doc().total_tiles()).sum::<usize>();
        let count=self.parked_engines().count();
        if r.last.is_none_or(|t|t.elapsed()>=std::time::Duration::from_secs(2)){
            let (total,free)=physical();
            let threshold=(total/20).clamp(256,2048);
            r.pressure=free<if r.pressure{threshold*2}else{threshold};
            r.last=Some(Instant::now());
        }
        let mem=r.limit*MIB;
        let cold=r.scratch.as_deref();
        let history=if r.pressure{mem/40}else{mem/6};
        let active=if count>0{history/2}else{history};
        let left=mem.saturating_sub(parked.saturating_mul((BYTES+96)*3/2));
        let mut warned=false;
        for e in self.parked_engines_mut(){
            e.set_working_set(mem,history/(count*2),cold);
            warned|=e.budget_warning();
        }
        self.work.e.set_working_set(left,active,cold);
        warned|=self.work.e.budget_warning();
        let used=self.work.doc().total_tiles().saturating_add(parked);
        let near=used.saturating_mul(10)>=ram::tile_limit().saturating_mul(9)||r.pressure;
        if warned{
            self.status=tr(self.work.lang(),["無法使用部分復原暫存，請另存並檢查暫存磁碟。","部分撤销缓存不可用，请另存并检查暂存盘。","一部の履歴が利用できません。別名で保存し、作業用ディスクを確認してください。","Part of the undo history is unavailable. Save a copy and check the scratch disk.","일부 작업 기록을 사용할 수 없습니다. 사본을 저장하고 임시 디스크를 확인하세요."]).into();
        }else if near&&!r.near{
            self.status=tr(self.work.lang(),["記憶體預算接近上限，建議存檔並關閉其他畫稿。","内存预算接近上限，请保存并关闭其他作品。","メモリの余裕が少なくなっています。保存して、ほかの作品を閉じてください。","Memory is running low. Save your work and close other documents.","메모리가 부족합니다. 저장 후 다른 작품을 닫으세요."]).into()
        }else if r.last.is_some() && cold.is_none() && r.prefs.scratch.is_some(){
            self.status=disk_issue(self.work.lang()).into();
            r.prefs.scratch=None;
        }
        r.near=near;
        self.resources=Some(r)
    }
}
