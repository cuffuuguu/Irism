package studio.irism.experimental;

import android.app.AlertDialog;
import android.graphics.*;
import android.view.*;
import android.widget.*;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import org.json.JSONArray;
import org.json.JSONException;

/** Native controls for document edits and independent colour studies. */
final class Artist {
    private final Studio app;
    private final StudioFiles files;
    Artist(Studio host,StudioFiles store){app=host;files=store;}
    private int info(int field){return Workspace.info(app.doc,field);}
    private boolean apply(int op,int arg,String text){
        if(!app.ready())return false;
        if(!Workspace.command(app.doc,op,arg,text)){app.notice(L10n.t("目前無法執行此操作"));return false;}
        if(op<2110||op>=2130)app.refreshWorkspace();else app.refresh();
        return true;
    }
    private boolean apply(int op,int arg){return apply(op,arg,"");}
    private JSONArray data(int kind){
        try{return new JSONArray(Workspace.artist(app.doc,kind));}
        catch(JSONException invalid){return new JSONArray();}
    }
    private void confirm(String title,Runnable run){
        new AlertDialog.Builder(app).setMessage(title+"？").setNegativeButton(L10n.t("取消"),null)
            .setPositiveButton(L10n.t("確認"),(d,k)->run.run()).show();
    }
    interface TextAction{boolean submit(String input);}
    static void named(Studio app,String title,String initial,TextAction action){
        EditText name=new EditText(app);
        name.setSingleLine();name.setText(initial);name.setSelectAllOnFocus(true);
        name.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(48)});
        AlertDialog d=new AlertDialog.Builder(app).setTitle(title).setView(name)
            .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("確認"),null).show();
        d.getButton(-1).setOnClickListener(v->{
            String text=name.getText().toString().trim();
            if(text.isEmpty()){name.setError(title);return;}
            if(action.submit(text))d.dismiss();
        });
    }
    void glaze(){
        if(info(2100)==0 && !apply(2100,0,L10n.t("藏色圖層")))return;
        LinearLayout box=app.panel();AlertDialog[] dialog={null};
        Button source=app.button(box,"",()->{});
        Runnable update=()->{
            int row=info(2101)-1;
            source.setText(L10n.t("來源圖層")+" · "+(row<0?"—":Workspace.layerName(app.doc,row))+" ▾");
        };
        update.run();
        source.setOnClickListener(v->{
            String[] list=new String[Bridge.info(app.doc,2)];
            for(int i=0;i<list.length;i++)list[i]=(i+1)+" · "+Workspace.layerName(app.doc,i);
            new AlertDialog.Builder(app).setTitle(L10n.t("來源圖層"))
                .setSingleChoiceItems(list,info(2101)-1,(d,i)->{if(apply(2102,i)){d.dismiss();update.run();}}).show();
        });
        String[] labels={L10n.t("色相偏移"),L10n.t("彩度"),L10n.t("冷暖"),L10n.t("不透明度")};
        for(int i=0;i<4;i++){
            int at=i,max=i==0?180:100;
            app.range(box,labels[i],i==3?0:-max,max,info(2102+i),i==0?"°":"%",n->{
                int[] values={info(2102),info(2103),info(2104),info(2105)};values[at]=n;
                apply(2103,0,values[0]+" "+values[1]+" "+values[2]+" "+values[3]);
            });
        }
        app.button(box,L10n.t("轉為點陣圖層"),()->new AlertDialog.Builder(app)
            .setMessage(L10n.t("改為一般圖層後將無法繼續調整藏色。"))
            .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("點陣化"),(d,k)->{
                if(apply(2101,0))dialog[0].dismiss();
            }).show());
        dialog[0]=app.dialog(L10n.t("藏色圖層"),box).setPositiveButton(L10n.t("完成"),null)
            .setNeutralButton(L10n.t("重設"),(d,k)->{if(apply(2104,0))glaze();}).show();
    }
    void grid(boolean near,Runnable refresh){
        LinearLayout box=app.panel();
        Button[] cells=new Button[81],corners=new Button[4];
        Runnable paint=()->{
            for(int i=0;i<81;i++){
                int rgb=info((near?2300:2200)+i);
                Studio.swatch(cells[i],rgb);
                cells[i].setContentDescription(String.format(java.util.Locale.ROOT,"#%06X",rgb));
            }
            if(!near)for(int i=0;i<4;i++)Studio.swatch(corners[i],info(2110+i));
        };
        if(near){
            app.options(box,new String[]{"H / V","H / S","S / V"},info(2114),n->{if(apply(2114,n))paint.run();});
            app.options(box,new String[]{L10n.t("小"),L10n.t("中"),L10n.t("大")},info(2115),
                n->{if(apply(2115,n))paint.run();});
        }else{
            app.label(box,L10n.t("點選角落，套用目前顏色"));
            LinearLayout line=new LinearLayout(app);box.addView(line,-1,app.dp(40));
            for(int i=0;i<4;i++){
                int k=i;corners[i]=app.button(line,new String[]{"↖","↗","↙","↘"}[i],()->{
                    if(apply(2110+k,Bridge.color(app.doc,1)))paint.run();
                });
                corners[i].setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
            }
        }
        int side=Math.max(20,Math.min(42,(app.getResources().getConfiguration().screenWidthDp-100)/9));
        for(int y=0;y<9;y++){
            LinearLayout line=new LinearLayout(app);box.addView(line,-1,app.dp(side));
            for(int x=0;x<9;x++){
                int i=y*9+x;
                cells[i]=app.button(line,"",()->{
                    if(Bridge.pick(app.doc,0,info((near?2300:2200)+i))){
                        app.inks().transparent=false;app.refresh();refresh.run();paint.run();
                    }
                });
                cells[i].setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
            }
        }
        paint.run();
        app.dialog(near?L10n.t("近似色"):L10n.t("中間色"),box).setPositiveButton(L10n.t("完成"),null).show();
    }
    void mix(Runnable refresh){
        LinearLayout box=app.panel();Pad pad=new Pad(refresh);
        app.options(box,new String[]{L10n.t("繪製"),L10n.t("混色"),L10n.t("滴管")},info(2123),n->apply(2123,n));
        int side=app.dp(Math.min(384,Math.max(144,app.getResources().getConfiguration().screenWidthDp-100)));
        LinearLayout.LayoutParams size=new LinearLayout.LayoutParams(side,side);
        size.gravity=Gravity.CENTER_HORIZONTAL;box.addView(pad,size);
        LinearLayout history=app.bar(box);
        app.button(history,L10n.t("復原"),()->{if(apply(2121,0))pad.drawPad();});
        app.button(history,L10n.t("重做"),()->{if(apply(2122,0))pad.drawPad();});
        app.button(history,L10n.t("清空"),()->confirm(L10n.t("清空"),()->{if(apply(2120,0))pad.drawPad();}));
        app.range(box,L10n.t("筆徑"),4,128,info(2124)," px",n->apply(2124,n));
        app.dialog(L10n.t("色彩混合"),box).setPositiveButton(L10n.t("完成"),null)
            .setOnDismissListener(d->pad.cancel()).show();
    }
    private final class Pad extends View{
        final long doc;
        final ByteBuffer data=ByteBuffer.allocateDirect(384*384*4);
        final Bitmap image=Bitmap.createBitmap(384,384,Bitmap.Config.ARGB_8888);
        final Paint paint=new Paint(Paint.FILTER_BITMAP_FLAG);
        final Runnable refresh;
        int pointer=-1;
        Pad(Runnable refresh){super(app);this.refresh=refresh;doc=app.doc;drawPad();setBackground(Palette.checker(app));}
        void drawPad(){
            if(doc!=app.doc||doc==0)return;
            data.clear();if(!Workspace.mixRgba(doc,data))return;
            data.rewind();image.copyPixelsFromBuffer(data);invalidate();
        }
        @Override protected void onDraw(Canvas c){c.drawBitmap(image,null,new Rect(0,0,getWidth(),getHeight()),paint);}
        void cancel(){
            if(pointer!=-1&&app.doc==doc)Workspace.gesture(doc,31,3,0,0);
            pointer=-1;if(getParent()!=null)getParent().requestDisallowInterceptTouchEvent(false);
        }
        @Override public boolean onTouchEvent(MotionEvent e){
            int a=e.getActionMasked();
            if(doc!=app.doc||a==MotionEvent.ACTION_CANCEL||e.getPointerCount()>1){cancel();drawPad();return true;}
            if(a==MotionEvent.ACTION_DOWN){
                getParent().requestDisallowInterceptTouchEvent(true);pointer=e.getPointerId(0);
            }
            if(pointer<0)return true;
            float x=Math.max(0,Math.min(383,e.getX()*384/getWidth()));
            float y=Math.max(0,Math.min(383,e.getY()*384/getHeight()));
            int phase=a==MotionEvent.ACTION_DOWN?0:a==MotionEvent.ACTION_UP?2:1;
            if(!Workspace.gesture(doc,31,phase,x,y))cancel();
            else if(phase==2){
                pointer=-1;getParent().requestDisallowInterceptTouchEvent(false);
                if(info(2123)==2){app.inks().transparent=false;app.refresh();refresh.run();}
            }
            drawPad();return true;
        }
    }
    void resources(){
        LinearLayout box=app.panel();
        app.label(box,L10n.t("記憶體預算")+"   "+MemoryBudget.mib()+" MiB");
        app.label(box,L10n.t("使用量")+"   ≈ "+info(2151)+" MiB");
        app.label(box,L10n.t("每邊上限")+"   "+MemoryBudget.side()+" px   ·   "+L10n.t("圖層數")+" ≤ "+MemoryBudget.layers());
        AlertDialog[] menu={null};
        app.button(box,L10n.t("釋放快取"),()->{
            app.board.trimScratch();files.trim(40);apply(2152,0);menu[0].dismiss();resources();
        });
        app.label(box,L10n.t("參考庫")+"   "+Workspace.artist(app.doc,4));
        String catalog=app.getSharedPreferences("drawing",0).getString("atlas.catalog","");
        if(info(2160)!=0)app.button(box,L10n.t("卸載"),()->{
            if(apply(2160,1)){menu[0].dismiss();resources();}
        });
        else if(ExternalTools.localCopy(app,catalog))app.button(box,L10n.t("載入…"),()->{
            if(apply(2160,0,catalog)){menu[0].dismiss();resources();}
        });
        if(ExternalTools.localCopy(app,catalog)){
            app.button(box,L10n.t("移除本機副本"),()->new AlertDialog.Builder(app)
                .setMessage(L10n.t("移除本機參考庫副本？原始資料夾不會變更。"))
                .setNegativeButton(L10n.t("取消"),null)
                .setPositiveButton(L10n.t("移除"),(d,k)->{
                    if(!ExternalTools.removeCopy(app,catalog))app.notice(L10n.t("請確認檔案與資料夾"));
                    menu[0].dismiss();resources();
                }).show());
        }else{
            app.button(box,L10n.t("匯入五個分卷…"),()->{menu[0].dismiss();files.volumes();});
            app.button(box,L10n.t("資料夾")+"…",()->{menu[0].dismiss();files.catalog();});
        }
        menu[0]=app.dialog(L10n.t("參考庫與記憶體"),box).setPositiveButton(L10n.t("完成"),null).show();
    }
    void comps(){list(false);}
    void macros(){list(true);}
    private void list(boolean macro){
        JSONArray entries=data(macro?1:0);
        LinearLayout box=app.panel();AlertDialog[] menu={null};
        Runnable refresh=()->{menu[0].dismiss();list(macro);};
        String title=macro?L10n.t("自動動作"):L10n.t("圖層構圖");
        if(macro&&info(2140)!=0){
            app.label(box,L10n.t("步驟")+" "+info(2141)+" · "+L10n.t("略過")+" "+info(2145));
            app.button(box,L10n.t("停止並儲存"),()->named(app,title,title+" "+(entries.length()+1),
                name->{if(!apply(2141,0,name))return false;refresh.run();return true;}));
            app.button(box,L10n.t("取消錄製"),()->{if(apply(2142,0))refresh.run();});
        }else{
            app.button(box,macro?L10n.t("開始錄製"):L10n.t("儲存圖層構圖"),()->{
                if(macro){if(apply(2140,0))menu[0].dismiss();}
                else named(app,title,title+" "+(entries.length()+1),
                    name->{if(!apply(2130,0,name))return false;refresh.run();return true;});
            });
        }
        ArrayList<CheckBox> selected=new ArrayList<>();
        for(int i=0;i<entries.length();i++){
            int k=i;String name=entries.optString(k);
            LinearLayout row=new LinearLayout(app);row.setGravity(Gravity.CENTER_VERTICAL);box.addView(row,-1,-2);
            if(!macro){
                CheckBox mark=new CheckBox(app);mark.setContentDescription(name);mark.setChecked(true);
                row.addView(mark);selected.add(mark);
            }
            Button play=app.button(row,macro?"▶ "+name:name,()->{
                if(apply(macro?2143:2131,k))menu[0].dismiss();
            });
            play.setEnabled(!macro||info(2140)==0);play.setLayoutParams(new LinearLayout.LayoutParams(0,app.dp(48),1));
            play.setSingleLine();play.setEllipsize(android.text.TextUtils.TruncateAt.END);
            if(!macro)app.button(row,"✎",()->named(app,L10n.t("重新命名"),name,n->{
                if(!apply(2133,k,n))return false;refresh.run();return true;
            })).setContentDescription(L10n.t("重新命名"));
            app.button(row,"×",()->confirm(L10n.t("刪除")+" "+name,()->{
                if(apply(macro?2144:2132,k))refresh.run();
            })).setContentDescription(L10n.t("刪除"));
        }
        if(!selected.isEmpty())app.button(box,L10n.t("批次匯出")+" · PNG / ZIP",()->{
            StringBuilder indices=new StringBuilder();
            for(int i=0;i<selected.size();i++)if(selected.get(i).isChecked()){
                if(indices.length()>0)indices.append(',');indices.append(i);
            }
            if(indices.length()==0){app.notice(L10n.t("請先選擇圖層構圖"));return;}
            menu[0].dismiss();files.exportComps(indices.toString());
        });
        menu[0]=app.dialog(title,box).setPositiveButton(L10n.t("完成"),null).show();
    }
}
