package studio.irism.experimental;

import android.app.AlertDialog;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.text.InputFilter;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;

// Each panel is bound to a single open document. Only final choices are
// committed to the engine; closing a parameter dialog does not edit pixels.
final class StudioTools {
    private static final int FACE=0xff30353c, ACTIVE=0xff8fdfd1,
            FG=0xffeef0f3, MUTED=0xffbcc4ce, BG=0xff20242a;
    private final Studio app;
    private final long doc;
    private AlertDialog dialog;
    private LinearLayout body;
    private ScrollView scroll;
    private Button[] tabs;

    static void show(Studio app) {
        if(app.ready())new StudioTools(app).open();
    }
    private StudioTools(Studio app){this.app=app;doc=app.doc;}
    private boolean live(){return app.ready() && app.doc==doc;}

    private void open(){
        LinearLayout panel=app.panel();
        panel.setBackgroundColor(BG);
        panel.setFocusableInTouchMode(true);
        panel.requestFocus();
        LinearLayout header=row(panel);
        TextView title=new TextView(app);
        title.setText(info(212)==1?L10n.t("工作室 · 蒙版"):L10n.t("工作室"));
        title.setTextColor(FG);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextSize(18);
        title.setPadding(app.dp(6),0,0,0);
        header.addView(title,new LinearLayout.LayoutParams(0,-2,1));
        Button swatch=key(L10n.t("調色"),()->{dialog.dismiss();new Palette(app).show();});
        Studio.swatch(swatch,Bridge.color(doc,1));
        header.addView(swatch,app.dp(64),app.dp(44));
        Button done=key(L10n.t("關閉"),()->dialog.dismiss());
        header.addView(done,app.dp(64),app.dp(44));
        tabs=new Button[GROUPS.length];
        int n=app.getResources().getConfiguration().screenWidthDp>=600?6:4;
        for(int i=0;i<GROUPS.length;i+=n){
            LinearLayout line=row(panel);
            for(int j=i;j<Math.min(i+n,GROUPS.length);j++){
                final int item=j;
                Button tab=key(GROUPS[j],()->select(item));
                tabs[j]=tab;
                add(line,tab);
            }
        }
        body=new LinearLayout(app);
        body.setOrientation(LinearLayout.VERTICAL);
        scroll=new ScrollView(app);
        if(app.getResources().getConfiguration().screenHeightDp<450){
            panel.addView(body,-1,-2);
            scroll.addView(panel);
            dialog=new AlertDialog.Builder(app).setView(scroll).create();
        }else{
            scroll.addView(body);
            panel.addView(scroll,new LinearLayout.LayoutParams(-1,-2,1));
            dialog=new AlertDialog.Builder(app).setView(panel).create();
        }
        int initial=app.getSharedPreferences("hand",0).getInt("tools.category",0);
        select(initial>=0 && initial<GROUPS.length?initial:0);
        dialog.show();
        // The composition fields may appear only after switching tabs. Android
        // otherwise marks the initially button-only dialog as ignoring the IME.
        dialog.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_ALT_FOCUSABLE_IM);
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
                | WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
    }

    private LinearLayout row(LinearLayout parent){
        LinearLayout line=new LinearLayout(app);
        line.setGravity(Gravity.CENTER_VERTICAL);
        parent.addView(line,-1,-2);
        return line;
    }
    private void tint(Button b,int bg,int fg){
        GradientDrawable shape=new GradientDrawable();
        shape.setCornerRadius(app.dp(5));
        shape.setColor(bg);
        b.setBackground(shape);
        b.setTextColor(fg);
    }
    private Button key(String name,Runnable run){
        Button b=new Button(app);
        b.setTextSize(14);
        b.setText(name);
        b.setAllCaps(false);
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setMinHeight(app.dp(46));
        b.setMinimumHeight(app.dp(46));
        b.setPadding(app.dp(3),app.dp(5),app.dp(3),app.dp(5));
        b.setOnClickListener(v->{if(live())run.run();});
        tint(b,FACE,FG);
        return b;
    }
    private void add(LinearLayout parent, Button b){
        int p=app.dp(2);
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1);
        lp.setMargins(p,p,p,p);
        parent.addView(b,lp);
    }
    private void heading(String name){
        TextView t=app.label(body,name);
        t.setTextColor(MUTED);
        t.setTextSize(13);
        t.setPadding(app.dp(4),app.dp(12),0,app.dp(3));
    }
    private void group(Button...buttons){
        int columns=buttons.length==3?3:2;
        for(int i=0;i<buttons.length;i+=columns){
            LinearLayout r=row(body);
            for(int j=i;j<Math.min(i+columns,buttons.length);j++)add(r,buttons[j]);
        }
    }
    private Button needs(Button b,boolean condition){
        b.setEnabled(condition);
        b.setAlpha(condition?1f:0.38f);
        return b;
    }
    private int info(int field){return Workspace.info(doc,field);}
    private int layersCount(){return Bridge.info(doc,2);}
    private boolean selected(){return info(16)!=0;}
    private Button tool(String name,int id){
        Button b=key(name,()->{dialog.dismiss();app.chooseWorkspaceTool(id,name);});
        if(app.tool==id)tint(b,ACTIVE,BG);
        return b;
    }
    private void finish(boolean ok){
        if(ok){
            dialog.dismiss();
            app.refreshWorkspace();
        }else app.notice(L10n.t("無法套用，請檢查圖層和選取範圍"));
    }
    private void command(int op,int argument){
        if(live())finish(Workspace.action(doc,op,argument));
    }
    private Button action(String name,int op){return action(name,op,0);}
    private Button action(String name,int op,int arg){return key(name,()->command(op,arg));}
    private Button confirm(String name,int op){
        return key(name,()->new AlertDialog.Builder(app).setMessage(name+"？")
                .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("確認"),(d,i)->command(op,0)).show());
    }
    private boolean config(int op,int value){
        if(!live())return false;
        boolean ok=Workspace.action(doc,op,value);
        if(!ok)app.notice(L10n.t("無法使用此設定"));
        else if(op==379||op==392)app.updateCorrection();
        return ok;
    }
    private void choices(String title,int op,String...items){
        heading(title);
        if(op>=400 && op<=411){
            String[] all=new String[items.length+1];
            all[0]=L10n.t("預設");
            System.arraycopy(items,0,all,1,items.length);
            int index=info(op);
            app.options(body,all,index==1000?0:index+1,n->config(op,n-1));
        }else app.options(body,items,info(op),n->config(op,n));
    }
    private void slider(String name,int op,int min,int max,String unit){
        app.range(body,name,min,max,Math.max(min,Math.min(info(op),max)),unit,n->config(op,n));
    }
    private Button range(String name,int op,int from,int to,int initial,String unit){
        return key(name+"…",()->{
            LinearLayout editor=app.panel();
            EditText value=new EditText(app);
            value.setInputType(InputType.TYPE_CLASS_NUMBER|(from<0?InputType.TYPE_NUMBER_FLAG_SIGNED:0));
            value.setSingleLine();value.setText(String.valueOf(initial));value.setSelectAllOnFocus(true);
            editor.addView(value,-1,-2);
            app.label(editor,from+" – "+to+unit);
            SeekBar bar=new SeekBar(app);
            bar.setMax(to-from);bar.setProgress(initial-from);bar.setContentDescription(name);
            bar.setOnSeekBarChangeListener(new Studio.Slider(){
                public void onProgressChanged(SeekBar slider,int n,boolean user){
                    if(user)value.setText(String.valueOf(n+from));
                }
            });
            value.addTextChangedListener(new android.text.TextWatcher(){
                public void beforeTextChanged(CharSequence s,int start,int count,int after){}
                public void onTextChanged(CharSequence s,int start,int before,int count){}
                public void afterTextChanged(android.text.Editable text){
                    try{
                        int n=Integer.parseInt(text.toString());
                        if(n>=from && n<=to)bar.setProgress(n-from);
                    }catch(NumberFormatException ignored){}
                }
            });
            editor.addView(bar,-1,app.dp(46));
            AlertDialog edit=app.dialog(name,editor).setNegativeButton(L10n.t("取消"),null)
                    .setPositiveButton(L10n.t("套用"),null).show();
            edit.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
                try{
                    int n=Integer.parseInt(value.getText().toString());
                    if(n>=from && n<=to){edit.dismiss();command(op,n);return;}
                }catch(NumberFormatException ignored){}
                value.setError((L10n.t("範圍") + " ")+from+" – "+to+unit);
            });
        });
    }
    private Button rename(String name,int op,String initial){
        return key(name+"…",()->{
            LinearLayout box=app.panel();EditText field=new EditText(app);
            field.setText(initial);field.setSingleLine();field.setSelectAllOnFocus(true);
            field.setFilters(new InputFilter[]{new InputFilter.LengthFilter(120)});
            box.addView(field,-1,-2);
            AlertDialog d=app.dialog(name,box).setNegativeButton(L10n.t("取消"),null)
                    .setPositiveButton(L10n.t("確定"),null).show();
            d.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
                if(!live()){d.dismiss();return;}
                String value=field.getText().toString().trim();
                if(value.isEmpty()){field.setError(L10n.t("請輸入名稱"));return;}
                if(Workspace.command(doc,op,0,value)){d.dismiss();finish(true);}
                else app.notice(L10n.t("無法使用此名稱"));
            });
        });
    }
    private Button target(String title,int command){
        return key(title+"…",()->{
            int count=layersCount();
            java.util.ArrayList<Integer> indexes=new java.util.ArrayList<>();
            java.util.ArrayList<String> names=new java.util.ArrayList<>();
            for(int index=count-1;index>=0;index--){
                if(command==205 && (Workspace.layerState(doc,index)&32)==0)continue;
                indexes.add(index);names.add((index+1)+"   "+Workspace.layerName(doc,index));
            }
            if(indexes.isEmpty()){app.notice(L10n.t("請先建立資料夾"));return;}
            new AlertDialog.Builder(app).setTitle(title).setItems(names.toArray(new String[0]),
                    (d,i)->command(command,indexes.get(i))).setNegativeButton(L10n.t("取消"),null).show();
        });
    }
    private final String[] GROUPS={
            L10n.t("圖層"),L10n.t("選區"),L10n.t("畫筆"),L10n.t("向量"),L10n.t("圖形"),L10n.t("漫畫"),
            L10n.t("文字"),L10n.t("清稿"),L10n.t("鋪色"),L10n.t("調色"),L10n.t("濾鏡"),L10n.t("構圖")};
    private void select(int page){
        if(!live())return;
        app.getSharedPreferences("hand",0).edit().putInt("tools.category",page).apply();
        for(int i=0;i<tabs.length;i++){
            tint(tabs[i],page==i?ACTIVE:BG,page==i?BG:MUTED);
            tabs[i].setSelected(page==i);
        }
        body.removeAllViews();
        switch(page){
            case 0:layers();break;
            case 1:selections();break;
            case 2:brush();break;
            case 3:vector();break;
            case 4:shapes();break;
            case 5:comic();break;
            case 6:lettering();break;
            case 7:cleanup();break;
            case 8:flats();break;
            case 9:adjustments();break;
            case 10:filters();break;
            case 11:composition();break;
        }
        scroll.post(()->scroll.scrollTo(0,0));
    }
    private void layers(){
        String name=Workspace.layerName(doc,Bridge.info(doc,3));
        heading((L10n.t("目前圖層 ·") + " ")+name);
        group(rename(L10n.t("重新命名"),200,name),action(info(208)!=0?L10n.t("解除位置鎖定"):L10n.t("鎖定位置"),208),
                action(info(239)!=0?L10n.t("取消草稿層"):L10n.t("設為草稿層"),239),action(L10n.t("新增純色圖層"),209));
        heading(L10n.t("資料夾與合併"));
        group(rename(L10n.t("建立資料夾"),201,L10n.t("資料夾")),needs(action(L10n.t("解除群組"),202),info(200)!=0),
                action(L10n.t("空白資料夾"),203),needs(action(L10n.t("移出資料夾"),204),info(201)!=0),
                target(L10n.t("移入資料夾"),205),confirm(L10n.t("向下合併"),206),
                action(L10n.t("合併可見至新層"),207),range(L10n.t("解析度"),246,1,9600,Math.max(1,info(246))," dpi"));
        group(action(L10n.t("移至最上方"),237),action(L10n.t("移至最下方"),238));
        boolean mask=info(210)!=0;
        heading(mask?(info(212)==1?L10n.t("編輯蒙版"):L10n.t("編輯圖層像素")):L10n.t("圖層蒙版"));
        if(mask){
            group(action(info(212)!=0?L10n.t("返回像素"):L10n.t("編輯蒙版"),212),action(info(213)!=0?L10n.t("停用蒙版"):L10n.t("啟用蒙版"),213),
                    action(info(214)!=0?L10n.t("解除連動"):L10n.t("連動蒙版"),214),action(L10n.t("反轉蒙版"),215),
                    action(L10n.t("蒙版轉選區"),216),confirm(L10n.t("套用蒙版"),217),confirm(L10n.t("移除蒙版"),218));
        }else if(selected())group(action(L10n.t("顯示選區"),210),action(L10n.t("隱藏選區"),211));
        else group(action(L10n.t("全部顯示"),210),action(L10n.t("全部隱藏"),211));
    }
    private void selections(){
        boolean has=selected();
        heading(L10n.t("載入與保存"));
        group(action(L10n.t("取圖層不透明區"),219),needs(action(L10n.t("重新選取"),220),info(220)!=0),
                needs(action(L10n.t("儲存選區"),226),has),needs(action(L10n.t("還原選區"),227),info(227)!=0));
        heading(L10n.t("選區邊緣"));
        group(needs(range(L10n.t("平滑"),221,1,64,2," px"),has),needs(range(L10n.t("邊界"),222,1,128,3," px"),has),
                needs(range(L10n.t("描邊"),223,1,128,3," px"),has),key(L10n.t("色域選取…"),this::colorSelection));
        group(needs(confirm(L10n.t("清除選區外"),224),has),needs(action(L10n.t("填滿選區外"),225),has),
                needs(confirm(L10n.t("清除選區內"),228),has));
        heading(L10n.t("剪貼簿"));
        group(action(L10n.t("複製"),230),action(L10n.t("複製合併"),231),action(L10n.t("剪下"),232),
                needs(action(L10n.t("貼上為新層"),233),info(233)!=0),needs(action(L10n.t("清除剪貼簿"),234),info(233)!=0));
    }
    private void colorSelection(){
        LinearLayout editor=app.panel();
        int[] state={info(40),info(41),info(42)};
        app.options(editor,new String[]{L10n.t("重選"),L10n.t("加選"),L10n.t("減選"),L10n.t("交集")},state[0],n->state[0]=n);
        app.options(editor,new String[]{L10n.t("目前圖層"),L10n.t("全部可見"),L10n.t("參照圖層")},state[2],n->state[2]=n);
        app.range(editor,L10n.t("前景色容許值"),0,255,state[1],"",n->state[1]=n);
        app.dialog(L10n.t("色域選取"),editor).setNegativeButton(L10n.t("取消"),null)
                .setPositiveButton(L10n.t("選取"),(d,i)->{
                    if(config(40,state[0]) && config(41,state[1]) && config(42,state[2]))command(229,0);
                }).show();
    }
    private void control(String label,int op,int min,int max,String unit){
        int value=info(op);
        TextView caption=app.label(body,"");
        SeekBar bar=new SeekBar(app);
        bar.setMax(max-min+1);bar.setContentDescription(label);
        bar.setProgress(value==1000?0:value-min+1);
        Studio.Slider events=new Studio.Slider(){
            public void onProgressChanged(SeekBar slider,int progress,boolean user){
                int n=progress==0?-1:progress+min-1;
                caption.setText(label+"    "+(n==-1?L10n.t("預設"):n+unit));
                if(user)config(op,n);
            }
        };
        bar.setOnSeekBarChangeListener(events);
        events.onProgressChanged(bar,bar.getProgress(),false);
        body.addView(bar,-1,app.dp(44));
    }
    private void brush(){
        heading(L10n.t("筆尖 · 滑到最左側恢復預設"));
        group(tool(L10n.t("返回畫筆"),0),action(L10n.t("還原筆刷設定"),420));
        control(L10n.t("間距"),400,1,100,"%");
        control(L10n.t("硬度"),401,0,100,"%");
        control(L10n.t("最小筆徑"),402,0,100,"%");
        control(L10n.t("濃度筆壓"),403,0,100,"%");
        control(L10n.t("筆壓曲線 ×100"),404,10,500,"");
        control(L10n.t("扁平比"),405,5,100,"%");
        control(L10n.t("角度"),406,0,359,"°");
        choices(L10n.t("抗鋸齒"),407,L10n.t("無"),L10n.t("弱"),L10n.t("中"),L10n.t("強"));
        choices(L10n.t("疊色"),408,L10n.t("關"),L10n.t("開"));
        control(L10n.t("紙紋"),409,0,100,"%");
        control(L10n.t("水彩邊界"),410,0,16," px");
        choices(L10n.t("感應傾斜"),411,L10n.t("關"),L10n.t("開"));
    }
    private void vector(){
        boolean vector=info(260)!=0;
        heading(vector?(L10n.t("向量線 ·") + " ")+info(261)+(" " + L10n.t("條")):L10n.t("目前圖層不是向量層"));
        group(key(L10n.t("新增向量圖層"),()->{
            boolean ok=Workspace.command(doc,260,0,L10n.t("向量線稿"));
            finish(ok);if(ok)app.chooseWorkspaceTool(0,L10n.t("畫筆"));
        }),needs(confirm(L10n.t("點陣化"),261),vector));
        if(!vector)return;
        group(tool(L10n.t("捏線"),12),tool(L10n.t("局部修正"),13),tool(L10n.t("點線換色"),14),tool(L10n.t("簡化控制點"),15));
        slider(L10n.t("修正半徑"),262,1,256," px");
        choices(L10n.t("局部修正"),263,L10n.t("加粗"),L10n.t("變細"),L10n.t("平滑"),L10n.t("銳化"),L10n.t("擦除"));
        choices(L10n.t("向量橡皮擦"),266,L10n.t("局部"),L10n.t("至交點"),L10n.t("整線"));
        heading(L10n.t("整層換筆尖"));
        group(action(L10n.t("圓筆尖"),264,0),action(L10n.t("平筆尖"),264,1),action(L10n.t("鉛筆"),264,2),action(L10n.t("噴槍"),264,3));
        group(range(L10n.t("整層線寬"),265,10,400,125,"%"));
    }
    private void shapes(){
        heading(L10n.t("圖形"));
        group(tool(L10n.t("直線"),8),tool(L10n.t("矩形"),9),tool(L10n.t("橢圓"),10));
        slider(L10n.t("線寬"),340,1,256," px");
        slider(L10n.t("不透明度"),350,1,255," / 255");
        choices(L10n.t("圖形樣式"),341,L10n.t("外框"),L10n.t("填滿"));
        choices(L10n.t("漸層"),343,L10n.t("線性"),L10n.t("放射"));
        Button end=key(L10n.t("以現色設為末色"),()->{
            if(config(342,Bridge.color(doc,1)&0xffffff))select(4);
        });
        Studio.swatch(end,info(342));
        group(end,tool(L10n.t("拖曳漸層"),11));
    }
    private void comic(){
        heading(L10n.t("漫畫框"));
        group(tool(L10n.t("新增框線"),20),tool(L10n.t("拖曳分格"),21),confirm(L10n.t("移除最後分格"),351),action(L10n.t("遮罩下層"),353));
        slider(L10n.t("框線寬度"),340,1,256," px");
        slider(L10n.t("分格間距"),344,0,256," px");
        choices(L10n.t("對話框"),345,L10n.t("橢圓"),L10n.t("圓角"),L10n.t("爆炸"));
        choices(L10n.t("白底"),346,L10n.t("關"),L10n.t("開"));
        group(tool(L10n.t("對話框"),22),tool(L10n.t("新增尾巴"),23),confirm(L10n.t("移除尾巴"),352));
        choices(L10n.t("效果線"),347,L10n.t("集中線"),L10n.t("速度線"));
        slider(L10n.t("線數"),348,2,512,"");
        slider(L10n.t("速度線跨度"),349,1,4096," px");
        group(tool(L10n.t("拖曳效果線"),24));
    }
    private void cleanup(){
        heading(L10n.t("智慧清稿"));
        group(tool(L10n.t("智慧清稿"),Board.CLEAN),tool(L10n.t("返回畫筆"),0));
        slider(L10n.t("修稿筆徑"),379,1,256," px");
        slider(L10n.t("局部強度"),392,1,100,"%");
    }
    private void flats(){
        boolean exists=info(380)!=0;
        heading(L10n.t("底色"));
        group(action(L10n.t("從線稿新增底色層"),380),needs(action(L10n.t("返回線稿"),381),exists));
        if(!exists)return;
        slider(L10n.t("封閉間隙"),382,0,12," px");
        slider(L10n.t("修邊"),383,0,6," px");
        heading((L10n.t("參照線稿 · 圖層") + " ")+info(381));
        group(target(L10n.t("指定線稿"),390),action(info(391)!=0?L10n.t("隱藏提示與分界"):L10n.t("顯示提示與分界"),391,info(391)==0?1:0));
        choices(L10n.t("隱形分界"),385,L10n.t("繪製"),L10n.t("擦除"));
        slider(L10n.t("分界筆徑"),379,1,256," px");
        group(tool(L10n.t("分界筆"),27),confirm(L10n.t("清空分界"),384));
        choices(L10n.t("智慧鋪色"),386,L10n.t("連續填色"),L10n.t("圈選"),L10n.t("提示色"),L10n.t("透明提示"));
        group(tool(L10n.t("鋪色筆"),28),action(L10n.t("依提示重填"),387),confirm(L10n.t("清除提示"),388),
                needs(action(L10n.t("選區填色"),389),selected()));
    }
    private void adjustments(){
        adjustmentSection("tone");
    }
    private void filters(){
        adjustmentSection("liquify");
        adjustmentSection("filters");
    }

    private void adjustmentSection(String section){
        try{
            org.json.JSONArray groups=new org.json.JSONArray(Workspace.filterSchema());
            for(int n=0;n<groups.length();n++){
                org.json.JSONObject page=groups.getJSONObject(n);
                if(!section.equals(page.getString("section")))continue;
                heading(page.getString("title"));
                org.json.JSONArray items=page.getJSONArray("items");
                java.util.ArrayList<Button> buttons=new java.util.ArrayList<>();
                for(int i=0;i<items.length();i++){
                    org.json.JSONObject item=items.getJSONObject(i);
                    String title=item.getString("title"),kind=item.getString("kind");
                    int op=item.getInt("op");
                    if(("setting".equals(kind)||"choice".equals(kind))&&!buttons.isEmpty()){
                        group(buttons.toArray(new Button[0]));
                        buttons.clear();
                    }
                    switch(kind){
                        case "tool":buttons.add(tool(title,op));break;
                        case "command":buttons.add(action(title,op));break;
                        case "choice":{
                            org.json.JSONArray options=item.getJSONArray("options");
                            String[] names=new String[options.length()];
                            for(int j=0;j<names.length;j++)names[j]=options.getString(j);
                            choices(title,op,names);
                            break;
                        }
                        case "setting":case "number":{
                            org.json.JSONObject field=item.getJSONArray("fields").getJSONObject(0);
                            int min=field.getInt("min"),max=field.getInt("max");
                            String unit=item.getString("unit");
                            if("setting".equals(kind))slider(title,op,min,max,unit);
                            else buttons.add(range(title,op,min,max,field.getInt("initial"),unit));
                            break;
                        }
                        case "dialog":{
                            org.json.JSONArray fields=item.getJSONArray("fields");
                            buttons.add(key(title+"…",()->adjustmentDialog(title,op,fields)));
                            break;
                        }
                    }
                }
                if(!buttons.isEmpty())group(buttons.toArray(new Button[0]));
            }
        }catch(org.json.JSONException error){app.notice(L10n.t("無法使用此設定"));}
    }

    // Keep changes local until Apply. The order is the desktop command order,
    // including any final blend amount, so one dialog creates one history edit.
    private void adjustmentDialog(String title,int op,org.json.JSONArray fields){
        int count=fields.length();
        if(count<1||count>8)return;
        LinearLayout editor=app.panel();
        EditText[] edits=new EditText[count];
        int[] low=new int[count],high=new int[count];
        try{
            for(int i=0;i<count;i++){
                org.json.JSONObject field=fields.getJSONObject(i);
                String label=field.getString("title");
                int min=low[i]=field.getInt("min"),max=high[i]=field.getInt("max");
                int value=field.getInt("initial");
                LinearLayout line=row(editor);
                TextView caption=new TextView(app);
                caption.setTextColor(FG);caption.setTextSize(14);
                caption.setText(label+"   "+min+" … "+max);
                line.addView(caption,new LinearLayout.LayoutParams(0,-2,1));
                EditText box=edits[i]=new EditText(app);
                box.setSingleLine();
                box.setContentDescription(label);
                box.setSelectAllOnFocus(true);
                box.setInputType(InputType.TYPE_CLASS_NUMBER|(min<0?InputType.TYPE_NUMBER_FLAG_SIGNED:0));
                box.setText(String.valueOf(value));
                line.addView(box,app.dp(86),-2);
                SeekBar bar=new SeekBar(app);
                bar.setMax(max-min);bar.setProgress(value-min);
                bar.setContentDescription(label);
                bar.setOnSeekBarChangeListener(new Studio.Slider(){
                    public void onProgressChanged(SeekBar b,int progress,boolean user){
                        if(user)box.setText(String.valueOf(progress+min));
                    }
                });
                box.addTextChangedListener(new android.text.TextWatcher(){
                    public void beforeTextChanged(CharSequence s,int start,int count,int after){}
                    public void onTextChanged(CharSequence s,int start,int before,int count){}
                    public void afterTextChanged(android.text.Editable s){
                        try{
                            int v=Integer.parseInt(s.toString());
                            if(v>=min&&v<=max)bar.setProgress(v-min);
                        }catch(NumberFormatException ignored){}
                    }
                });
                editor.addView(bar,-1,app.dp(42));
            }
        }catch(org.json.JSONException error){app.notice(L10n.t("無法使用此設定"));return;}
        AlertDialog panel=app.dialog(title,editor).setNegativeButton(L10n.t("取消"),null)
                .setPositiveButton(L10n.t("套用"),null).show();
        panel.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!live()){panel.dismiss();return;}
            StringBuilder values=new StringBuilder();
            for(int i=0;i<count;i++){
                try{
                    int n=Integer.parseInt(edits[i].getText().toString().trim());
                    if(n>=low[i]&&n<=high[i]){
                        if(i>0)values.append(' ');
                        values.append(n);
                        continue;
                    }
                }catch(NumberFormatException ignored){}
                edits[i].setError(L10n.t("範圍")+" "+low[i]+" … "+high[i]);
                edits[i].requestFocus();
                return;
            }
            boolean ok=Workspace.command(doc,op,0,values.toString());
            if(ok)panel.dismiss();
            finish(ok);
        });
    }
    private void lettering(){
        boolean active=info(472)!=0;
        heading(L10n.t("文字圖層"));
        group(key(L10n.t("新增文字…"),()->textEditor(false)),needs(key(L10n.t("修改目前文字…"),()->textEditor(true)),active),
            tool(L10n.t("點選文字"),30),needs(tool(L10n.t("移動文字"),29),active));
        if(active){
            String text=Workspace.textContent(doc);
            TextView sample=app.label(body,text);sample.setMaxLines(3);
            sample.setEllipsize(android.text.TextUtils.TruncateAt.END);
            group(confirm(L10n.t("文字點陣化"),472));
        }
    }
    private EditText input(LinearLayout root,String text,String hint,int limit){
        EditText field=new EditText(app);
        field.setFilters(new InputFilter[]{new InputFilter.LengthFilter(limit)});
        field.setMaxLines(6);
        field.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        field.setHint(hint);field.setText(text);field.setSelection(field.length());
        root.addView(field,-1,-2);
        return field;
    }
    private static native int[] typePlan(String text,int[] options,android.graphics.Paint paint);
    private static native String typeFamily(long doc);
    private EditText typeNumber(LinearLayout box,String name,int initial){
        app.label(box,name);
        EditText value=new EditText(app);
        value.setInputType(InputType.TYPE_CLASS_NUMBER);
        value.setText(String.valueOf(initial));value.setSelectAllOnFocus(true);
        box.addView(value,-1,-2);
        return value;
    }
    private void textEditor(boolean replace){
        LinearLayout box=app.panel();
        EditText field=input(box,replace?Workspace.textContent(doc):"",L10n.t("輸入文字"),8192);
        int initial=info(replace?473:470);
        EditText size=typeNumber(box,L10n.t("字級 · px"),Math.max(4,initial));
        EditText leading=typeNumber(box,L10n.t("行距 %"),replace?info(475):125);
        EditText wrap=typeNumber(box,L10n.t("換行寬度 px"),replace?info(476):0);
        int[] align={replace?info(477):0};
        app.options(box,new String[]{L10n.t("左對齊"),L10n.t("置中"),L10n.t("右對齊")},align[0],n->align[0]=n);
        boolean[] bold={info(replace?474:471)!=0};
        app.options(box,new String[]{L10n.t("一般"),L10n.t("粗體")},bold[0]?1:0,n->bold[0]=n==1);
        android.widget.CheckBox italic=new android.widget.CheckBox(app);
        italic.setText(L10n.t("斜體"));italic.setChecked(replace&&info(478)!=0);box.addView(italic);
        final String family=replace?typeFamily(doc):"sans-serif";
        AlertDialog editor=app.dialog(replace?L10n.t("修改文字"):L10n.t("新增文字"),box)
                .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("套用"),null).show();
        editor.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!live()){editor.dismiss();return;}
            String value=field.getText().toString();
            if(value.trim().isEmpty()){field.setError(L10n.t("請輸入文字"));return;}
            int px;
            try{px=Integer.parseInt(size.getText().toString());}
            catch(NumberFormatException ex){px=0;}
            if(px<4||px>1024){size.setError(L10n.t("字級範圍 4–1024 px"));return;}
            try{
                int line=Integer.parseInt(leading.getText().toString());
                int width=Integer.parseInt(wrap.getText().toString());
                if(line<50||line>400){leading.setError("50–400 %");return;}
                if(width<0||width>32000){wrap.setError("0–32000 px");return;}
                if(place(value,px,bold[0],replace,line,width,align[0],italic.isChecked(),family)){
                    editor.dismiss();finish(true);
                }
                else app.notice(L10n.t("無法置入，請確認圖層、字級和文字範圍"));
            }catch(OutOfMemoryError|IllegalArgumentException problem){
                app.notice(L10n.t("文字範圍太大，請縮小字級或分段輸入"));
            }
        });
    }
    private boolean place(String text,int px,boolean bold,boolean replace,int line,int wrap,int align,
                          boolean italic,String family){
        android.text.TextPaint paint=new android.text.TextPaint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        paint.setColor(Color.WHITE);paint.setTextSize(px);
        paint.setTypeface(Typeface.create(family,(bold?Typeface.BOLD:0)|(italic?Typeface.ITALIC:0)));
        android.graphics.Paint.FontMetricsInt metrics=paint.getFontMetricsInt();
        int[] plan=typePlan(text,new int[]{px,line,wrap,align,-metrics.ascent,
                metrics.descent-metrics.ascent,replace?info(479):0},paint);
        if(plan==null)return false;
        int w=plan[0],h=plan[1];
        android.graphics.Bitmap bitmap=android.graphics.Bitmap.createBitmap(w,h,android.graphics.Bitmap.Config.ARGB_8888);
        try{
            android.graphics.Canvas canvas=new android.graphics.Canvas(bitmap);
            int cursor=3;
            for(int i=0;i<plan[2];i++){
                int x=plan[cursor++],base=plan[cursor++],n=plan[cursor++];
                char[] units=new char[n];
                for(int j=0;j<n;j++)units[j]=(char)plan[cursor++];
                canvas.drawText(new String(units),x,base,paint);
            }
            java.nio.ByteBuffer bytes=java.nio.ByteBuffer.allocateDirect(w*h*4);
            bitmap.copyPixelsToBuffer(bytes);bytes.rewind();
            // Text uses coverage only. Rust applies the working-space foreground.
            return Workspace.command(doc,470,px,family) && Workspace.action(doc,471,bold?1:0)
                    && Workspace.action(doc,replace?474:473,0)
                    && Workspace.command(doc,475,line,wrap+" "+align+" "+(italic?1:0))
                    && Workspace.placeRgba(doc,bytes,w,h,Integer.MIN_VALUE,Integer.MIN_VALUE,text);
        }finally{bitmap.recycle();}
    }
    private String prompt="";
    private int candidate(){return info(442);}
    private void composition(){
        boolean values=info(456)!=0&&info(430)>0;
        heading(values?L10n.t("明暗小稿"):info(430)==0||info(438)==1?L10n.t("構圖提案 · MiniLM + DDIM"):L10n.t("構圖提案 · 本機規則"));
        EditText text=input(body,prompt,L10n.t("例：女孩向鏡頭比耶，低角度，逆光"),320);
        group(key(L10n.t("三張構圖"),()->propose(text,430,3)),key(L10n.t("四張構圖"),()->propose(text,430,4)));
        int count=Math.max(0,Math.min(4,info(430)));
        if(count>0){
            Button studies=key(L10n.t("構圖與明暗小稿"),()->{
                prompt=text.getText().toString();openStudies();
            });
            body.addView(studies,-1,app.dp(46));
            LinearLayout previews=new LinearLayout(app);
            previews.setOrientation(LinearLayout.VERTICAL);
            body.addView(previews,-1,-2);
            LinearLayout line=null;
            for(int i=0;i<count;i++){
                final int index=i;
                if(i%2==0)line=row(previews);
                android.widget.ImageButton b=new android.widget.ImageButton(app);
                b.setPadding(app.dp(3),app.dp(3),app.dp(3),app.dp(3));
                b.setBackgroundColor(candidate()==index?ACTIVE:FACE);
                b.setScaleType(android.widget.ImageView.ScaleType.FIT_CENTER);
                java.nio.ByteBuffer data=java.nio.ByteBuffer.allocateDirect(512*384*4);
                if(Workspace.preview(doc,i,data,512,384)){
                    android.graphics.Bitmap frame=android.graphics.Bitmap.createBitmap(512,384,
                            android.graphics.Bitmap.Config.ARGB_8888);
                    data.rewind();frame.copyPixelsFromBuffer(data);b.setImageBitmap(frame);
                }else {b.setEnabled(false);}
                b.setContentDescription((L10n.t("構圖") + " ")+(i+1));
                b.setSelected(candidate()==index);
                b.setOnClickListener(v->{
                    if(!live())return;
                    if(!Workspace.action(doc,442,index))return;
                    for(int j=0;j<count;j++){
                        LinearLayout r=(LinearLayout)previews.getChildAt(j/2);
                        View pic=r.getChildAt(j%2);
                        pic.setBackgroundColor(j==candidate()?ACTIVE:FACE);
                        pic.setSelected(j==candidate());
                    }
                });
                LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,app.dp(105),1);
                int margin=app.dp(2);lp.setMargins(margin,margin,margin,margin);
                line.addView(b,lp);
            }
            app.options(body,PoseRunner.choices(435),info(435),n->{
                prompt=text.getText().toString();
                if(config(435,n))select(11);
            });
            if(values)group(key(L10n.t("插入明暗稿"),()->command(433,candidate())),
                    key(L10n.t("清除候選"),()->propose(text,434,0)));
            else group(key(L10n.t("插入 3D 參照"),()->command(431,candidate())),
                    key(L10n.t("插入明暗稿"),()->command(433,candidate())),
                    key(L10n.t("固定姿勢換光"),()->propose(text,432,candidate())),
                    key(L10n.t("清除候選"),()->propose(text,434,0)));
        }
        if(values)return;
        heading(L10n.t("文字微調"));
        EditText edit=input(body,"",L10n.t("例：改成逆光"),320);
        group(needs(key(L10n.t("修改候選"),()->{
            prompt=text.getText().toString();propose(edit,436,candidate());
        }),count>0),needs(key(L10n.t("調整目前人偶"),()->{
            String change=edit.getText().toString().trim();
            if(change.isEmpty()){edit.setError(L10n.t("請輸入修改內容"));return;}
            dialog.dismiss();app.drafting.adjust(change);
        }),info(1661)!=0));
    }
    private void openStudies(){
        if(!live()||!dialog.isShowing())return;
        ValueEditor.open(app,()->{if(live()&&dialog.isShowing())select(11);},()->finish(true));
    }
    private void propose(EditText field,int op,int n){
        if(info(448)!=0 && (op==430||op==432||op==434||op==436)){
            new AlertDialog.Builder(app).setTitle(L10n.t("替換目前的明暗小稿？"))
                    .setMessage(L10n.t("未插入畫布的加筆會遺失。"))
                    .setPositiveButton(L10n.t("繼續"),(d,k)->{if(live())confirmed(field,op,n);})
                    .setNegativeButton(L10n.t("取消"),null).show();
        }else confirmed(field,op,n);
    }
    private void confirmed(EditText field,int op,int n){
        String text=field.getText().toString().trim();
        if(op!=436)prompt=text;
        if((op==430||op==436)&&text.isEmpty()){field.setError(L10n.t("請輸入描述"));return;}
        if(op==430){
            PoseRunner.run(app,dialog,text,n,loaded->{
                if(loaded){
                    select(11);openStudies();
                }else app.notice(L10n.t("無法更新構圖，請檢查描述或候選"));
            });
            return;
        }
        if(Workspace.command(doc,op,n,op==436?text:"")){
            select(11);
        }else app.notice(L10n.t("無法更新構圖，請檢查描述或候選"));
    }
}
