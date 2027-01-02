package studio.irism.experimental;

import android.app.*;
import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.os.*;
import android.provider.OpenableColumns;
import android.widget.*;
import java.io.*;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.text.DateFormat;
import java.util.*;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

// All content URIs are chosen by the user. Never save back to an imported URI.
// The queue only touches detached snapshots and not-yet-installed sessions.
final class StudioFiles {
    static final int IMPORT=100, PNG=101, IRSP=102, BRUSH=103;
    private static final int PLACE=104, PSD=105, PSB=106, CLIP=107, EXPORT_BRUSH=108;
    private static final int ALPHA_PNG=109, JPEG=110, WEBP=111, TIFF=112, MODEL=113, PHOTO=114;
    private static final int EXPORT_SET=115, CMYK_TIFF=116, CMYK_JPEG=117, PROOF_ICC=118,
            RGB_ICC=119, REFERENCE=120, MiB=1024*1024;
    void profile(boolean proof){choose(proof?PROOF_ICC:RGB_ICC);}
    private static boolean profileAction(int code){return code==PROOF_ICC||code==RGB_ICC;}
    private static final ExecutorService IO=Executors.newSingleThreadExecutor();
    private final Handler main=new Handler(Looper.getMainLooper());
    private final Runnable saveTask=()->writeDraft(false);
    private final Studio app;
    private final SharedPreferences prefs;
    private File draft;
    private File stagedExport;
    private int requested;
    private boolean replaceModel,savingVersion;
    private Runnable modelRefresh;

