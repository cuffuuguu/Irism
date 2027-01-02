package studio.irism.experimental;

import android.app.AlertDialog;
import android.app.Dialog;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.text.InputFilter;
import android.text.InputType;
import android.view.*;
import android.widget.*;
import java.nio.ByteBuffer;
import java.util.Locale;

/** The native figure session is a draft. Only Apply updates the document. */
final class FigureEditor {
    static void show(Studio app) {
        if (app.ready()) new FigureEditor(app).start();
    }
    private static final int BG=0xff1b1f24, PANEL=0xff252a30, KEY=0xff353b43,
            INK=0xffedf1f4, DIM=0xffb5c1cb, ON=0xff385f68, MINT=0xff93e6d5;
    private final Studio app;
    private final long doc;
    private final Dialog dialog;
    private final LinearLayout root,split,deck,controls;
    private final ScrollView scroll;
    private final Preview preview;
    private final TextView title;
    private final Button undo,redo,expand;
    private final Button[] tabs,modes;
    // A docked property deck drives the same native editor as the drawing
    // board. Its detached preview must never take over the drag viewport.
    private boolean embedded;
    static FigureEditor embed(Studio host){
        FigureEditor e=new FigureEditor(host);
        e.embedded=true;e.split.removeView(e.deck);
        e.deck.setLayoutParams(new LinearLayout.LayoutParams(-1,-1));return e;
    }
    void unbind(){finished=true;}
    View panel(){return deck;}
    void rebuild(){refresh(true);}
    void focusJoint(){
        int mode=get(709),joint=get(730);
        tab=mode==1||mode==2?1:mode==3?4:joint==3?5:0;
        if(mode==0){
            int[] parts=PoseRunner.values("limbJoints");
            for(int n=0;n<parts.length;n++)if(joint==parts[n]||joint==parts[n]+1){part=n;tab=2;}
        }
        refresh(false);
        Button item=tabs[tab];
        item.post(()->{if(live())item.requestRectangleOnScreen(new Rect(0,0,item.getWidth(),item.getHeight()),false);});
    }
    private int tab;
    private boolean collapsed,finished;

