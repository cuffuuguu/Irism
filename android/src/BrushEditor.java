package studio.irism.experimental;

import android.app.AlertDialog;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.text.InputFilter;
import android.text.InputType;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.EditText;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;
import java.math.BigDecimal;
import java.nio.ByteBuffer;
import java.util.LinkedHashMap;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Brush overrides and native pressure sample, scoped to one document. */
final class BrushEditor {
    private static final int BACK=0xff1d2127, SURFACE=0xff2b3139, EDGE=0xff39434e;
    private static final int MINT=Studio.MINT, INK=Studio.TEXT, MUTED=Studio.DIM;
    private static final int SIZE=-1, ALPHA=-2, CURVE=-3;
    private static final int PW=224, PH=48;
    private static final int PRESETS=8;
    private final String[] pages=new String[PRESETS+1];
    private final LinkedHashMap<Integer,Parameter> parameters=new LinkedHashMap<>();
    private static final class Parameter {
        final int op,page,min,max,step,offset,scale,reset,defaultInfo;
        final String title,group,unit,requires;
        final String[] options;
        Parameter(JSONObject row)throws JSONException{
            op=row.getInt("op");page=row.getInt("page");
            min=row.getInt("min");max=row.getInt("max");step=row.getInt("step");
            offset=row.getInt("offset");scale=row.getInt("scale");
            reset=row.getInt("reset");defaultInfo=row.getInt("defaultInfo");
            title=row.getString("title");group=row.getString("group");
            unit=row.getString("unit");requires=row.getString("requires");
            String kind=row.getString("kind");
            JSONArray labels=row.getJSONArray("options");
            if(op<=0 || page<0 || page>=PRESETS || min<0 || max<min || max>1000000
                    || step<1 || (max-min)%step!=0 || reset>=0 || title.isEmpty() || group.isEmpty()
                    || (scale!=1 && scale!=10 && scale!=100) || labels.length()>256
                    || !("range".equals(kind) || "toggle".equals(kind) || "choice".equals(kind))
                    || ("range".equals(kind)?labels.length()!=0:labels.length()!=(max-min)/step+1))
                throw new JSONException("Invalid parameter");
            options=new String[labels.length()];
            for(int i=0;i<options.length;i++)options[i]=labels.getString(i);
        }
    }
    private boolean loadParameters(){
        try{
            String text=Workspace.brushSchema();
            if(text==null || text.isEmpty() || text.length()>262144)return false;
            JSONArray list=new JSONArray(text);
            for(int i=0;i<list.length();i++){
                Parameter p=new Parameter(list.getJSONObject(i));
                if(parameters.put(p.op,p)!=null)return false;
                pages[p.page]=p.group;
            }
        }catch(JSONException|IllegalStateException invalid){return false;}
        pages[PRESETS]=L10n.t("預設");
        for(String name:pages)if(name==null)return false;
        return true;
    }
    private boolean available(Parameter p){
        switch(p.requires){
            case "any":return true;
            case "paint":return tip<2 || tip>=10;
            case "material":return (capabilities(tip)&1)!=0;
            case "dual":return (capabilities(tip)&8)!=0;
            case "grain":return (capabilities(tip)&16)!=0;
            case "ribbon":return (capabilities(tip)&32)!=0;
            default:return false;
        }
    }
    private final Studio app;
    private final long doc;
    private final Button[] tabs=new Button[pages.length];
    private final ByteBuffer pixels=ByteBuffer.allocateDirect(PW*PH*4);
    private final Bitmap sample=Bitmap.createBitmap(PW,PH,Bitmap.Config.ARGB_8888);
    private final Runnable update=this::drawSample;
    private android.app.Dialog dialog;
    private LinearLayout controls;
    private ScrollView scroll;
    private HorizontalScrollView nav;
    private Button name;
    private ImageView preview;
    private TextView unavailable;
    private int page,tip,size,opacity,curve;

