package studio.irism.experimental;

import android.app.AlertDialog;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.widget.*;
import java.io.File;

// All native commands share the UI thread with live strokes. Save only after
// controls settle. Flush before dropping a session or sending it to background.
final class StudioPens {
    private final Studio app;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final Runnable saveTask=this::flush;
    private final File directory;
    private boolean pending;
    private final java.util.HashSet<Long> unsaved=new java.util.HashSet<>();

    StudioPens(Studio app){
        this.app=app;
        directory=new File(app.getFilesDir(),"palette");
    }
    void load(boolean resumed){
        pending=false;
        main.removeCallbacks(saveTask);
        // A retained page can predate another document's palette changes.
        // Refresh its revision before editing. Never replace a failed write.
        if(!resumed)unsaved.remove(app.doc);
        else if(unsaved.contains(app.doc)){
            pending=true;
            app.notice(L10n.t("筆刷設定尚未儲存"));return;
        }
        if(!directory.isDirectory() && !directory.mkdir()){
            app.notice(L10n.t("無法使用本機筆刷庫"));return;
        }
        String[] files=directory.list();
        if(files!=null && files.length>0 &&
            !Workspace.command(app.doc,1310,0,directory.getAbsolutePath()))
            app.notice(L10n.t("無法載入本機筆刷庫"));
    }
    void schedule(){
        pending=true;
        main.removeCallbacks(saveTask);
        main.postDelayed(saveTask,700);
    }
    void flush(){
        main.removeCallbacks(saveTask);
        if(app.doc==0 || !pending)return;
        if(app.board!=null && app.board.busy()){schedule();return;}
        if(Workspace.command(app.doc,1311,0,directory.getAbsolutePath())){
            unsaved.remove(app.doc);
            pending=false;
        }else {
            unsaved.add(app.doc);
            app.notice(L10n.t("筆刷設定尚未儲存"));
        }
    }
    private int info(int id){return Workspace.info(app.doc,id);}

    void resets(){
        if(!app.ready())return;
        String[] labels={L10n.t("重設目前筆刷"),L10n.t("還原所有內建筆刷"),L10n.t("移除所有匯入筆刷"),L10n.t("筆刷庫恢復原廠設定"),L10n.t("復原上次筆刷庫變更")};
        new AlertDialog.Builder(app).setTitle(L10n.t("重設與復原")).setItems(labels,(menu,i)->{
            String note=i==4?L10n.t("交換目前筆刷庫與上次備份。"):L10n.t("會先備份筆刷庫和收藏，僅保留上一份。");
            if(i==3)note=L10n.t("將移除自製、匯入筆刷及所有筆刷收藏。")+"\n"+note;
            new AlertDialog.Builder(app).setTitle(labels[i]).setMessage(note)
                .setNegativeButton(L10n.t("取消"),null)
                .setPositiveButton(L10n.t("套用"),(confirm,button)->{
                    if(!app.ready())return;
                    flush();
                    if(pending)return;
                    int packed=app.tip|(app.size<<8)|(app.opacity<<20)|(app.curve<<28);
                    int shelf=info(1300);
                    if(!Workspace.command(app.doc,1312+i,packed,directory.getAbsolutePath())){
                        app.notice(L10n.t(i==4?"沒有可復原的備份，或筆刷庫已變更。":i==2?"沒有可移除的匯入筆刷。":"無法套用筆刷設定"));
                        return;
                    }
                    int state=info(1317);
                    Workspace.action(app.doc,1300,shelf);
                    app.applyEditedBrush(state&255,Math.min(512,(state>>>8)&4095),(state>>>20)&255,(state>>>28)&3);
                    app.brushLibraryChanged();
                }).show();
        }).setNegativeButton(L10n.t("取消"),null).show();
    }
    void show(){
        if(!app.ready())return;
        LinearLayout box=app.panel();
        int count=Math.min(16,info(1301));
        AlertDialog sheet=app.dialog(L10n.t("常用筆刷"),box)
            .setPositiveButton(L10n.t("完成"),null).create();
        LinearLayout shelves=app.bar(box);
        for(int i=0;i<8;i++){
            final int shelf=i;
            Button tab=app.button(shelves,""+(i+1),()->{
                if(info(1300)==shelf || !Workspace.action(app.doc,1300,shelf))return;
                sheet.dismiss();schedule();show();
            });
            tab.setContentDescription(L10n.t("常用筆刷")+" "+(i+1));
            Studio.highlight(tab,i==info(1300));
        }
        LinearLayout top=app.bar(box);
        app.button(top,L10n.t("收藏目前筆刷"),()->{
            if(!Workspace.command(app.doc,1301,app.tip,app.size+" "+app.opacity)){
                app.notice(L10n.t("無法加入收藏"));return;
            }
            sheet.dismiss();schedule();show();
        }).setEnabled(count<16);
        app.button(top,L10n.t("匯出筆刷組"),()->{
            sheet.dismiss();app.exportBrush(-1);
        }).setEnabled(count>0);
        LinearLayout actions=app.bar(box);
        app.button(actions,L10n.t("筆刷編輯器"),()->{sheet.dismiss();BrushEditor.show(app);});
        app.button(actions,L10n.t("重設與復原"),()->{sheet.dismiss();resets();});

        for(int i=0;i<count;i++){
            final int row=i;
            int tip=info(1320+i);
            int size=info(1340+i),opacity=info(1360+i);
            String title=app.brushName(tip)+"   "+size+" px　"+Math.round(opacity/2.55f)+"%";
            Button b=app.button(box,title,()->{
                if(Workspace.action(app.doc,1302,row)){
                    sheet.dismiss();
                    app.applyEditedBrush(tip,size,opacity,app.curve);
                }else app.notice(L10n.t("這支筆刷無法使用"));
            });
            b.getLayoutParams().width=-1;
            b.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
            b.setSingleLine(true);b.setEllipsize(android.text.TextUtils.TruncateAt.END);
            LinearLayout controls=app.bar(box);
            int[] ids={1304,1305,1303};
            String[] names={L10n.t("上移"),L10n.t("下移"),L10n.t("移除收藏")};
            for(int j=0;j<3;j++){
                final int id=ids[j];
                Runnable change=()->{
                    if(!app.ready() || !Workspace.action(app.doc,id,row))return;
                    sheet.dismiss();schedule();show();
                };
                app.button(controls,names[j],()->{
                    if(id==1303)new AlertDialog.Builder(app).setTitle(L10n.t("移除收藏"))
                        .setMessage(title).setPositiveButton(L10n.t("移除"),(d,n)->change.run())
                        .setNegativeButton(L10n.t("取消"),null).show();
                    else change.run();
                }).setEnabled(j==0?i>0:j==1?i+1<count:true);
            }
        }
        sheet.show();
    }
}