    StudioFiles(Studio app){
        this.app=app;prefs=app.getSharedPreferences("drawing",Context.MODE_PRIVATE);
    }
    private static final int MAX_DOCUMENTS=4;
    private static final class Document {
        final long doc;
        final Palette.Inks inks=new Palette.Inks();
        final File file;
        long tracker;
        Uri source;
        float[] view;
        String title;
        boolean notified;
        Document(long doc,File file,String title,boolean saved){
            this.doc=doc;this.file=file;this.title=title;
            tracker=Recovery.create(doc,saved);
        }
        int state(){return tracker==0?Recovery.WRONG:Recovery.state(tracker,doc);}
        void release(boolean ownsSession){
            Recovery.drop(tracker);tracker=0;
            if(ownsSession)Bridge.drop(doc);
        }
    }
    private final ArrayList<Document> open=new ArrayList<>();
    private Document active;
    Palette.Inks inks(){return active.inks;}
    String title(){return active!=null?active.title:L10n.t("未命名");}
    boolean dirty(){return active!=null && (active.state() & ~Recovery.BUSY)!=0;}
    int documentCount(){return open.size();}
    int currentIndex(){return open.indexOf(active);}
    String title(int index){
        return index>=0 && index<open.size()?open.get(index).title:"";
    }
    boolean dirty(int index){
        return index>=0 && index<open.size() && (open.get(index).state() & ~Recovery.BUSY)!=0;
    }
    void selectDocument(int index){
        if(index>=0 && index<open.size() && app.ready())switchTo(open.get(index));
    }
    void trim(int level){
        for(Document d:open)if(d!=active)MemoryBudget.trim(d.doc,level);
    }
    void schedule(){
        main.removeCallbacks(saveTask);
        if(active==null || active.doc!=app.doc || !app.alive())return;
        app.refreshDocumentBar();
        int delay=Recovery.delay(active.tracker,active.doc);
        if(delay>=0)main.postDelayed(saveTask,delay);
    }
    void stop(){
        main.removeCallbacks(saveTask);
        requested=0;
        modelRefresh=null;
        discardExport();
        // The activity owns the displayed session. Only inactive sessions
        // belong to the deck. A detached writer owns its own snapshot.
        for(Document d:open)d.release(d!=active);
        open.clear();active=null;
    }
    void flush(){writeDraft(true);}
    private void writeDraft(boolean force){
        main.removeCallbacks(saveTask);
        Document d=active;
        if(d==null || app.doc!=d.doc || app.board==null)return;
        if(app.board.busy()){
            if(app.alive())main.postDelayed(saveTask,100);
            return;
        }
        long ticket=Recovery.begin(d.tracker,d.doc,force);
        if(ticket==0){schedule();return;}
        long copy=Bridge.snapshot(d.doc);
        if(copy==0){saved(d,ticket,Recovery.FAILED);return;}
        IO.execute(()->{
            int result=Recovery.write(copy,d.file.getAbsolutePath());
            if(result==Recovery.SAVED)prefs.edit().putString("latest",d.file.getName()).apply();
            main.post(()->saved(d,ticket,result));
        });
    }
    private void saved(Document d,long ticket,int result){
        if(d.tracker==0 || !Recovery.finish(d.tracker,ticket,result))return;
        if(result==Recovery.SAVED)d.notified=false;
        else if(!d.notified){
            d.notified=true;
            app.notice(result==Recovery.DISK_FULL?L10n.t("儲存空間不足，請另存至其他位置"):L10n.t("草稿儲存失敗，請先匯出原稿"));
        }
        if(d==active)schedule();
    }
    void afterSave(Runnable action){
        if(app.loading || requested!=0)return;
        if(app.doc==0){action.run();return;}
        Document current=active;
        if(current==null || !app.ready())return;
        flush();app.loading=true;
        IO.execute(()->main.post(()->{
            if(!app.alive())return;
            app.loading=false;
            if(active==current && current.state()==0)action.run();
            else app.notice(L10n.t("尚未儲存，暫停切換草稿"));
        }));
    }
    private void fail(String message){
        app.loading=false;app.notice(message);app.unavailable();
    }
    private static boolean validName(String name){
        return name!=null && name.matches("study(-[a-f0-9]+)?\\.irsp");
    }
    private boolean room(long pixels){
        // Each resident session also holds its own full-resolution preview.
        // Keep two maximum-size previews or up to four smaller sessions.
        long available=2L*MemoryBudget.pixels();
        for(Document d:open)available-=(long)Bridge.info(d.doc,0)*Bridge.info(d.doc,1);
        if(open.size()<MAX_DOCUMENTS && pixels<=available)return true;
        app.notice(L10n.t("請先關閉一份文件，草稿會保留在本機"));
        return false;
    }
    private String label(File f){
        String value=prefs.getString("title."+f.getName(),"");
        if(!value.isEmpty())return value;
        String id=stem(f);
        return L10n.t("未命名")+(id.length()>6?" · "+id.substring(6,Math.min(12,id.length())).toUpperCase(Locale.ROOT):"");
    }
    private static String displayName(String text){
        int offset=Math.max(text.lastIndexOf('/'),text.lastIndexOf('\\'))+1;
        String clean=text.substring(offset).replaceAll("[\\p{Cc}\\p{Cf}]","").trim();
        return clean.codePointCount(0,clean.length())<=64?clean:clean.substring(0,clean.offsetByCodePoints(0,64));
    }
    private void setName(Document d,String name){
        if(name.isEmpty())return;
        d.title=name;
        // A display name is never a filesystem path.
        prefs.edit().putString("title."+d.file.getName(),name).apply();
        app.refreshDocumentBar();
    }
    private void install(long next,File local){
        install(next,local,false);
    }
    private void install(long next,File local,boolean recovery){
        if(next==0 || (!recovery && !MemoryBudget.fits(Bridge.info(next,0),Bridge.info(next,1),Bridge.info(next,2)))){
            if(next!=0)Bridge.drop(next);
            fail(L10n.t("無法開啟。請確認格式、單頁尺寸與圖層數符合限制。"));
            return;
        }
        if(!room((long)Bridge.info(next,0)*Bridge.info(next,1))){
            Bridge.drop(next);app.loading=false;app.unavailable();return;
        }
        if(active!=null && active.state()!=0){
            Bridge.drop(next);fail(L10n.t("未切換文件，原稿已保留"));return;
        }
        File f=local!=null?local:new File(app.getFilesDir(),"study-"+UUID.randomUUID().toString().replace("-","")+".irsp");
        Document d=new Document(next,f,label(f),local!=null);
        if(d.tracker==0){Bridge.drop(next);fail(L10n.t("無法建立草稿副本"));return;}
        open.add(d);
        activate(d,false);
        if(local==null)flush();
    }
    private void activate(Document d,boolean resumed){
        if(active==d)return;
        main.removeCallbacks(saveTask);
        if(active!=null){
            active.view=app.saveView();
            MemoryBudget.trim(active.doc,20);
        }
        active=d;
        draft=d.file;
        app.install(d.doc,true,resumed);
        if(d.view!=null)app.restoreView(d.view);
        if(d.state()==0)prefs.edit().putString("latest",draft.getName()).apply();
        schedule();
    }
    private void switchTo(Document d){
        if(d!=active && open.contains(d))afterSave(()->activate(d,true));
    }
    void cycle(int delta){
        if(!app.ready() || active==null)return;
        if(open.size()<2){documents();return;}
        switchTo(open.get(Math.floorMod(open.indexOf(active)+delta,open.size())));
    }
    void documents(){
        if(!app.ready() || active==null || requested!=0)return;
        String[] rows=new String[open.size()];
        for(int i=0;i<rows.length;i++){
            Document d=open.get(i);
            rows[i]=(d==active?"✓  ":"")+d.title+((d.state() & ~Recovery.BUSY)!=0?"  *":"")+
                "\n"+Bridge.info(d.doc,0)+" × "+Bridge.info(d.doc,1)+"  ·  "+Bridge.info(d.doc,2)+" "+L10n.t("層");
        }
        String heading=L10n.t("切換文件…")+"  "+rows.length+" / "+MAX_DOCUMENTS;
        AlertDialog.Builder dialog=new AlertDialog.Builder(app).setTitle(heading)
            .setItems(rows,(box,n)->switchTo(open.get(n)))
            .setNeutralButton(L10n.t("重新命名"),(box,n)->rename())
            .setPositiveButton(L10n.t("本機草稿"),(box,n)->browse());
        if(open.size()>1)dialog.setNegativeButton(L10n.t("關閉目前文件"),(box,n)->closeCurrent());
        dialog.show();
    }
    private void rename(){
        Document d=active;
        EditText input=new EditText(app);
        input.setSingleLine(true);input.setText(d.title);input.selectAll();
        input.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(64)});
        new AlertDialog.Builder(app).setTitle(L10n.t("重新命名")).setView(input)
            .setNegativeButton(L10n.t("取消"),null)
            .setPositiveButton(L10n.t("確定"),(dialog,i)->{
                String name=displayName(input.getText().toString());
                if(name.isEmpty()){app.notice(L10n.t("請輸入名稱"));return;}
                setName(d,name);
            }).show();
    }
    private void closeCurrent(){
        Document closing=active;
        if(open.size()<2 || closing==null)return;
        new AlertDialog.Builder(app).setTitle(closing.title)
            .setMessage(L10n.t("關閉後保留本機草稿，但不保留復原步驟。"))
            .setNegativeButton(L10n.t("取消"),null)
            .setPositiveButton(L10n.t("關閉目前文件"),(box,n)->afterSave(()->{
                if(closing!=active || open.size()<2)return;
                int index=open.indexOf(closing);
                open.remove(index);
                activate(open.get(Math.min(index,open.size()-1)),true);
                closing.release(true);
            })).show();
    }
    private void blank(int w,int h,int n){
        if(!room((long)w*h))return;
        long doc=Bridge.create(w,h,n);if(n>1 && doc!=0)Bridge.action(doc,4,1);
        install(doc,null);
    }
    void create(int w,int h,int n){
        if(!MemoryBudget.fits(w,h,n)){app.notice(L10n.t("請調整尺寸或圖層數"));return;}
        afterSave(()->blank(w,h,n));
    }
    void start(){
        IO.execute(()->main.post(()->{
            if(!app.alive())return;
            String name=prefs.getString("latest","study.irsp");
            if(!validName(name)){fail(L10n.t("找不到上一次的草稿"));return;}
            File f=new File(app.getFilesDir(),name);
            if(f.isFile() || sibling(f,".pending").isFile() || sibling(f,".bak").isFile())readLocal(f,false);
            else if(!prefs.contains("latest")){
                int size=MemoryBudget.mib()>=512?1800:1200;
                blank(size,size,1);
            }
            else fail(L10n.t("找不到上一次的草稿"));
        }));
    }

    void menu(){
        String title=Bridge.info(app.doc,0)+" × "+Bridge.info(app.doc,1)+"　·　"+
                (dirty()?L10n.t("儲存草稿中"):L10n.t("已存草稿"));
        new AlertDialog.Builder(app).setTitle(title).setItems(new String[]{
            L10n.t("新增畫布"),L10n.t("開啟檔案副本…"),L10n.t("本機草稿"),L10n.t("另存 IRSP 分層原稿"),L10n.t("匯出 PNG 白底圖片"),
            L10n.t("置入圖片為新圖層…"),L10n.t("載入筆刷組或單支筆刷…"),L10n.t("工作區自我檢查"),L10n.t("更多輸出格式…"),
            L10n.t("儲存歷史版本"),L10n.t("歷史版本…"),L10n.t("透過照片設定姿勢…"),L10n.t("切換文件…"),L10n.t("開始學習…")
        },(d,n)->{
            switch(n){
                case 0:create();break;
                case 1:choose(IMPORT);break;
                case 2:browse();break;
                case 3:choose(IRSP);break;
                case 4:choose(PNG);break;
                case 5:choose(PLACE);break;
                case 6:choose(BRUSH);break;
                case 7:
                    String result=WorkspaceCheck.run(app.getCacheDir());
                    if(app.alive())new AlertDialog.Builder(app).setTitle(L10n.t("工作區自我檢查"))
                        .setMessage(result).setPositiveButton(L10n.t("完成"),null).show();
                    break;
                case 8:
                    new AlertDialog.Builder(app).setTitle(L10n.t("另存交換副本"))
                        .setItems(new String[]{"PSD","PSB","CLIP",L10n.t("透明 PNG"),L10n.t("白底 JPEG"),
                            L10n.t("透明 WebP"),L10n.t("透明 TIFF"),"CMYK TIFF","CMYK JPEG"},(box,which)->{
                             if(which>=7)choose(which==7?CMYK_TIFF:CMYK_JPEG);
                             else extra(which<3?which+1:which+3);
                        }).show();
                    break;
                case 9:saveVersion();break;
                case 10:history();break;
                case 11:choose(PHOTO);break;
                case 12:documents();break;
                case 13:app.guide.show();break;
            }
        }).show();
    }
    void extra(int format){
        switch(format){
            case 0:choose(IMPORT);break;
            case 1:choose(PSD);break;
            case 2:choose(PSB);break;
            case 3:choose(CLIP);break;
            case 4:choose(PLACE);break;
            case 5:choose(BRUSH);break;
            case 6:choose(ALPHA_PNG);break;
            case 7:choose(JPEG);break;
            case 8:choose(WEBP);break;
            case 9:choose(TIFF);break;
            case 11:choose(PHOTO);break;
            case 12:history();break;
            case 13:saveVersion();break;
            case 14:choose(REFERENCE);break;
        }
    }
    void create(){
        LinearLayout box=app.panel();EditText[] fields=new EditText[3];
        String[] labels={L10n.t("寬度 px"),L10n.t("高度 px"),L10n.t("圖層數")};
        String[] values={"1024","768","6"};
        for(int i=0;i<3;i++){
            app.label(box,labels[i]);fields[i]=new EditText(app);
            fields[i].setInputType(android.text.InputType.TYPE_CLASS_NUMBER);
            fields[i].setText(values[i]);fields[i].setSelectAllOnFocus(true);box.addView(fields[i]);
        }
        if(MemoryBudget.fits(2480,3508,6)){
            Button a4=new Button(app);
            a4.setText("A4 · 300 dpi");
            a4.setAllCaps(false);
            a4.setOnClickListener(v->{fields[0].setText("2480");fields[1].setText("3508");});
            box.addView(a4);
        }
        app.label(box,L10n.t("每邊上限")+" "+MemoryBudget.side()+" px  ·  "+
            String.format(Locale.getDefault(),"%,d px²",MemoryBudget.pixels())+
            "\n"+L10n.t("圖層數")+" ≤ "+MemoryBudget.layers()+"  ·  "+
            L10n.t("記憶體預算")+" "+MemoryBudget.mib()+" MiB");
        AlertDialog dialog=app.dialog(L10n.t("新增畫布"),box).setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("建立"),null).create();
        dialog.show();
        dialog.getButton(DialogInterface.BUTTON_POSITIVE).setOnClickListener(v->{
            try{
                int w=Integer.parseInt(fields[0].getText().toString());
                int h=Integer.parseInt(fields[1].getText().toString());
                int n=Integer.parseInt(fields[2].getText().toString());
                if(MemoryBudget.fits(w,h,n)){
                    dialog.dismiss();create(w,h,n);return;
                }
            }catch(NumberFormatException ignored){}
            app.notice(L10n.t("請調整尺寸或圖層數"));
        });
    }
    void browse(){
        afterSave(()->{
            File[] files=app.getFilesDir().listFiles(f->primary(f)!=null && Files.isRegularFile(f.toPath(),LinkOption.NOFOLLOW_LINKS));
            if(files==null || files.length==0){app.notice(L10n.t("沒有本機草稿"));return;}
            Arrays.sort(files,(a,b)->Long.compare(b.lastModified(),a.lastModified()));
            String[] names=new String[files.length];
            DateFormat format=DateFormat.getDateTimeInstance(DateFormat.SHORT,DateFormat.MEDIUM);
            for(int i=0;i<files.length;i++){
                File f=files[i];
                names[i]=label(primary(f))+"  ·  "+(f.equals(draft)?L10n.t("目前"):slotLabel(f))+"  ·  "+
                    format.format(new Date(f.lastModified()))+"　"+((f.length()+1023)/1024)+" KB";
            }
            new AlertDialog.Builder(app).setTitle(L10n.t("本機草稿")).setItems(names,(d,n)->{
                File f=files[n];if(f.equals(draft))return;
                afterSave(()->readLocal(f,false));
            }).show();
        });
    }
    private File versionsDir(){
        return new File(app.getFilesDir(),"history");
    }
    private static String stem(File file){
        String name=file.getName();
        return name.substring(0,name.length()-5);
    }
    private static boolean versionEntry(File file,boolean autoOnly){
        String name=file.getName();
        return (!autoOnly || name.contains("--auto-")) &&
            name.matches("study(-[a-f0-9]+)?--(auto-)?[a-f0-9]{8}(-[a-f0-9]{4}){3}-[a-f0-9]{12}\\.irsp") &&
            Files.isRegularFile(file.toPath(),LinkOption.NOFOLLOW_LINKS) && file.length()>0;
    }
    private static boolean ensureHistory(File dir){
        return !Files.isSymbolicLink(dir.toPath()) && (dir.isDirectory() || dir.mkdir());
    }
    // Move the app-private, verified snapshot only after SAF finishes. Never
    // read or move the user's external copy and never rotate manual versions.
    private static boolean archiveExport(File dir,File verified,String owner){
        if(!ensureHistory(dir))return false;
        File dest=new File(dir,owner+"--auto-"+UUID.randomUUID()+".irsp");
        try{
            Files.move(verified.toPath(),dest.toPath());
        }catch(IOException|SecurityException error){return false;}
        File[] older=dir.listFiles(f->!f.equals(dest) && versionEntry(f,true));
        if(older!=null && older.length>=Recovery.keep()){
            Arrays.sort(older,(a,b)->Long.compare(b.lastModified(),a.lastModified()));
            for(int i=0;i<older.length;i++)
                if(!Recovery.archive(i+1,false,false))older[i].delete();
        }
        return true;
    }
    private void saveVersion(){
        if(!app.ready() || requested!=0 || draft==null)return;
        if(savingVersion){app.notice(L10n.t("正在儲存歷史版本"));return;}
        File dir=versionsDir();
        if(!ensureHistory(dir) || !Workspace.canWrite(app.doc,8)){
            app.notice(L10n.t("無法建立歷史版本，請另存 IRSP"));return;
        }
        File file=new File(dir,stem(draft)+"--"+UUID.randomUUID()+".irsp");
        long copy=Bridge.snapshot(app.doc);
        if(copy==0){app.notice(L10n.t("無法建立草稿副本"));return;}
        savingVersion=true;
        IO.execute(()->{
            boolean ok=Workspace.write(copy,file.getAbsolutePath(),8);
            main.post(()->{
                savingVersion=false;
                if(app.alive())app.notice(ok?L10n.t("已儲存歷史版本"):L10n.t("無法建立歷史版本，請另存 IRSP"));
            });
        });
    }
    // Explicit versions live independently of the rolling draft and its .bak.
    // Even if the last draft is unreadable, all versions remain accessible.
    void history(){
        afterSave(()->{
            File dir=versionsDir();
            File[] entries=Files.isSymbolicLink(dir.toPath())?null:dir.listFiles(f->versionEntry(f,false));
            if(entries==null || entries.length==0){app.notice(L10n.t("沒有歷史版本"));return;}
            Arrays.sort(entries,(a,b)->Long.compare(b.lastModified(),a.lastModified()));
            String[] names=new String[entries.length];
            DateFormat df=DateFormat.getDateTimeInstance(DateFormat.SHORT,DateFormat.MEDIUM);
            for(int i=0;i<entries.length;i++){
                File f=entries[i];
                String owner=f.getName().split("--",2)[0];
                String label=draft!=null && owner.equals(stem(draft))?L10n.t("目前"):label(new File(app.getFilesDir(),owner+".irsp"));
                String kind=f.getName().contains("--auto-")?L10n.t("自動"):L10n.t("手動");
                names[i]=kind+"  ·  "+label+"  ·  "+df.format(new Date(f.lastModified()))+"  ·  "+((f.length()+1023)/1024)+" KB";
            }
            new AlertDialog.Builder(app).setTitle(L10n.t("歷史版本…")).setItems(names,(d,n)->{
                new AlertDialog.Builder(app).setTitle(L10n.t("開啟副本"))
                    .setMessage(names[n]+"\n"+L10n.t("還原到新草稿，保留目前草稿與歷史版本。"))
                    .setNegativeButton(L10n.t("取消"),null)
                    .setPositiveButton(L10n.t("開啟副本"),(box,k)->afterSave(()->readLocal(entries[n],true))).show();
            }).setNeutralButton("ⓘ  "+L10n.t("歷史版本"),(d,n)->new AlertDialog.Builder(app)
                .setMessage(L10n.t("另存 IRSP 時會在本機保留最近 12 份自動版本。手動版本不會自動清除。開啟舊版時會建立副本。"))
                .setPositiveButton(L10n.t("完成"),null).show()).show();
        });
    }
    private static File sibling(File file,String suffix){
        return new File(file.getParentFile(),file.getName()+suffix);
    }
    private static File primary(File file){
        String name=file.getName();
        if(name.endsWith(".bak"))name=name.substring(0,name.length()-4);
        else if(name.endsWith(".pending"))name=name.substring(0,name.length()-8);
        return validName(name)?new File(file.getParentFile(),name):null;
    }
    private static String slotLabel(File file){
        if(file.getName().endsWith(".pending"))return L10n.t("中斷時的草稿");
        if(file.getName().endsWith(".bak"))return L10n.t("備份");
        return L10n.t("草稿");
    }
    // A complete .pending file may be newer than the last promoted slot.
    // Never guess from timestamps, and never save over either candidate.
    private void recoveryChoices(File file,boolean failed){
        app.loading=false;
        ArrayList<File> slots=new ArrayList<>();
        ArrayList<String> names=new ArrayList<>();
        DateFormat date=DateFormat.getDateTimeInstance(DateFormat.SHORT,DateFormat.MEDIUM);
        for(File candidate:new File[]{sibling(file,".pending"),file,sibling(file,".bak")}){
            if(failed && candidate.equals(file))continue;
            if(!Files.isRegularFile(candidate.toPath(),LinkOption.NOFOLLOW_LINKS))continue;
            slots.add(candidate);
            names.add(slotLabel(candidate)+"  ·  "+date.format(new Date(candidate.lastModified()))+
                "  ·  "+((candidate.length()+1023)/1024)+" KB");
        }
        if(slots.isEmpty()){fail(L10n.t("上次的草稿無法開啟，已保留原檔。"));return;}
        new AlertDialog.Builder(app).setTitle(L10n.t("選擇復原版本，開啟為新草稿"))
            .setItems(names.toArray(new String[0]),(dlg,index)->afterSave(()->loadLocal(slots.get(index),false,true)))
            .setOnCancelListener(dlg->app.unavailable())
            .setNegativeButton(L10n.t("取消"),(dlg,i)->app.unavailable()).show();
    }
    private void readLocal(File file,boolean version){
        for(Document d:open)if(d.file.equals(file)){switchTo(d);return;}
        if(!room(1))return;
        if(!version && file.equals(primary(file)) &&
            (sibling(file,".pending").exists() || !file.isFile())){
            recoveryChoices(file,false);return;
        }
        loadLocal(file,version,version || !file.equals(primary(file)));
    }
    private void loadLocal(File file,boolean version,boolean asCopy){
        app.loading=true;
        IO.execute(()->{
            long next=!Files.isRegularFile(file.toPath(),LinkOption.NOFOLLOW_LINKS)?0:
                version?Workspace.restore(file.getAbsolutePath()):Bridge.open(file.getAbsolutePath());
            main.post(()->{
                if(!app.alive()){if(next!=0)Bridge.drop(next);return;}
                if(next==0){
                    if(asCopy)fail(L10n.t("版本驗證失敗，未更動原稿"));
                    else recoveryChoices(file,true);
                    return;
                }
                install(next,asCopy?null:file,true);
            });
        });
    }
    private static String exportExtension(int action){
        switch(action){
            case PNG:case ALPHA_PNG:return ".png";
            case CMYK_JPEG:case JPEG:return ".jpg";
            case WEBP:return ".webp";
            case CMYK_TIFF:case TIFF:return ".tiff";
            case IRSP:return ".irsp";
            case PSD:return ".psd";
            case PSB:return ".psb";
            case CLIP:return ".clip";
            case EXPORT_BRUSH:return ".irbrush";
            case EXPORT_SET:return ".irbrushset";
            default:throw new IllegalArgumentException("Unsupported export");
        }
    }
    private static int format(int action){
        if(action==CMYK_TIFF||action==CMYK_JPEG)return action==CMYK_TIFF?9:10;
        if(action>=ALPHA_PNG && action<=TIFF)return action-ALPHA_PNG+4;
        return action>=PSD && action<=CLIP?action-PSD+1:0;
    }
    private void discardExport(){
        if(stagedExport!=null)stagedExport.delete();
        stagedExport=null;
    }
    void exportBrush(int kind){
        if(!app.ready() || requested!=0)return;
        boolean set=kind==-1;
        int action=set?EXPORT_SET:EXPORT_BRUSH;
        File cache=app.getCacheDir();
        if(cache==null){app.notice(L10n.t("無法使用暫存空間"));return;}
        File file=new File(cache,"share-"+UUID.randomUUID()+exportExtension(action));
        // The selected brush belongs to the live workspace. Only its serialized
        // copy can be passed to the background file queue.
        if(!Workspace.command(app.doc,set?1308:947,set?0:kind,file.getAbsolutePath()) ||
                !file.isFile() || file.length()==0 || file.length()>8L*MiB){
            file.delete();app.notice(L10n.t("無法匯出，請選擇內建或自製筆刷"));return;
        }
        stagedExport=file;
        picker(action,false);
    }
    void chooseModel(boolean replace,Runnable refresh){
        if(!app.ready() || requested!=0)return;
        replaceModel=replace;
        modelRefresh=refresh;
        picker(MODEL,true);
    }
    void choose(int action){
        if(!app.ready() || requested!=0)return;
        if(action==IMPORT && !room(1))return;
        if(action==IMPORT || action==BRUSH || action==PLACE || action==PHOTO || action==REFERENCE || profileAction(action)){
            if(action==PLACE && Bridge.info(app.doc,2)>=MemoryBudget.layers()){
                app.notice(L10n.t("已達圖層上限，請先騰出一層再置入圖片"));
                return;
            }
            picker(action,true);return;
        }
        if(format(action)!=0){
            if(!Workspace.canWrite(app.doc,format(action))){
                app.notice(L10n.t("這份畫布無法安全匯出此格式，請另存 IRSP"));return;
            }
            if(format(action)==9||format(action)==10){
                new AlertDialog.Builder(app).setTitle(action==CMYK_TIFF?"CMYK TIFF":"CMYK JPEG")
                    .setMessage(L10n.t("輸出目前頁的合併副本，透明區域將轉為白底。")+
                        (action==CMYK_JPEG?"\n"+L10n.t("JPEG 採有損壓縮，透明區域將轉為白色。"):""))
                    .setPositiveButton(L10n.t("另存副本"),(d,n)->prepareExport(action))
                    .setNegativeButton(L10n.t("取消"),null).show();return;
            }
            if(format(action)>=4 && action!=JPEG){
                prepareExport(action);return;
            }
            String name=exportExtension(action).substring(1).toUpperCase(Locale.ROOT);
            new AlertDialog.Builder(app).setTitle((L10n.t("另存") + " ")+name+(" " + L10n.t("副本")))
                .setMessage(action==JPEG?L10n.t("JPEG 採有損壓縮，透明區域將轉為白色。"):
                    L10n.t("不含明暗稿等輔助層及 3D 參照層。向量、文字、遮罩可能點陣化或合併，混合效果可能改變。請先另存 IRSP，再選擇新檔名，並用目標軟體核對。"))
                .setNegativeButton(L10n.t("取消"),null)
                .setPositiveButton(L10n.t("另存副本"),(d,n)->prepareExport(action)).show();
        }else if(action==PNG || action==IRSP)prepareExport(action);
    }
    private static String mime(int action,boolean input){
        switch(action){
            case PLACE:return "image/*";
            case PNG:case ALPHA_PNG:return "image/png";
            case CMYK_JPEG:case JPEG:return "image/jpeg";
            case WEBP:return "image/webp";
            case CMYK_TIFF:case TIFF:return "image/tiff";
            case PHOTO:case REFERENCE:return "image/*";
            default:return input?"*/*":"application/octet-stream";
        }
    }
    private void picker(int action,boolean input){
        Intent intent=new Intent(input?Intent.ACTION_OPEN_DOCUMENT:Intent.ACTION_CREATE_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType(mime(action,input));
        if(!input)intent.putExtra(Intent.EXTRA_TITLE,"Irism"+exportExtension(action));
        requested=action;
        try{app.startActivityForResult(intent,action);}
        catch(ActivityNotFoundException|SecurityException error){
            requested=0;modelRefresh=null;discardExport();app.notice(L10n.t("無法開啟系統檔案選擇器"));
        }
    }
    void result(int action,int result,Intent data){
        if(action!=requested || requested==0){
            if(result==Activity.RESULT_OK)app.notice(L10n.t("請在草稿載入後重新選檔"));
            return;
        }
        requested=0;
        Runnable refresh=modelRefresh;
        modelRefresh=null;
        if(result!=Activity.RESULT_OK || data==null || data.getData()==null){
            discardExport();return;
        }
        if(!app.ready()){discardExport();app.notice(L10n.t("請在草稿載入後重新選檔"));return;}
        Uri uri=data.getData();
        if(!ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())){
            discardExport();app.notice(L10n.t("請使用系統檔案選擇器"));return;
        }
        if(action==IMPORT)afterSave(()->load(uri,action,null));
        else if(action==BRUSH || action==PLACE || action==MODEL || action==PHOTO||action==REFERENCE||profileAction(action))load(uri,action,refresh);
        else if(stagedExport!=null){
            File file=stagedExport;stagedExport=null;
            for(Document d:open)if(uri.equals(d.source)){file.delete();app.notice(L10n.t("請另存到新檔，原稿未變更"));return;}
            copyExport(action,uri,file);
        }
    }

    // Only copy a whitelisted suffix onto a random file in the app's private cache.
    private String suffix(Uri uri,int action,int first,String[] display) throws IOException {
        if(profileAction(action))return ".icc";
        if(action==PHOTO||action==REFERENCE){
            switch(first){
                case 137:return ".png";
                case 255:return ".jpg";
                case 'R':return ".webp";
                case 'I':case 'M':return ".tiff";
                default:throw new IOException("Unsupported photo");
            }
        }
        String ext="";
        try(Cursor c=app.getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)){
            if(c!=null && c.moveToFirst() && !c.isNull(0)){
                String name=c.getString(0);
                if(action==IMPORT && name.length()<=512)display[0]=displayName(name);
                int dot=name.lastIndexOf('.');
                if(dot>=0 && name.length()-dot<=16)
                    ext=name.substring(dot).toLowerCase(Locale.ROOT);
            }
        }
        if(action==MODEL){
            if(ext.equals(".obj") || ext.equals(".glb"))return ext;
        }else if(action==BRUSH){
            switch(ext){
                case ".irbrush":case ".irbrushset":case ".abr":case ".sut":
                case ".brush":case ".brushset":case ".png":return ext;
            }
        }else{
            if(action==IMPORT)switch(ext){
                case ".psd":case ".psb":case ".procreate":case ".clip":return ext;
            }
            switch(first){
                case 137:return ".png";
                case 255:return ".jpg";
                case 'R':return ".webp";
                case 'I':return action==IMPORT && !ext.startsWith(".tif")?".irsp":".tiff";
                case 'M':return ".tiff";
            }
        }
        throw new IOException("Unsupported format");
    }
    void brushDrop(android.view.View view,AlertDialog sheet){fileDrop(view,sheet,BRUSH);}
    void imageDrop(android.view.View view){fileDrop(view,null,PLACE);}
    private void fileDrop(android.view.View view,AlertDialog sheet,int action){
        view.setOnDragListener((v,e)->{
            switch(e.getAction()){
            case android.view.DragEvent.ACTION_DRAG_STARTED:
                return app.ready() && requested==0 && e.getClipDescription()!=null &&
                        (action==BRUSH || e.getClipDescription().hasMimeType("image/*"));
            case android.view.DragEvent.ACTION_DROP:
                android.content.ClipData clip=e.getClipData();
                if(!app.ready() || requested!=0 || clip==null || clip.getItemCount()!=1)return false;
                Uri uri=clip.getItemAt(0).getUri();
                if(uri==null || !"content".equals(uri.getScheme()))return false;
                android.view.DragAndDropPermissions grant=app.requestDragAndDropPermissions(e);
                if(sheet!=null)sheet.dismiss();
                load(uri,action,null,grant);
                return true;
            default:return true;
            }
        });
    }
    private void load(Uri uri,int action,Runnable refresh){load(uri,action,refresh,null);}
    private void load(Uri uri,int action,Runnable refresh,android.view.DragAndDropPermissions grant){
        final int cap=profileAction(action)?16*MiB:action==BRUSH || action==MODEL?8*MiB:(action==PHOTO||action==REFERENCE)?32*MiB:MemoryBudget.inputBytes();
        final long document=app.doc;
        final boolean replace=replaceModel;
        app.loading=true;
        IO.execute(()->{
            File temp=null;
            String[] display={""};
            boolean brush=action==BRUSH;
            try(InputStream in=app.getContentResolver().openInputStream(uri)){
                if(in==null)throw new IOException();
                int first=in.read();
                if(first<0)throw new IOException();
                String ext=suffix(uri,action,first,display);
                temp=File.createTempFile("import-",ext,app.getCacheDir());
                int left=cap-1;
                byte[] bytes=new byte[65536];
                try(OutputStream out=new FileOutputStream(temp)){
                    out.write(first);int n;
                    while((n=in.read(bytes,0,Math.min(left+1,bytes.length)))!=-1){
                        if(n==0 || n>left)throw new IOException();
                        out.write(bytes,0,n);left-=n;
                    }
                }
            }catch(IOException|RuntimeException error){
                if(temp!=null)temp.delete();
                main.post(()->{if(app.alive())fail(brush?L10n.t("請選擇 8 MiB 內的筆刷或筆刷組"):
                    action==MODEL?L10n.t("請選擇 8 MiB 內的 OBJ 或 GLB"):
                    (action==PHOTO||action==REFERENCE)?L10n.t("請選擇 32 MiB 內的 PNG、JPEG、WebP 或 TIFF"):
                    L10n.t("無法讀取，請確認格式和檔案大小")+" ≤ "+(cap/MiB)+" MiB");});
                return;
            }finally{if(grant!=null)main.post(grant::release);}
            File imported=temp;
            if(action==REFERENCE){
                android.graphics.Bitmap decoded=null;
                try {
                    java.nio.ByteBuffer buffer=java.nio.ByteBuffer.allocateDirect(1440*1440*4);
                    int size=Workspace.photoDecode(imported.getAbsolutePath(),buffer);
                    int w=size>>>16,h=size&65535;
                    if(w>0 && h>0 && w<=1440 && h<=1440){
                        android.graphics.Bitmap bitmap=android.graphics.Bitmap.createBitmap(w,h,android.graphics.Bitmap.Config.ARGB_8888);
                        buffer.rewind();bitmap.copyPixelsFromBuffer(buffer);decoded=bitmap;
                    }
                }catch(RuntimeException|OutOfMemoryError failure){
                    // Keep the previous reference visible on failure.
                }finally{imported.delete();}
                final android.graphics.Bitmap image=decoded;
                main.post(()->{
                    if(!app.alive())return;
                    app.loading=false;
                    if(app.doc!=document)return;
                    if(image==null)app.notice(L10n.t("請選擇 32 MiB 內的 PNG、JPEG、WebP 或 TIFF"));
                    else app.drafting.reference(image);
                });
                return;
            }
            if(action==IMPORT){
                long next;
                try{next=Workspace.open(imported.getAbsolutePath());}
                finally{imported.delete();}
                main.post(()->{
                    if(!app.alive() || app.doc!=document){
                        if(next!=0)Bridge.drop(next);
                        return;
                    }
                    app.loading=false;
                    openCopy(uri,next,display[0]);
                });
                return;
            }
            main.post(()->{
                if(!app.alive()){imported.delete();return;}
                app.loading=false;
                if(app.doc!=document){imported.delete();return;}
                if(action==PHOTO){
                    PhotoPose.show(app,imported); // Owns the file until inference or cancellation.
                    return;
                }
                try{
                    String path=imported.getAbsolutePath();
                    if(profileAction(action)){
                        if(Workspace.command(document,action==PROOF_ICC?1655:1656,0,path))app.refreshWorkspace();
                        else app.notice(L10n.t("請確認 ICC 色彩模式與檔案大小。"));
                    }else if(brush)loadBrushes(path);
                    else if(action==PLACE)place(path);
                    else if(action==MODEL){
                        if(Workspace.info(document,700)!=0 && Workspace.command(document,850,replace?1:0,path)){
                            if(refresh!=null)refresh.run();
                        }else app.notice(L10n.t("無法載入模型，請確認格式與面數"));
                    }
                }finally{imported.delete();}
            });
        });
    }
    private void loadBrushes(String path){
        int previous=Workspace.info(app.doc,17);
        boolean loaded=Workspace.loadBrushes(app.doc,path);
        int status=Workspace.info(app.doc,421);
        if(!loaded){
            app.notice(status==3?L10n.t("筆刷資料超過上限，保留目前筆刷"):
                status==2?L10n.t("尚不支援此筆刷格式或內容，保留目前筆刷"):L10n.t("筆刷載入失敗，保留目前筆刷"));
            return;
        }
        app.loadedBrushes(previous);
        if(status==1){
            app.notice((L10n.t("筆刷轉換有差異") + " ")+Workspace.info(app.doc,422)+(" " + L10n.t("支，略過") + " ")+Workspace.info(app.doc,423)+(" " + L10n.t("支")));
        }
    }
    private void place(String path){
        if(Bridge.info(app.doc,2)<MemoryBudget.layers() && Workspace.place(app.doc,path))app.refreshWorkspace();
        else app.notice(L10n.t("請確認圖片尺寸、圖層數和鎖定狀態。"));
    }
    private void openCopy(Uri uri,long next,String display){
        if(next==0){
            fail(L10n.t("無法載入此副本。請檢查檔案格式、尺寸與圖層數，或先另存較小的單頁稿。"));
            return;
        }
        int flags=Workspace.info(next,19);
        install(next,null);
        if(app.doc!=next)return;
        active.source=uri;
        if(!display.isEmpty())setName(active,display);
        if(flags!=0){
            StringBuilder text=new StringBuilder(L10n.t("原始檔未變更。"));
            if((flags&4)!=0)text.append(("\n" + L10n.t("僅讀到縮圖，請勿用作交稿。")));
            else if((flags&2)!=0)text.append(("\n" + L10n.t("已讀取合成影像，無法分層編輯。")));
            if((flags&8)!=0)text.append(("\n" + L10n.t("部分特殊圖層、文字或蒙版可能失去原本的編輯方式。")));
            if((flags&16)!=0)text.append(("\n" + L10n.t("混色或色彩精度可能不同。")));
            if((flags&32)!=0)text.append(("\n" + L10n.t("部分頁面、圖層、通道或畫布外內容可能未保留。")));
            if((flags&62)==0)text.append(("\n" + L10n.t("部分功能可能有損轉換，請與原稿比對。")));
            new AlertDialog.Builder(app).setTitle(L10n.t("已開啟副本")).setMessage(text.toString())
                .setPositiveButton(L10n.t("確認"),null).show();
        }
    }

    // Encode a detached snapshot completely before the picker can create a
    // destination. Even a cancelled export never writes into the source URI.
    private void prepareExport(int action){
        if(!app.ready() || requested!=0)return;
        File cache=app.getCacheDir();
        if(cache==null){app.notice(L10n.t("無法使用暫存空間"));return;}
        int writer=action==IRSP && Workspace.canWrite(app.doc,8)?8:format(action);
        File file=new File(cache,(writer==8?"verified-":"share-")+UUID.randomUUID()+exportExtension(action));
        long copy=Bridge.snapshot(app.doc);
        if(copy==0){app.notice(L10n.t("無法建立匯出副本"));return;}
        app.loading=true;
        IO.execute(()->{
            // Both native writers consume the snapshot, including on error.
            boolean ok=writer==0?Bridge.write(copy,file.getAbsolutePath(),action==PNG):
                Workspace.write(copy,file.getAbsolutePath(),writer);
            main.post(()->{
                if(!app.alive()){file.delete();return;}
                app.loading=false;
                if(!ok || !file.isFile() || file.length()==0){
                    file.delete();app.notice(L10n.t("匯出失敗，請檢查儲存空間或另存 IRSP"));return;
                }
                stagedExport=file;
                picker(action,false);
            });
        });
    }
    private static boolean matchesExtension(int action,String name){
        String lower=name.toLowerCase(Locale.ROOT);
        return lower.endsWith(exportExtension(action)) || ((action==JPEG||action==CMYK_JPEG) && lower.endsWith(".jpeg")) ||
                ((action==TIFF||action==CMYK_TIFF) && lower.endsWith(".tif"));
    }
    private boolean emptyTarget(int action,Uri uri)throws IOException {
        ContentResolver resolver=app.getContentResolver();
        String[] columns={OpenableColumns.DISPLAY_NAME,OpenableColumns.SIZE};
        try(Cursor c=resolver.query(uri,columns,null,null,null)){
            if(c!=null && c.moveToFirst()){
                int name=c.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                int size=c.getColumnIndex(OpenableColumns.SIZE);
                if(name>=0 && !c.isNull(name) && !matchesExtension(action,c.getString(name)))return false;
                if(size>=0 && !c.isNull(size) && c.getLong(size)>=0)return c.getLong(size)==0;
            }
        }
        // A few providers report unknown metadata. Never truncate first to find out.
        try(ParcelFileDescriptor fd=resolver.openFileDescriptor(uri,"r")){
            return fd!=null && fd.getStatSize()==0;
        }
    }
    private void copyExport(int action,Uri uri,File file){
        String owner=stem(draft);
        IO.execute(()->{
            try {
                if(!emptyTarget(action,uri)){
                    main.post(()->app.notice((L10n.t("請另選空白新檔，保留") + " ")+exportExtension(action)+(" " + L10n.t("副檔名。"))));
                    return;
                }
                // "w" may truncate before the first write. Recheck the actual
                // non-truncating handle to catch stale metadata and picker races.
                try(InputStream in=new FileInputStream(file);
                    ParcelFileDescriptor fd=app.getContentResolver().openFileDescriptor(uri,"rw")){
                    if(fd==null || fd.getStatSize()!=0){
                        main.post(()->app.notice(L10n.t("請選擇能確認為空白的新檔案")));
                        return;
                    }
                    try(FileOutputStream out=new ParcelFileDescriptor.AutoCloseOutputStream(fd)){
                        byte[] buf=new byte[65536];int n;
                        while((n=in.read(buf))!=-1)out.write(buf,0,n);
                        out.flush();
                        out.getFD().sync();
                        if(fd.getStatSize()!=file.length())throw new IOException("Short write");
                    }
                }
                if(action==IRSP && (!file.getName().startsWith("verified-") || !archiveExport(versionsDir(),file,owner))){
                    main.post(()->app.notice(L10n.t("已另存 IRSP，但未能建立歷史版本")));
                }else main.post(()->app.notice((L10n.t("已匯出") + " ")+exportExtension(action).substring(1).toUpperCase(Locale.ROOT)+(" " + L10n.t("副本"))));
            } catch(IOException|RuntimeException error){
                main.post(()->app.notice(L10n.t("寫入失敗，目的檔可能不完整。請保留原稿並另存新檔。")));
            } finally {file.delete();}
        });
    }
}