    static void show(Studio app){
        if(app.ready())new BrushEditor(app).open();
    }
    private BrushEditor(Studio app){
        this.app=app; doc=app.doc;
        tip=app.tip; size=app.size; opacity=app.opacity; curve=app.curve;
    }
    private boolean live(){return app.ready() && app.doc==doc;}
    private int dp(int n){return app.dp(n);}
    private int info(int id){return Workspace.info(doc,id);}
    private LinearLayout stack(boolean vertical){
        LinearLayout v=new LinearLayout(app);
        v.setOrientation(vertical?LinearLayout.VERTICAL:LinearLayout.HORIZONTAL);
        v.setGravity(Gravity.CENTER_VERTICAL);
        return v;
    }
    private LinearLayout row(LinearLayout parent){
        LinearLayout r=stack(false);
        parent.addView(r,-1,-2);
        return r;
    }
    private TextView label(String text){
        TextView t=new TextView(app);
        t.setTextColor(INK);
        t.setTextSize(14);
        t.setText(text);
        t.setPadding(dp(6),dp(6),dp(4),dp(6));
        return t;
    }
    private void heading(String text){
        TextView t=label(text);
        t.setTextColor(MUTED);
        t.setTextSize(13);
        t.setPadding(dp(6),dp(12),dp(4),dp(4));
        controls.addView(t);
    }
    private void tint(Button b,boolean selected){
        GradientDrawable bg=new GradientDrawable();
        bg.setColor(selected?MINT:SURFACE);
        bg.setCornerRadius(dp(6));
        b.setBackground(bg);
        b.setTextColor(selected?BACK:INK);
        b.setSelected(selected);
    }
    private Button key(String text,Runnable run){
        Button b=new Button(app);
        b.setAllCaps(false);
        b.setText(text);
        b.setTextSize(14);
        b.setMinimumHeight(dp(44));b.setMinHeight(dp(44));
        b.setMinimumWidth(0);b.setMinWidth(0);
        b.setPadding(dp(8),dp(4),dp(8),dp(4));
        b.setOnClickListener(v->{if(live())run.run();});
        tint(b,false);
        return b;
    }
    private void add(LinearLayout parent,View v,boolean fill){
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(fill?0:-2,-2,fill?1:0);
        lp.setMargins(dp(2),dp(2),dp(2),dp(2));
        parent.addView(v,lp);
    }
    private static void disableTree(View v){
        v.setEnabled(false);
        if(v instanceof ViewGroup){
            ViewGroup parent=(ViewGroup)v;
            for(int i=0;i<parent.getChildCount();i++)disableTree(parent.getChildAt(i));
        }
    }
    private void open(){
        if(!loadParameters()){app.notice(L10n.t("無法使用此設定"));return;}
        LinearLayout panel=stack(true);
        panel.setBackgroundColor(BACK);
        panel.setPadding(dp(8),dp(8),dp(8),dp(8));
        LinearLayout header=row(panel);
        name=key("",()->pick(0));
        name.setSingleLine(true);
        name.setEllipsize(TextUtils.TruncateAt.END);
        name.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
        name.setTypeface(Typeface.DEFAULT_BOLD);
        add(header,name,true);
        add(header,key(L10n.t("重設"),this::reset),false);
        Button done=key(L10n.t("完成"),()->dialog.dismiss());
        tint(done,true);
        add(header,done,false);

        nav=new HorizontalScrollView(app);
        nav.setHorizontalScrollBarEnabled(false);
        nav.setHorizontalFadingEdgeEnabled(true);
        nav.setFadingEdgeLength(dp(12));
        LinearLayout bar=stack(false);
        for(int i=0;i<pages.length;i++){
            final int k=i;
            tabs[i]=key(pages[i],()->select(k));
            tabs[i].setMinimumWidth(dp(54));
            add(bar,tabs[i],false);
        }
        nav.addView(bar);
        panel.addView(nav,-1,-2);

        LinearLayout form=stack(true);
        panel.addView(form,new LinearLayout.LayoutParams(-1,0,1));
        LinearLayout proof=stack(true);
        proof.setGravity(Gravity.TOP);
        proof.setPadding(dp(6),dp(6),dp(6),dp(6));
        preview=new ImageView(app);
        preview.setContentDescription(L10n.t("筆跡預覽"));
        preview.setScaleType(ImageView.ScaleType.FIT_CENTER);
        preview.setBackgroundColor(0xffffffff);
        proof.addView(preview,-1,dp(64));
        unavailable=label(L10n.t("無法預覽目前筆刷"));
        unavailable.setVisibility(View.GONE);
        proof.addView(unavailable);
        form.setGravity(Gravity.TOP);
        form.addView(proof,-1,-2);
        scroll=new ScrollView(app);
        controls=stack(true);
        controls.setPadding(dp(2),dp(4),dp(2),dp(10));
        scroll.addView(controls);
        form.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        // Preserve in-progress edits when the host rotates or resizes in split view.
        form.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob)->{
            int w=r-l,h=b-t;
            if(w<=0 || h<=0 || w==or-ol && h==ob-ot)return;
            boolean wide=w>=dp(610) || (w>=dp(460) && h<dp(275));
            form.setOrientation(wide?LinearLayout.HORIZONTAL:LinearLayout.VERTICAL);
            int side=Math.min(w*2/5,dp(350));
            preview.getLayoutParams().height=wide?Math.min(dp(114),side/4):
                    Math.min(dp(88),Math.max(dp(42),h/5));
            proof.setLayoutParams(new LinearLayout.LayoutParams(wide?side:-1,-2));
            scroll.setLayoutParams(new LinearLayout.LayoutParams(wide?0:-1,wide?-1:0,1));
        });
        dialog=new android.app.Dialog(app,android.R.style.Theme_Material_Dialog_NoActionBar);
        dialog.setContentView(panel,new android.view.ViewGroup.LayoutParams(-1,-1));
        dialog.setOnDismissListener(d->{
            preview.removeCallbacks(update);
            if(live())app.applyEditedBrush(tip,size,opacity,curve);
        });
        dialog.show();
        if(dialog.getWindow()!=null)dialog.getWindow().setLayout(-1,-1);
        select(0);
        refreshName();
        drawSample();
    }
    private void refreshName(){name.setText(app.brushName(tip)+"  ▾");}
    private void schedule(){
        preview.removeCallbacks(update);
        preview.postDelayed(update,85);
    }
    private void drawSample(){
        if(!live() || !dialog.isShowing())return;
        pixels.clear();
        // Real events already pass through gw_pressure in the platform bridge.
        // Only the engine-generated pressure ramp needs a copy of this choice.
        if(info(948)!=curve)Workspace.action(doc,948,curve);
        boolean ok=Workspace.brushPreview(doc,tip,size,opacity,pixels);
        unavailable.setVisibility(ok?View.GONE:View.VISIBLE);
        preview.setVisibility(ok?View.VISIBLE:View.GONE);
        if(ok){
            pixels.rewind();
            sample.copyPixelsFromBuffer(pixels);
            preview.setImageBitmap(sample);
            preview.invalidate();
        }
    }
    private void select(int k){
        page=k;
        for(int i=0;i<tabs.length;i++)tint(tabs[i],i==k);
        nav.post(()->nav.smoothScrollTo(tabs[k].getLeft()-(nav.getWidth()-tabs[k].getWidth())/2,0));
        controls.removeAllViews();
        if(k==0){
            range(L10n.t("筆刷尺寸"),SIZE,1,512,0,1,1," px");
            range(L10n.t("不透明度"),ALPHA,1,100,0,1,1,"%");
        }else if(k==1){
            heading(L10n.t("筆壓曲線"));
            controls.addView(new CurveView(),-1,dp(84));
            choices(CURVE,L10n.t("線性"),L10n.t("輕柔"),L10n.t("用力"),L10n.t("固定"));
        }else if(k==6)material(L10n.t("副筆尖"),945);
        else if(k==7)material(L10n.t("紙紋素材"),946);
        for(Parameter p:parameters.values()){
            if(p.page!=k)continue;
            int start=controls.getChildCount();
            if(p.options.length==0){
                range(p.title,p.op,p.min,p.max,p.offset,p.scale,p.step,"px".equals(p.unit)?" px":p.unit);
            }else{
                heading(p.title);
                choices(p.op,p.options);
            }
            if(!available(p)){
                for(int i=start;i<controls.getChildCount();i++){
                    View v=controls.getChildAt(i);
                    disableTree(v);
                    v.setAlpha(.45f);
                }
            }
        }
        switch(k){
            case 7:
                heading(L10n.t("從目前圖層或選區建立筆尖"));
                add(row(controls),key(L10n.t("新增筆尖…"),this::createTip),true);
                heading(L10n.t("目前筆刷"));
                if(tip>=20 && tip<148){
                    add(row(controls),key(L10n.t("重新命名目前筆刷…"),this::renameTip),true);
                    add(row(controls),key(L10n.t("移除目前筆刷…"),this::removeTip),true);
                }
                Button save=key(L10n.t("匯出筆刷…"),()->{
                    dialog.dismiss();
                    app.exportBrush(tip);
                });
                save.setEnabled((capabilities(tip)&4)!=0);
                save.setAlpha(save.isEnabled()?1f:0.4f);
                add(row(controls),save,true);
                if(!save.isEnabled())heading(L10n.t("請選擇內建或自製筆刷"));
                Button exportSet=key(L10n.t("匯出收藏筆刷組…"),()->{
                    dialog.dismiss();
                    app.exportBrush(-1);
                });
                exportSet.setEnabled(info(1301)>0);
                exportSet.setAlpha(exportSet.isEnabled()?1f:0.4f);
                add(row(controls),exportSet,true);
                break;
            case 8:
                heading(L10n.t("筆刷設定"));
                int used=info(943);
                for(int j=0;j<8;j+=2){
                    LinearLayout r=row(controls);
                    for(int i=j;i<j+2;i++){
                        final int slot=i;
                        boolean saved=(used&(1<<slot))!=0;
                        Button b=key((slot+1)+"   "+(saved?L10n.t("已儲存"):L10n.t("空白")),()->preset(slot));
                        if(saved)b.setTextColor(MINT);
                        add(r,b,true);
                    }
                }
                break;
        }
        scroll.scrollTo(0,0);
    }
    private void reset(){
        new AlertDialog.Builder(app).setMessage(L10n.t("還原筆刷設定？"))
                .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("重設"),(d,i)->{
                    if(!live() || !write(420,0))return;
                    size=initialSize(tip);
                    opacity=255;
                    curve=0;
                    select(page);
                }).show();
    }
    private int initialSize(int kind){
        return app.defaultSize(kind);
    }
    private void preset(int slot){
        boolean exists=(info(943)&(1<<slot))!=0;
        AlertDialog.Builder b=new AlertDialog.Builder(app).setTitle(L10n.t("預設")+" "+(slot+1));
        if(!exists)b.setMessage(L10n.t("儲存目前筆刷參數？")).setNegativeButton(L10n.t("取消"),null)
                .setPositiveButton(L10n.t("儲存"),(d,i)->store(940,slot));
        else b.setItems(new String[]{L10n.t("套用"),L10n.t("覆寫"),L10n.t("刪除")},(d,i)->{
            if(!live())return;
            if(i==0){store(941,slot);return;}
            String action=i==1?L10n.t("覆寫"):L10n.t("刪除");
            new AlertDialog.Builder(app).setMessage(action+" "+(slot+1)+"？")
                    .setNegativeButton(L10n.t("取消"),null).setPositiveButton(action,(a,j)->store(i==1?940:942,slot)).show();
        });
        b.show();
    }
    private void store(int id,int slot){
        if(live() && write(id,slot)){
            if(id==941)app.notice(L10n.t("已套用"));
            select(page);
        }
    }
    private int capabilities(int kind){
        return kind<10 || kind>153?0:info(950+kind-10);
    }
    private void material(String title,int id){
        heading(title);
        int source=info(id);
        LinearLayout r=row(controls);
        Button pick=key(source<10 || (source>=20+info(17) && source<148)?L10n.t("選擇素材…"):app.brushName(source),()->pick(id));
        pick.setEnabled((capabilities(tip)&(id==945?1:2))!=0);
        pick.setAlpha(pick.isEnabled()?1f:0.4f);
        pick.setMaxLines(2);pick.setEllipsize(TextUtils.TruncateAt.END);
        add(r,pick,true);
        if(source!=0)add(r,key(L10n.t("移除"),()->{if(write(id,-1))select(page);}),false);
        if(!pick.isEnabled())heading(L10n.t("請選擇內建或自製筆刷"));
    }
    private void pick(int id){
        // Plain ink, pencil, eraser, glaze, smudge and blur precede
        // material-backed brushes. Only the latter can provide a tip.
        int first=id==0?6:0;
        int[] ids=new int[16+info(17)+first];
        String[] names=new String[ids.length];
        int selected=id==0?tip:info(id);
        int index=-1,count=0;
        for(int i=0;i<names.length;i++){
            int k=i<first?i:i<first+10?10+i-first:i<first+16?148+i-first-10:20+i-first-16;
            if(id!=0 && (capabilities(k)&(id==945?1:3))!=(id==945?1:3))continue;
            if(k==selected)index=count;
            ids[count]=k;
            names[count++]=app.brushName(k);
        }
        if(count==0){app.notice(L10n.t("請選擇內建或自製筆刷"));return;}
        new AlertDialog.Builder(app).setTitle(id==0?L10n.t("畫筆"):id==945?L10n.t("副筆尖"):L10n.t("紙紋素材"))
                .setSingleChoiceItems(java.util.Arrays.copyOf(names,count),index,(d,i)->{
                    if(!live())return;
                    int k=ids[i];
                    if(id!=0 && !write(id,k))return;
                    d.dismiss();
                    if(id==0 && tip!=k){
                        tip=k;size=initialSize(k);refreshName();schedule();
                    }
                    select(page);
                }).setNegativeButton(L10n.t("取消"),null).show();
    }
    private void renameTip(){
        int kind=tip;
        EditText text=new EditText(app);
        text.setSingleLine(true);
        text.setText(app.brushName(kind));
        text.setFilters(new InputFilter[]{new InputFilter.LengthFilter(60)});
        text.selectAll();
        AlertDialog prompt=new AlertDialog.Builder(app).setTitle(L10n.t("重新命名")).setView(text)
                .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("確認"),null).show();
        prompt.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!live() || tip!=kind || kind<20 || kind>=148)return;
            String next=text.getText().toString().trim();
            if(next.equals(app.brushName(kind))){prompt.dismiss();return;}
            if(next.isEmpty() || !Workspace.command(doc,1306,kind,next)){
                text.setError(L10n.t("無法使用此名稱"));return;
            }
            prompt.dismiss();
            refreshName();
            app.brushLibraryChanged();
        });
    }
    private void removeTip(){
        int kind=tip;
        new AlertDialog.Builder(app).setTitle(L10n.t("移除目前筆刷…"))
                .setMessage(app.brushName(kind))
                .setNegativeButton(L10n.t("取消"),null)
                .setPositiveButton(L10n.t("移除"),(d,i)->{
                    if(!live() || tip!=kind || kind<20 || kind>=148)return;
                    if(!Workspace.action(doc,1307,kind)){
                        app.notice(L10n.t("無法使用此設定"));return;
                    }
                    // Removing a material shifts every following index.
                    // Return to a stable stock brush before rebuilding the dock.
                    tip=10;
                    size=initialSize(tip);
                    app.applyEditedBrush(tip,size,opacity,curve);
                    app.brushLibraryChanged();
                    refreshName();
                    schedule();
                    select(page);
                }).show();
    }
    private void createTip(){
        LinearLayout box=app.panel();
        EditText text=new EditText(app);
        text.setSingleLine(true);
        text.setHint(L10n.t("筆尖名稱"));
        text.setFilters(new InputFilter[]{new InputFilter.LengthFilter(60)});
        box.addView(text,-1,-2);
        text.setText(L10n.t("新筆刷"));
        android.widget.Spinner shape=new android.widget.Spinner(app);
        shape.setAdapter(new android.widget.ArrayAdapter<String>(app,android.R.layout.simple_spinner_dropdown_item,Studio.tipSources()));
        box.addView(shape,-1,app.dp(48));
        AlertDialog add=new AlertDialog.Builder(app).setTitle(L10n.t("新增筆尖")).setView(box)
                .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("建立"),null).show();
        add.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!live())return;
            if(!Workspace.command(doc,944,(shape.getSelectedItemPosition()+4)%8,text.getText().toString().trim())){
                app.notice(L10n.t("無法從目前圖層或選區建立筆尖"));return;
            }
            add.dismiss();
            tip=19+info(17);
            size=initialSize(tip);
            app.brushLibraryChanged();
            refreshName();
            schedule();
            select(2);
        });
    }
    private int value(int op){
        if(op==SIZE)return size;
        if(op==ALPHA)return Math.max(1,Math.round(opacity/2.55f));
        if(op==CURVE)return curve;
        Parameter p=parameters.get(op);
        int n=info(op);
        return p!=null && n==p.defaultInfo?p.reset:n;
    }
    private boolean write(int op,int n){
        if(!live())return false;
        if(op==SIZE)size=n;
        else if(op==ALPHA)opacity=Math.round(n*2.55f);
        else if(op==CURVE)curve=n;
        else if(!Workspace.action(doc,op,n)){
            app.notice(L10n.t("無法使用此設定"));return false;
        }
        if(op>=0)app.saveBrushLibrary();
        schedule();
        return true;
    }
    private void choices(int op,String...names){
        HorizontalScrollView wrap=new HorizontalScrollView(app);
        LinearLayout r=stack(false);
        Parameter p=parameters.get(op);
        int start=p==null?0:-1;
        Button[] all=new Button[names.length-start];
        for(int i=start;i<names.length;i++){
            final int index=i-start;
            final int n=p==null?i:i<0?p.reset:p.min+i*p.step;
            Button b=key(i<0?L10n.t("預設"):names[i],()->{
                if(!write(op,n))return;
                if(op==CURVE)select(page);
                else for(int j=0;j<all.length;j++)tint(all[j],j==index);
            });
            b.setMinimumWidth(dp(56));
            tint(b,value(op)==n);
            all[index]=b;
            add(r,b,false);
        }
        wrap.addView(r);
        controls.addView(wrap,-1,-2);
    }
    private static String display(int n,int offset,int scale,String unit){
        if(n<0)return L10n.t("預設");
        return BigDecimal.valueOf((long)n+offset).divide(BigDecimal.valueOf(scale))
                .stripTrailingZeros().toPlainString()+unit;
    }
    private void range(String title,int op,int low,int high,int offset,int scale,int step,String unit){
        LinearLayout line=row(controls);
        add(line,label(title),true);
        SeekBar bar=new SeekBar(app);
        // Give an inherited value its own step so touching the minimum can still set zero.
        Parameter parameter=parameters.get(op);
        int base=parameter==null?low:low-step;
        bar.setMax((high-base)/step);
        bar.setContentDescription(title);
        int initial=value(op);
        bar.setProgress(initial<0?0:Math.round((initial-base)/(float)step));
        Button readout=key(display(initial,offset,scale,unit),()->{});
        readout.setOnClickListener(button->{
            if(!live())return;
            EditText input=new EditText(app);
            input.setInputType(InputType.TYPE_CLASS_NUMBER|(offset!=0?InputType.TYPE_NUMBER_FLAG_SIGNED:0)
                    |(scale!=1?InputType.TYPE_NUMBER_FLAG_DECIMAL:0));
            input.setFilters(new InputFilter[]{new InputFilter.LengthFilter(12)});
            input.setSingleLine(true);
            input.setHint(display(low,offset,scale,"")+" – "+display(high,offset,scale,unit));
            if(value(op)>=0)input.setText(display(value(op),offset,scale,""));
            input.selectAll();
            AlertDialog entry=new AlertDialog.Builder(app).setTitle(title).setView(input)
                    .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("套用"),null).show();
            entry.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
                if(!live())return;
                try{
                    BigDecimal raw=new BigDecimal(input.getText().toString().trim().replace(',','.'));
                    int exact=raw.multiply(BigDecimal.valueOf(scale)).subtract(BigDecimal.valueOf(offset)).intValueExact();
                    if(exact<low || exact>high)throw new ArithmeticException();
                    if(write(op,exact)){
                        entry.dismiss();
                        bar.setProgress(Math.round((exact-base)/(float)step));
                        readout.setText(display(exact,offset,scale,unit));
                    }
                }catch(ArithmeticException|NumberFormatException invalid){
                    input.setError(input.getHint());
                }
            });
        });
        readout.setMinimumWidth(dp(74));
        readout.setTextColor(MINT);
        add(line,readout,false);
        if(parameter!=null){
            Button revert=key("↺",()->{
                if(write(op,parameter.reset)){
                    bar.setProgress(0);
                    readout.setText(L10n.t("預設"));
                }
            });
            revert.setMinimumWidth(dp(44));
            revert.setContentDescription(title+" · "+L10n.t("還原預設"));
            add(line,revert,false);
        }
        bar.setOnSeekBarChangeListener(new Studio.Slider(){
            public void onProgressChanged(SeekBar v,int progress,boolean user){
                if(!user || !live())return;
                int n=progress==0 && parameter!=null?parameter.reset:progress*step+base;
                if(!write(op,n)){
                    n=value(op);
                    v.setProgress(n<0?0:Math.round((n-base)/(float)step));
                }
                readout.setText(display(n,offset,scale,unit));
            }
        });
        controls.addView(bar,-1,dp(42));
    }
    /** Input transfer only. Per-tip pressure and pigment dynamics run after this curve. */
    private final class CurveView extends View {
        private final Paint p=new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path path=new Path();
        CurveView(){super(app);setContentDescription(L10n.t("筆壓曲線"));}
        protected void onDraw(Canvas c){
            float x=dp(8),y=dp(5),w=getWidth()-x*2,h=getHeight()-y*2;
            p.setColor(EDGE);p.setStrokeWidth(dp(1));
            for(int i=0;i<=4;i++){
                c.drawLine(x+i*w/4,y,x+i*w/4,y+h,p);
                c.drawLine(x,y+i*h/4,x+w,y+i*h/4,p);
            }
            path.reset();path.moveTo(x,y+h);
            for(int i=1;i<=100;i++){
                float n=i/100f;
                float v=app.guide.map(n);
                float output=curve==1?(float)Math.sqrt(v):curve==2?v*v:curve==3?1:v;
                path.lineTo(x+n*w,y+h*(1-output));
            }
            p.setColor(MINT);p.setStyle(Paint.Style.STROKE);p.setStrokeWidth(dp(2));
            c.drawPath(path,p);
        }
    }
}