    private FigureEditor(Studio app){
        this.app=app;
        doc=app.doc;
        dialog=new Dialog(app,android.R.style.Theme_Material_NoActionBar){
            @Override public void cancel(){FigureEditor.this.cancel();}
        };
        root=column();
        root.setBackgroundColor(BG);
        Studio.keepSystemBarsClear(root);
        LinearLayout top=row();
        root.addView(top,-1,dp(50));
        top.addView(key(L10n.t("取消"),this::cancel));
        title=new TextView(app);
        title.setSingleLine();
        title.setTextSize(15);
        title.setTextColor(INK);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setGravity(Gravity.CENTER);
        top.addView(title,new LinearLayout.LayoutParams(0,-1,1));
        undo=key(L10n.t("復原"),()->perform(704,0));
        redo=key(L10n.t("重做"),()->perform(705,0));
        Button apply=key(L10n.t("套用"),this::apply);
        tint(apply,MINT,BG);
        top.addView(undo);top.addView(redo);top.addView(apply);
        split=row();
        root.addView(split,new LinearLayout.LayoutParams(-1,0,1));
        LinearLayout stage=column();
        preview=new Preview();
        stage.addView(preview,new LinearLayout.LayoutParams(-1,0,1));
        LinearLayout bar=row();
        stage.addView(bar,-1,dp(46));
        String[] names={L10n.t("關節"),L10n.t("環繞"),L10n.t("平移"),L10n.t("光源")};
        modes=new Button[names.length];
        for(int i=0;i<names.length;i++){
            final int id=i;
            modes[i]=key(names[i],()->perform(709,id));
            stretch(bar,modes[i]);
        }
        expand=key(L10n.t("收合"),()->{collapsed=!collapsed;layout();});
        stretch(bar,expand);
        split.addView(stage);
        deck=column();
        deck.setBackgroundColor(PANEL);
        HorizontalScrollView nav=new HorizontalScrollView(app);
        nav.setHorizontalScrollBarEnabled(false);
        nav.setHorizontalFadingEdgeEnabled(true);
        nav.setFadingEdgeLength(dp(14));
        LinearLayout strip=row();nav.addView(strip);
        deck.addView(nav,-1,dp(48));
        tabs=new Button[PAGES.length];
        for(int i=0;i<tabs.length;i++){
            final int selected=i;
            Button b=key(PAGES[i],()->select(selected));
            b.setMinWidth(dp(64));
            strip.addView(b);
            tabs[i]=b;
        }
        scroll=new ScrollView(app);
        controls=column();
        controls.setPadding(dp(8),dp(4),dp(8),dp(12));
        scroll.addView(controls);
        deck.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        split.addView(deck);
        root.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob)->{
            if(r-l!=or-ol || b-t!=ob-ot)layout();
        });
    }
    private int dp(int n){return app.dp(n);}
    private boolean live(){return !finished && app.doc==doc && app.alive();}
    private int get(int field){return live()?Workspace.info(doc,field):0;}
    private void start(){
        if(get(700)==0 && !Workspace.action(doc,get(701)!=0?701:700,0)){
            app.notice(L10n.t("無法開啟人偶編輯器"));
            return;
        }
        dialog.setContentView(root);
        Window win=dialog.getWindow();
        win.setStatusBarColor(BG);win.setNavigationBarColor(BG);
        if(Build.VERSION.SDK_INT>=30)win.setDecorFitsSystemWindows(false);
        else root.setFitsSystemWindows(true);
        dialog.setCanceledOnTouchOutside(false);
        dialog.setOnDismissListener(d->{
            if(live())Workspace.action(doc,703,0);
            finished=true;
        });
        layout();refresh(false);
        dialog.show();
        win.setLayout(-1,-1);
        root.requestApplyInsets();
    }
    private void layout(){
        int w=root.getWidth()-root.getPaddingLeft()-root.getPaddingRight();
        int h=root.getHeight()-root.getPaddingTop()-root.getPaddingBottom();
        if(w<=0||h<=0){
            w=dp(app.getResources().getConfiguration().screenWidthDp);
            h=dp(app.getResources().getConfiguration().screenHeightDp);
        }
        boolean wide=w>=dp(570) && w>h;
        split.setOrientation(wide?LinearLayout.HORIZONTAL:LinearLayout.VERTICAL);
        split.getChildAt(0).setLayoutParams(wide?new LinearLayout.LayoutParams(0,-1,1)
                :new LinearLayout.LayoutParams(-1,0,1));
        deck.setLayoutParams(wide?new LinearLayout.LayoutParams(Math.min(dp(400),Math.max(dp(284),w/3)),-1)
                :new LinearLayout.LayoutParams(-1,Math.min(dp(410),Math.max(dp(130),h*40/100))));
        deck.setVisibility(collapsed?View.GONE:View.VISIBLE);
        expand.setText(collapsed?L10n.t("展開"):L10n.t("收合"));
    }
    private void apply(){
        if(!live())return;
        if(Workspace.action(doc,702,0)){
            finished=true;
            dialog.dismiss();
            app.refreshWorkspace();
        }else app.notice(L10n.t("無法套用，請確認圖層與畫布限制"));
    }
    private void cancel(){
        if(!live())return;
        if(get(702)==0){dialog.dismiss();return;}
        new AlertDialog.Builder(app).setMessage(L10n.t("放棄這次的人偶調整？"))
                .setNegativeButton(L10n.t("繼續編輯"),null)
                .setPositiveButton(L10n.t("放棄"),(d,i)->dialog.dismiss()).show();
    }

    private LinearLayout row(){
        LinearLayout box=new LinearLayout(app);
        box.setGravity(Gravity.CENTER_VERTICAL);
        return box;
    }
    private LinearLayout column(){
        LinearLayout box=new LinearLayout(app);
        box.setOrientation(LinearLayout.VERTICAL);
        return box;
    }
    private void tint(Button b,int bg,int fg){
        GradientDrawable shape=new GradientDrawable();
        shape.setColor(bg);shape.setCornerRadius(dp(5));
        b.setBackground(shape);b.setTextColor(fg);
    }
    private Button key(String label,Runnable click){
        Button b=new Button(app);
        b.setText(label);b.setTextSize(14);b.setAllCaps(false);
        b.setMinimumWidth(dp(46));b.setMinWidth(dp(46));
        b.setMinimumHeight(dp(42));b.setMinHeight(dp(42));
        b.setPadding(dp(6),dp(5),dp(6),dp(5));
        b.setOnClickListener(v->{if(live())click.run();});
        tint(b,KEY,INK);
        return b;
    }
    private Button mark(Button b,boolean selected){
        b.setSelected(selected);
        tint(b,selected?ON:KEY,selected?MINT:INK);
        return b;
    }
    private void enable(Button b,boolean yes){b.setEnabled(yes);b.setAlpha(yes?1f:.4f);}
    private void stretch(LinearLayout line,View item){
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1);
        lp.setMargins(dp(2),dp(2),dp(2),dp(2));
        line.addView(item,lp);
    }
    private void actions(Button...buttons){
        LinearLayout r=row();controls.addView(r,-1,-2);
        for(Button b:buttons)stretch(r,b);
    }
    private TextView label(String value){
        TextView v=new TextView(app);
        v.setText(value);v.setTextSize(13);v.setTextColor(DIM);
        v.setPadding(dp(4),dp(8),dp(4),dp(4));return v;
    }
    private void heading(String value){controls.addView(label(value),-1,-2);}
    private Button action(String name,int op,int n){return key(name,()->perform(op,n));}
    private Button toggle(String name,int op){
        boolean on=get(op)!=0;
        return mark(action(name,op,on?0:1),on);
    }
    private void perform(int op,int arg){
        if(!live())return;
        if(!Workspace.action(doc,op,arg))app.notice(L10n.t("無法調整，請檢查鎖定狀態"));
        refresh(true);
    }
    private void choices(int op,int cols,String...names){
        int selected=get(op);
        for(int i=0;i<names.length;i+=cols){
            LinearLayout r=row();controls.addView(r,-1,-2);
            for(int j=i;j<Math.min(i+cols,names.length);j++){
                Button b=mark(action(names[j],op,j),j==selected);
                // Reapplying a body preset would discard custom proportions.
                if(j==selected && (op==736 || op==748 || op==820 || op==821))b.setEnabled(false);
                stretch(r,b);
            }
        }
    }
    private String format(int op,int value){
        switch(op){
            case 712:return String.format(Locale.ROOT,"%.2f m",value/100f);
            case 740:return String.format(Locale.ROOT,"%.2f",value/100f);
            case 860:case 861:case 862:return value+" cm";
            case 863:case 864:case 865:
            case 710:case 711:case 713:case 714:case 739:case 747:return value+"°";
            case 866:case 867:case 868:case 869:
            case 716:case 717:case 741:case 742:case 743:case 744:case 745:case 746:return value+"%";
            default:return String.valueOf(value);
        }
    }
    private void slider(String name,int op){
        int[] limits=PoseRunner.range(op);
        if(limits!=null)slider(name,op,limits[0],limits[1]);
    }
    private void slider(String name,int op,int min,int max){
        int value=get(op);
        LinearLayout r=row();
        controls.addView(r,-1,-2);
        TextView t=label(name);
        t.setTextColor(INK);t.setGravity(Gravity.CENTER_VERTICAL);
        r.addView(t,dp(68),-2);
        SeekBar seek=new SeekBar(app);
        seek.setContentDescription(name);
        seek.setMax(max-min);seek.setProgress(value-min);
        r.addView(seek,new LinearLayout.LayoutParams(0,dp(48),1));
        TextView shown=label(format(op,value));
        shown.setTextColor(MINT);
        shown.setGravity(Gravity.END);
        r.addView(shown,dp(72),-2);
        seek.setOnSeekBarChangeListener(new Studio.Slider(){
            boolean tracking,failed;
            public void onStartTrackingTouch(SeekBar bar){tracking=true;failed=false;}
            public void onProgressChanged(SeekBar bar,int n,boolean user){
                if(!user || !live())return;
                int next=n+min;
                if(get(op)!=next && !Workspace.action(doc,op,next))failed=true;
                shown.setText(format(op,get(op)));
                preview.redraw(tracking);
                enable(undo,get(704)!=0);enable(redo,get(705)!=0);
                if(!tracking)bar.setProgress(get(op)-min);
            }
            public void onStopTrackingTouch(SeekBar bar){
                tracking=false;
                if(failed)app.notice(L10n.t("無法調整，請檢查鎖定狀態"));
                bar.setProgress(get(op)-min);
                if(op>=866 && op<=869)refresh(true);
                else preview.redraw(false);
            }
        });
    }
    private void adjust(String name,int op,int amount,String unit){
        LinearLayout line=row();controls.addView(line,-1,-2);
        stretch(line,label(name+"   "+get(op)+unit));
        Button lower=action("−"+amount,op,-amount),higher=action("+"+amount,op,amount);
        lower.setContentDescription(name+" −"+amount+unit);
        higher.setContentDescription(name+" +"+amount+unit);
        line.addView(lower,dp(62),-2);
        line.addView(higher,dp(62),-2);
    }
    private void updateStatus(){
        title.setText(get(707)>0?L10n.t("人偶")+" "+(get(706)+1)+" / "+get(707):L10n.t("人偶"));
        enable(undo,get(704)!=0);enable(redo,get(705)!=0);
        for(int i=0;i<modes.length;i++)mark(modes[i],get(709)==i);
    }
    private final String[] PAGES={L10n.t("姿勢"),L10n.t("鏡頭"),L10n.t("手腳"),L10n.t("體型"),L10n.t("光源"),L10n.t("五官"),L10n.t("鎖定"),L10n.t("衣著"),L10n.t("物件")};
    private final String[] LIMBS={L10n.t("右手"),L10n.t("左手"),L10n.t("右腳"),L10n.t("左腳")};
    private final String[] JOINTS=PoseRunner.choices(730);
    private void select(int page){
        tab=page;
        if(page==0 || page==2)Workspace.action(doc,709,0);
        else if(page==1 || page==8)Workspace.action(doc,709,1);
        else if(page==4)Workspace.action(doc,709,3);
        refresh(false);
        Button item=tabs[page];
        item.requestRectangleOnScreen(new Rect(0,0,item.getWidth(),item.getHeight()),false);
    }
    private void refresh(boolean retainScroll){
        if(!live())return;
        int y=retainScroll?scroll.getScrollY():0;
        updateStatus();
        for(int i=0;i<tabs.length;i++)mark(tabs[i],tab==i);
        controls.removeAllViews();
        switch(tab){
            case 0:pose();break;
            case 1:camera();break;
            case 2:limbs();break;
            case 3:body();break;
            case 4:lighting();break;
            case 5:face();break;
            case 6:locks();break;
            case 7:clothing();break;
            case 8:objects();break;
        }
        scroll.post(()->scroll.scrollTo(0,y));
        preview.redraw(false);
    }
    private void choose(String title,String[] names,int op){
        new AlertDialog.Builder(app).setTitle(title).setSingleChoiceItems(names,get(op),(d,i)->{
            d.dismiss();
            perform(op,i);
        }).setNegativeButton(L10n.t("取消"),null).show();
    }
    private void editPrompt(){
        EditText input=new EditText(app);
        input.setHint(L10n.t("例：舉起雙手"));
        input.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        input.setMaxLines(4);
        input.setFilters(new InputFilter[]{new InputFilter.LengthFilter(320)});
        AlertDialog editor=new AlertDialog.Builder(app).setTitle(L10n.t("文字調整"))
            .setView(input).setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("套用"),null).show();
        editor.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!live()){editor.dismiss();return;}
            String text=input.getText().toString().trim();
            if(text.isEmpty()){input.setError(L10n.t("請輸入修改內容"));return;}
            if(!Workspace.command(doc,727,0,text)){
                input.setError(L10n.t("無法調整，請檢查描述與鎖定狀態"));return;
            }
            editor.dismiss();refresh(true);
        });
    }
    private void pose(){
        int count=get(707);
        if(count==0){actions(action(L10n.t("新增人偶"),707,0));return;}
        Button who=key(L10n.t("人偶")+" "+(get(706)+1)+" ▾",()->{
            String[] names=new String[count];
            for(int i=0;i<count;i++)names[i]=L10n.t("人偶")+" "+(i+1);
            choose(L10n.t("選擇人偶"),names,706);
        });
        Button remove=key(L10n.t("移除"),()->new AlertDialog.Builder(app).setMessage(L10n.t("移除此人偶？"))
                .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("移除"),(d,i)->perform(708,0)).show());
        enable(remove,count>1 || get(852)>0);
        if(!embedded){
            heading(L10n.t("動作庫"));
            MotionLibrary motions=new MotionLibrary(app,i->perform(728,i));
            motions.reveal();controls.addView(motions,-1,dp(106));
        }
        actions(who,action(L10n.t("新增人偶"),707,0),remove);
        actions(key(L10n.t("文字調整…"),this::editPrompt),toggle(L10n.t("顯示關節"),726),toggle(L10n.t("鎖姿勢"),754));
        heading(L10n.t("姿勢"));
        choices(734,3,PoseRunner.choices(734));
        heading(L10n.t("手臂"));
        choices(735,3,PoseRunner.choices(735));
        if(JOINTS.length==0)return;
        int joint=Math.max(0,Math.min(JOINTS.length-1,get(730)));
        heading(get(753)==1?L10n.t("關節已鎖定"):L10n.t("關節微調"));
        actions(key(JOINTS[joint]+" ▾",()->choose(L10n.t("選擇關節"),JOINTS,730)));
        adjust("X",731,10," mm");adjust("Y",732,10," mm");adjust("Z",733,10," mm");
    }
    private void objects(){
        String[] kinds={L10n.t("立方體"),L10n.t("球體"),L10n.t("圓柱"),L10n.t("平面"),L10n.t("牆"),
            L10n.t("長椅"),L10n.t("椅子"),L10n.t("桌子"),L10n.t("候車亭"),L10n.t("窗戶"),
            L10n.t("階梯"),L10n.t("平台"),L10n.t("雨傘"),L10n.t("書本"),L10n.t("杯子")};
        int count=get(852);
        if(get(755)!=0){actions(toggle(L10n.t("鎖定物件"),755));return;}
        actions(key(L10n.t("匯入模型"),()->app.chooseModel(false,()->refresh(false))),
                key(L10n.t("新增物件"),()->choose(L10n.t("新增物件"),kinds,853)));
        heading("OBJ / GLB   ·   8 MiB");
        if(count==0)return;
        String label=(get(851)+1)+" / "+count+"   "+(get(857)!=0?L10n.t("已匯入"):kinds[get(856)]);
        actions(key(label+" ▾",()->{
            String[] names=new String[count];
            for(int i=0;i<count;i++)names[i]=L10n.t("物件")+" "+(i+1);
            choose(L10n.t("選擇物件"),names,851);
        }),toggle(L10n.t("鎖定物件"),755));
        if(get(723)!=0)actions(toggle(L10n.t("僅人偶"),723));
        actions(key(L10n.t("替換模型"),()->app.chooseModel(true,()->refresh(false))),
                action(L10n.t("移除物件"),854,0));
        if(get(857)!=0)actions(action(L10n.t("移除模型"),855,0));
        heading(L10n.t("位置"));
        for(int i=0;i<3;i++){
            int v=get(860+i);
            slider("XYZ".substring(i,i+1),860+i,Math.max(-4000,Math.min(-250,v-100)),
                   Math.min(4000,Math.max(250,v+100)));
        }
        heading(L10n.t("旋轉"));
        slider(L10n.t("水平角"),863,-180,180);
        slider(L10n.t("俯仰"),864,-180,180);
        slider(L10n.t("傾斜"),865,-180,180);
        heading(L10n.t("縮放"));
        slider(L10n.t("等比縮放"),869,2,1600);
        slider("X",866,2,1600);slider("Y",867,2,1600);slider("Z",868,2,1600);
        heading(L10n.t("物件顏色"));
        slider("R",872,0,255);slider("G",873,0,255);slider("B",874,0,255);
    }
    private void camera(){
        actions(action(L10n.t("重設鏡頭"),715,0),toggle(L10n.t("鎖鏡頭"),724));
        slider(L10n.t("水平角"),710);slider(L10n.t("俯仰"),711);
        slider(L10n.t("距離"),712);slider(L10n.t("視角"),713);slider(L10n.t("傾斜"),714);
        actions(toggle(L10n.t("格線"),720),toggle(L10n.t("結構線"),721),toggle(L10n.t("僅人偶"),723));
    }
    private int part;
    private void limbs(){
        LinearLayout r=row();controls.addView(r,-1,-2);
        for(int i=0;i<LIMBS.length;i++){
            final int id=i;
            stretch(r,mark(key(LIMBS[i],()->{part=id;refresh(true);}),part==i));
        }
        actions(mark(action(L10n.t("鎖定"),750,part),(get(750)&(1<<part))!=0),
                action(L10n.t("鎖住其他"),751,part),action(L10n.t("全解鎖"),752,0));
        if(part<2){
            heading(L10n.t("勝利手勢"));
            choices(748,4,PoseRunner.choices(748));
            heading(L10n.t("握拳"));
            choices(749,4,PoseRunner.choices(749));
        }
        heading(L10n.t("位置"));
        int start=760+6*part;
        adjust("X",start,10," mm");adjust("Y",start+1,10," mm");adjust("Z",start+2,10," mm");
        heading(L10n.t("旋轉"));
        adjust(L10n.t("俯仰"),start+3,5,"°");adjust(L10n.t("方向"),start+4,5,"°");adjust(L10n.t("傾斜"),start+5,5,"°");
    }
    private void body(){
        choices(736,2,PoseRunner.choices(736));
        choices(737,2,PoseRunner.choices(737));
        slider(L10n.t("身體轉向"),747);
        slider(L10n.t("縮放"),746);
        slider(L10n.t("頭身"),740);
        slider(L10n.t("肩寬"),741);slider(L10n.t("臀寬"),742);
        slider(L10n.t("腿長"),743);slider(L10n.t("體格"),744);
        if(get(736)==1)slider(L10n.t("胸部"),745);
    }
    private void lighting(){
        actions(toggle(L10n.t("灰階"),722),toggle(L10n.t("鎖光源"),725));
        choices(719,3,PoseRunner.choices(719));
        slider(L10n.t("光強"),716);slider(L10n.t("環境光"),717);slider(L10n.t("冷暖"),718);
    }
    private void face(){
        actions(toggle(L10n.t("簡化五官"),738),action(L10n.t("重設五官"),816,0));
        slider(L10n.t("轉頭"),739);
        String[] fields={L10n.t("臉寬"),L10n.t("臉長"),L10n.t("臉頰"),L10n.t("下顎"),L10n.t("下巴"),L10n.t("眼位"),L10n.t("眼距"),L10n.t("眼寬"),L10n.t("睜眼"),L10n.t("眼角"),L10n.t("鼻高"),L10n.t("鼻寬"),L10n.t("嘴寬"),L10n.t("嘴位"),L10n.t("鼻位"),L10n.t("眉毛")};
        for(int i=0;i<fields.length;i++)slider(fields[i],800+i);
    }
    private void locks(){
        actions(toggle(L10n.t("鎖姿勢"),754),toggle(L10n.t("鎖物件"),755));
        actions(toggle(L10n.t("鎖鏡頭"),724),toggle(L10n.t("鎖光源"),725));
        heading(L10n.t("手腳鎖定"));
        int locked=get(750);
        for(int i=0;i<LIMBS.length;i+=2)actions(
                mark(action(LIMBS[i],750,i),(locked&(1<<i))!=0),
                mark(action(LIMBS[i+1],750,i+1),(locked&(2<<i))!=0));
        actions(action(L10n.t("解除手腳鎖定"),752,0));
    }
    private void clothing(){
        heading(L10n.t("上裝"));
        choices(820,3,PoseRunner.choices(820));
        heading(L10n.t("下裝"));
        choices(821,3,PoseRunner.choices(821));
        if(get(820)==0 && get(821)==0)return;
        heading(L10n.t("布料"));
        slider(L10n.t("鬆量"),822);slider(L10n.t("長度"),823);
        slider(L10n.t("硬挺"),824);slider(L10n.t("厚度"),825);
        slider(L10n.t("風力"),826);
        actions(key(L10n.t("褶數")+"   "+get(827)+" ▾",()->{
            int[] counts=PoseRunner.values("pleats");
            if(counts.length==0)return;
            String[] options=new String[counts.length];
            for(int n=0;n<options.length;n++)options[n]=counts[n]==0?L10n.t("無"):String.valueOf(counts[n]);
            int i=java.util.Arrays.binarySearch(counts,get(827));
            new AlertDialog.Builder(app).setTitle(L10n.t("褶數")).setSingleChoiceItems(options,Math.max(0,i),
                    (d,k)->{d.dismiss();perform(827,counts[k]);}).setNegativeButton(L10n.t("取消"),null).show();
        }),action(L10n.t("重設服裝"),828,0));
        heading(L10n.t("版型"));
        String[] names={L10n.t("領口"),L10n.t("肩部"),L10n.t("袖長"),L10n.t("袖寬"),L10n.t("袖口"),L10n.t("腰身"),L10n.t("衣長"),L10n.t("下擺"),L10n.t("下裝長度"),L10n.t("裙襬"),L10n.t("褲寬")};
        for(int i=0;i<names.length;i++)slider(names[i],830+i);
    }

    /** Two reusable buffers keep the canvas ratio stable during drags. Native
     * calls stay on the UI thread, with at most one render per display frame. */
    private final class Frame {
        Bitmap bitmap;
        ByteBuffer bytes;
        boolean render(int w,int h){
            if(bitmap==null || bitmap.getWidth()!=w || bitmap.getHeight()!=h){
                bitmap=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);
                bytes=ByteBuffer.allocateDirect(w*h*4);
            }
            bytes.clear();
            if(!Workspace.figurePreview(doc,bytes,w,h))return false;
            bytes.rewind();
            bitmap.copyPixelsFromBuffer(bytes);
            return true;
        }
    }
    private final class Preview extends View {
        private final Frame fast=new Frame(),full=new Frame();
        private final RectF area=new RectF();
        private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);
        private int pointer=-1;
        private float x,y,pinchStart;
        private int distance;
        private boolean dirty=true,light,visible,dragging,pinch;
        Preview(){
            super(FigureEditor.this.app);
            setContentDescription(L10n.t("人偶預覽"));
            setBackgroundColor(BG);
        }
        void redraw(boolean quick){
            if(embedded){
                if(live()){app.drafting.sync();app.drafting.redraw(quick);}
                return;
            }
            light=quick;
            dirty=true;
            postInvalidateOnAnimation();
        }
        protected void onSizeChanged(int w,int h,int oldW,int oldH){
            abort();
            float width=Math.min(w,h*3f),height=Math.min(h,w*3f);
            area.set((w-width)*.5f,(h-height)*.5f,(w+width)*.5f,(h+height)*.5f);
            dirty=true;
        }
        protected void onDraw(Canvas canvas){
            if(!live()||area.isEmpty())return;
            Frame frame=light?fast:full;
            if(dirty){
                float scale=(light?320f:672f)/Math.max(area.width(),area.height());
                visible=frame.render(Math.round(area.width()*scale),Math.round(area.height()*scale));
                dirty=false;
            }
            if(visible)canvas.drawBitmap(frame.bitmap,null,area,paint);
            else{
                paint.setTextSize(dp(14));paint.setColor(DIM);
                canvas.drawText(L10n.t("無法顯示預覽"),dp(14),dp(26),paint);
            }
        }
        private float position(float p,float start,float span){
            return Math.max(0f,Math.min(1f,(p-start)/span));
        }
        private void track(MotionEvent e,int i){
            x=position(e.getX(i),area.left,area.width());
            y=position(e.getY(i),area.top,area.height());
        }
        private float span(MotionEvent e){
            return (float)Math.hypot(e.getX(1)-e.getX(0),e.getY(1)-e.getY(0));
        }
        private void abort(){
            if(live()&&dragging)Workspace.figureDrag(doc,3,x,y);
            pointer=-1;pinch=dragging=false;
            light=false;dirty=true;visible=false;
        }
        protected void onDetachedFromWindow(){abort();super.onDetachedFromWindow();}
        public boolean performClick(){super.performClick();return true;}
        public boolean onTouchEvent(MotionEvent e){
            if(!live()||area.isEmpty())return false;
            int action=e.getActionMasked();
            if(action==MotionEvent.ACTION_CANCEL){
                abort();refresh(true);return true;
            }
            if(action==MotionEvent.ACTION_DOWN){
                if(!visible||!area.contains(e.getX(),e.getY()))return false;
                pointer=e.getPointerId(0);
                track(e,0);
                dragging=Workspace.figureDrag(doc,0,x,y);
                if(dragging)redraw(true);
                return true;
            }
            if(action==MotionEvent.ACTION_POINTER_DOWN && e.getPointerCount()==2){
                abort();
                if(get(724)==0){
                    pinch=true;
                    distance=get(712);
                    pinchStart=Math.max(1f,span(e));
                }
                redraw(true);
                return true;
            }
            if(pinch){
                if(action==MotionEvent.ACTION_MOVE && e.getPointerCount()==2){
                    int next=Math.round(distance*pinchStart/Math.max(1f,span(e)));
                    next=Math.max(32,Math.min(4500,next));
                    if(get(712)!=next && Workspace.action(doc,712,next))redraw(true);
                }else if(action==MotionEvent.ACTION_POINTER_UP || action==MotionEvent.ACTION_UP){
                    pinch=false;
                    refresh(true);
                }
                return true;
            }
            int i=e.findPointerIndex(pointer);
            if(i<0)return true;
            track(e,i);
            if(action==MotionEvent.ACTION_MOVE && dragging){
                if(Workspace.figureDrag(doc,1,x,y))redraw(true);
            }else if(action==MotionEvent.ACTION_UP
                    || action==MotionEvent.ACTION_POINTER_UP && e.getActionIndex()==i){
                if(dragging)Workspace.figureDrag(doc,2,x,y);
                pointer=-1;
                dragging=false;
                refresh(true);
                performClick();
            }
            return true;
        }
    }
}
