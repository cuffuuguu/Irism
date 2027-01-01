package studio.irism.experimental;

import android.app.AlertDialog;
import android.app.Dialog;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.text.*;
import android.view.*;
import android.view.inputmethod.InputMethodManager;
import android.widget.*;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import org.json.*;

/** The native catalog owns labels, constraints, command ids and visibility.
 * The mobile panel owns input layout and asks before discarding a draft. */
final class WorkspacePanel {
    // Stable controller ABI from panels.h. A slot identifies the exact
    // translated row, including the active variant of a repeated operation.
    private static native int state(long session,int slot);
    private static native int dispatch(long session,int slot,int value,byte[] text);
    private static native boolean leave(long session,boolean confirmed);
    private static final int ROW_VISIBLE=1,CONTINUOUS=2,HAS_PREVIEW=4,SWATCH=8,
            LAUNCH=16,DRAFT=32,READY=128,CLOSE=256,APPLY=512,DISABLED=1024;
    private static final int SUCCESS=1,BUCKET=4;
    private static final int BG=0xff1c1e22, PANEL=0xff24272c,
            KEY=0xff353940, LINE=0xff3c4148, ON=0xff375b64, MINT=Studio.MINT,
            INK=Studio.TEXT, DIM=Studio.DIM;
    private final Studio app;
    private final long doc;
    private final Dialog dialog;
    private final LinearLayout root,split,menu,controls,detail,categoryRow;
    private final ScrollView listScroll,editorScroll;
    private final Button back;
    private final TextView title;
    private boolean wide,closed;
    private int dp(int n){return app.dp(n);}
    private boolean live(){return !closed && app.alive() && doc==app.doc;}
    private LinearLayout box(boolean vertical,int bg){
        LinearLayout b=new LinearLayout(app);
        b.setOrientation(vertical?LinearLayout.VERTICAL:LinearLayout.HORIZONTAL);
        b.setGravity(vertical?Gravity.START:Gravity.CENTER_VERTICAL);
        b.setBackgroundColor(bg);
        return b;
    }
    private LinearLayout row(LinearLayout parent,int bg){
        LinearLayout r=box(false,bg);
        parent.addView(r,-1,-2);
        return r;
    }
    private void stretch(LinearLayout p,View v){
        p.addView(v,new LinearLayout.LayoutParams(0,-2,1));
    }
    private void fill(LinearLayout p,View v){
        p.addView(v,new LinearLayout.LayoutParams(-1,0,1));
    }
    private TextView label(String value,int size,int color){
        TextView t=new TextView(app);
        t.setText(value);t.setTextSize(size);t.setTextColor(color);
        t.setPadding(dp(10),dp(8),dp(10),dp(8));
        t.setGravity(Gravity.CENTER_VERTICAL);
        return t;
    }
    private void tint(Button b,int bg,int fg){
        GradientDrawable g=new GradientDrawable();g.setColor(bg);g.setCornerRadius(dp(4));
        b.setBackground(g);b.setTextColor(fg);
    }
    private Button key(String text,Runnable action){
        Button b=new Button(app);
        b.setMinWidth(dp(44));b.setMinimumWidth(dp(44));
        b.setMinHeight(dp(44));b.setMinimumHeight(dp(44));
        b.setAllCaps(false);b.setTextSize(14);b.setText(text);
        b.setPadding(dp(10),dp(7),dp(10),dp(7));
        tint(b,KEY,INK);
        b.setOnClickListener(v->{if(live())action.run();});
        return b;
    }
    private void hideKeys(){
        InputMethodManager ime=app.getSystemService(InputMethodManager.class);
        if(ime!=null)ime.hideSoftInputFromWindow(root.getWindowToken(),0);
        root.requestFocus();
    }
    private void close(){
        if(closed)return;
        closed=true;
        dialog.dismiss();
    }
    private void start(){
        dialog.setContentView(root);
        Window window=dialog.getWindow();
        window.setStatusBarColor(BG);window.setNavigationBarColor(BG);
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
                |WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
        if(Build.VERSION.SDK_INT>=30)window.setDecorFitsSystemWindows(false);
        else root.setFitsSystemWindows(true);
        dialog.setCanceledOnTouchOutside(false);
        dialog.setOnDismissListener(d->{
            if(live()){preview.abort();leave(doc,false);}
            closed=true;
        });
        dialog.show();
        window.setLayout(-1,-1);
        root.requestApplyInsets();
    }
    private final EditText query;
    private final HorizontalScrollView strip;
    private WorkspacePanel(Studio app,List<Group> data){
        groups=data;
        this.app=app;
        this.doc=app.doc;
        dialog=new Dialog(app,android.R.style.Theme_Material_NoActionBar){
            @Override public void cancel(){dismissPanel();}
        };
        root=box(true,BG);
        root.setFocusableInTouchMode(true);
        root.setOnApplyWindowInsetsListener((v,insets)->{
            if(Build.VERSION.SDK_INT>=30){
                Insets i=insets.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout()
                        |WindowInsets.Type.ime());
                v.setPadding(i.left,i.top,i.right,i.bottom);
            }else v.setPadding(insets.getSystemWindowInsetLeft(),insets.getSystemWindowInsetTop(),
                    insets.getSystemWindowInsetRight(),insets.getSystemWindowInsetBottom());
            return insets;
        });
        LinearLayout top=row(root,BG);
        top.setPadding(dp(6),dp(3),dp(6),dp(3));
        back=key(L10n.t("完成"),this::dismissPanel);
        tint(back,BG,MINT);
        back.setTextSize(14);
        title=label(L10n.t("進階工具"),16,INK);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setMaxLines(2);title.setEllipsize(TextUtils.TruncateAt.END);
        stretch(top,title);
        top.addView(back);
        strip=new HorizontalScrollView(app);
        strip.setHorizontalScrollBarEnabled(false);strip.setBackgroundColor(PANEL);
        strip.setHorizontalFadingEdgeEnabled(true);strip.setFadingEdgeLength(dp(12));
        categoryRow=box(false,PANEL);
        strip.addView(categoryRow);root.addView(strip,-1,-2);
        split=box(false,BG);
        fill(root,split);
        menu=box(true,PANEL);
        listScroll=new ScrollView(app);
        query=new EditText(app);
        query.setSingleLine();query.setHint(L10n.t("工具"));
        query.setTextSize(15);query.setTextColor(INK);query.setHintTextColor(DIM);
        query.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        query.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH);
        query.setOnEditorActionListener((v,action,event)->{hideKeys();return true;});
        query.addTextChangedListener(new TextWatcher(){
            public void beforeTextChanged(CharSequence text,int start,int count,int after){}
            public void onTextChanged(CharSequence text,int start,int before,int count){}
            public void afterTextChanged(Editable text){if(live())list();}
        });
        menu.addView(query,-1,dp(48));
        fill(menu,listScroll);
        split.addView(menu);
        detail=box(true,BG);
        preview=new Preview();
        detail.addView(preview);
        editorScroll=new ScrollView(app);
        controls=box(true,BG);
        controls.setPadding(dp(10),dp(8),dp(10),dp(18));
        editorScroll.addView(controls);
        detail.addView(editorScroll);
        split.addView(detail,new LinearLayout.LayoutParams(0,-1,1));
        root.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob)->{
            if(r-l!=or-ol || b-t!=ob-ot)layout(r-l-root.getPaddingLeft()-root.getPaddingRight(),
                    b-t-root.getPaddingTop()-root.getPaddingBottom());
        });
        root.requestFocus();
    }

    private static final class Item {
        final int slot,op,arg,min,max,step,preview;
        final String title,kind;
        final String[] options;
        Item(JSONObject row) throws JSONException {
            slot=row.getInt("slot");
            op=row.getInt("op");arg=row.optInt("arg",0);
            title=row.getString("title");kind=row.getString("kind");
            min=row.optInt("min",0);max=row.optInt("max",100);
            step=Math.max(1,row.optInt("step",1));
            preview=row.optInt("preview",0);
            JSONArray list=row.optJSONArray("options");
            options=new String[list==null?0:list.length()];
            for(int i=0;i<options.length;i++)options[i]=list.getString(i);
        }
        boolean visible(long doc){return (state(doc,slot)&ROW_VISIBLE)!=0;}
    }
    private static final class Group {
        final String name;
        final List<Item> items=new ArrayList<>();
        Group(String name){this.name=name;}
        boolean available(long doc){
            for(Item item:items)if(item.visible(doc))return true;
            return false;
        }
        boolean match(String text){
            if(text.isEmpty() || name.toLowerCase(Locale.ROOT).contains(text))return true;
            for(Item item:items)if(item.title.toLowerCase(Locale.ROOT).contains(text))return true;
            return false;
        }
    }
    private static String cached;
    private static List<Group> catalog;
    private static synchronized List<Group> schema(){
        String json=Workspace.schema();
        if(json==null || json.isEmpty())return java.util.Collections.emptyList();
        if(json.equals(cached))return catalog;
        java.util.LinkedHashMap<String,Group> map=new java.util.LinkedHashMap<>();
        try{
            JSONArray data=new JSONArray(json);
            for(int i=0;i<data.length();i++){
                JSONObject row=data.getJSONObject(i);
                String name=row.getString("group");
                Group group=map.computeIfAbsent(name,Group::new);
                Item item=new Item(row);
                group.items.add(item);
            }
        }catch(JSONException ex){
            android.util.Log.e("Irism","Invalid workspace catalog",ex);
            return java.util.Collections.emptyList();
        }
        cached=json;
        catalog=new ArrayList<>(map.values());
        return catalog;
    }
    static String[] labels(int op){
        for(Group group:schema())for(Item item:group.items){
            if(item.op==op && item.options.length>0)return item.options.clone();
        }
        return new String[0];
    }
    private final List<Group> groups;
    private Group current;
    private final Preview preview;
    private TextView swatch;
    private int width,height;
    static void show(Studio app){
        if(!app.ready() || (state(app.doc,0)&READY)==0)return;
        List<Group> groups=schema();
        if(groups.isEmpty()){
            app.notice(L10n.t("目前工具無法套用這項設定"));return;
        }
        WorkspacePanel panel=new WorkspacePanel(app,groups);
        int index=app.getSharedPreferences("hand",0).getInt("workspace.panel",0);
        if(index>=0 && index<groups.size() && groups.get(index).available(app.doc))
            panel.current=groups.get(index);
        if((state(app.doc,0)&DRAFT)!=0){
            // A system dismissal can leave a protected session alive.
            // Resume it instead of opening a different, unusable group.
            resume: for(Group group:groups)for(Item item:group.items){
                if((state(app.doc,item.slot)&HAS_PREVIEW)!=0){
                    panel.current=group;
                    break resume;
                }
            }
        }
        panel.layout(app.dp(app.getResources().getConfiguration().screenWidthDp),
                app.dp(app.getResources().getConfiguration().screenHeightDp));
        panel.refresh(false);
        if(!panel.closed)panel.start();
    }
    private void requestLeave(Runnable next){
        if(!live()){close();return;}
        preview.abort();
        if(leave(doc,false)){next.run();return;}
        new AlertDialog.Builder(app).setTitle(title.getText())
                .setMessage(L10n.t("放棄修改")+"?")
                .setNegativeButton(L10n.t("繼續編輯"),null)
                .setPositiveButton(L10n.t("放棄"),(d,i)->{
                    if(live() && leave(doc,true))next.run();
                }).show();
    }
    private void dismissPanel(){requestLeave(this::close);}
    private void layout(int w,int h){
        width=w;height=h;
        wide=w>=dp(730);
        menu.setLayoutParams(new LinearLayout.LayoutParams(Math.max(dp(178),Math.min(dp(268),w/4)),-1));
        menu.setVisibility(wide?View.VISIBLE:View.GONE);
        strip.setVisibility(wide?View.GONE:View.VISIBLE);
        boolean horizontal=preview.getVisibility()==View.VISIBLE &&
                (w>=dp(880) || w>=dp(556) && h<=dp(510));
        detail.setOrientation(horizontal?LinearLayout.HORIZONTAL:LinearLayout.VERTICAL);
        preview.setLayoutParams(horizontal?new LinearLayout.LayoutParams(0,-1,1):
                new LinearLayout.LayoutParams(-1,Math.max(dp(110),Math.min(dp(385),h*34/100))));
        editorScroll.setLayoutParams(horizontal?
                new LinearLayout.LayoutParams(Math.min(dp(390),Math.max(dp(262),w/3)),-1)
                :new LinearLayout.LayoutParams(-1,0,1));
    }
    private Button groupKey(Group group){
        Button b=key(group.name,()->{
            hideKeys();
            if(group!=current){
                requestLeave(()->{
                    current=group;
                    app.getSharedPreferences("hand",0).edit().putInt("workspace.panel",groups.indexOf(group)).apply();
                    refresh(false);
                });
            }else editorScroll.smoothScrollTo(0,0);
        });
        b.setSelected(group==current);
        tint(b,group==current?ON:PANEL,group==current?MINT:INK);
        return b;
    }
    private void list(){
        int old=listScroll.getScrollY();
        LinearLayout entries=box(true,PANEL);
        String text=query.getText().toString().trim().toLowerCase(Locale.ROOT);
        for(Group group:groups)if(group.available(doc) && group.match(text)){
            Button b=groupKey(group);
            b.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
            entries.addView(b,-1,-2);
        }
        if(entries.getChildCount()==0)entries.addView(label("—",16,DIM));
        listScroll.removeAllViews();
        listScroll.addView(entries);
        listScroll.post(()->listScroll.scrollTo(0,text.isEmpty()?old:0));
    }
    private void refresh(boolean preserve){
        if(!live())return;
        if(current==null || !current.available(doc)){
            current=null;
            for(Group g:groups)if(g.available(doc)){current=g;break;}
        }
        if(current==null){close();return;}
        title.setText(current.name);
        boolean pending=(state(doc,0)&DRAFT)!=0;
        back.setText(pending?L10n.t("取消"):L10n.t("完成"));
        list();
        categoryRow.removeAllViews();
        for(Group g:groups)if(g.available(doc)){
            Button b=groupKey(g);categoryRow.addView(b);
            if(g==current)strip.post(()->b.requestRectangleOnScreen(new Rect(0,0,b.getWidth(),b.getHeight()),false));
        }
        int y=preserve?editorScroll.getScrollY():0;
        controls.removeAllViews();
        swatch=null;
        int[] flags=new int[current.items.size()];
        int groupFlags=0;
        for(int i=0;i<flags.length;i++){
            flags[i]=state(doc,current.items.get(i).slot);
            groupFlags|=flags[i];
        }
        if((groupFlags&SWATCH)!=0){
            swatch=label("",14,INK);
            swatch.setGravity(Gravity.CENTER);
            swatch.setTypeface(Typeface.MONOSPACE);
            swatch.setTextIsSelectable(true);
            controls.addView(swatch,-1,dp(38));
            updateSwatch();
        }
        int area=0;
        LinearLayout modes=null;
        for(int i=0;i<flags.length;i++){
            Item item=current.items.get(i);
            if((flags[i]&ROW_VISIBLE)==0)continue;
            if((flags[i]&HAS_PREVIEW)!=0)area=item.preview;
            if((flags[i]&LAUNCH)!=0){
                if(modes==null || modes.getChildCount()>=2)modes=row(controls,BG);
                Button key=key(item.title,()->run(item,item.arg,""));
                if((flags[i]&DISABLED)!=0){key.setEnabled(false);key.setAlpha(.45f);}
                LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1);
                lp.setMargins(dp(2),dp(2),dp(2),dp(2));
                modes.addView(key,lp);
                continue;
            }
            modes=null;
            add(item,flags[i]);
        }
        preview.setup(area);
        layout(width,height);
        editorScroll.post(()->editorScroll.scrollTo(0,y));
    }

    private void updateSwatch(){
        if(swatch==null || !live())return;
        int rgb=Bridge.color(doc,1) & 0xffffff;
        int opaque=rgb|0xff000000;
        swatch.setBackgroundColor(opaque);
        swatch.setTextColor(Color.luminance(opaque)>.18f?Color.BLACK:Color.WHITE);
        swatch.setText(String.format(Locale.ROOT,"#%06X",rgb));
    }
    private int value(Item item){
        return Workspace.info(doc,item.op);
    }
    private void add(Item item,int flags){
        switch(item.kind){
            case "command":
            case "text":{
                Button b=key(item.title,()->{
                    if("text".equals(item.kind))text(item);
                    else run(item,item.arg,"");
                });
                if((flags&APPLY)!=0)tint(b,ON,MINT);
                if((flags&DISABLED)!=0){b.setEnabled(false);b.setAlpha(.45f);}
                b.setGravity(Gravity.CENTER_VERTICAL|Gravity.START);
                LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
                lp.setMargins(0,dp(2),0,dp(2));
                controls.addView(b,lp);
                break;
            }
            case "choice":{
                int index=value(item)-item.min;
                String currentValue=index<0 || index>=item.options.length?"—":item.options[index];
                LinearLayout r=row(controls,BG);
                stretch(r,label(item.title,14,INK));
                Button b=key(currentValue+"  ▾",()->choose(item));
                b.setContentDescription(item.title+"  "+currentValue);
                b.setTextColor(MINT);
                stretch(r,b);
                break;
            }
            case "toggle":{
                Switch check=new Switch(app);
                check.setText(item.title);check.setTextSize(14);check.setTextColor(INK);
                check.setPadding(dp(10),dp(8),dp(10),dp(8));
                check.setMinHeight(dp(46));
                check.setChecked(value(item)!=0);
                check.setOnCheckedChangeListener((v,checked)->run(item,checked?1:0,""));
                controls.addView(check,-1,-2);
                break;
            }
            case "range":range(item,(flags&CONTINUOUS)!=0);break;
            default:return;
        }
        View divider=new View(app);
        divider.setBackgroundColor(LINE);controls.addView(divider,-1,1);
    }
    private void choose(Item item){
        if(item.options.length==0)return;
        int index=value(item)-item.min;
        if(index<0 || index>=item.options.length)index=-1;
        new AlertDialog.Builder(app).setTitle(item.title)
                .setSingleChoiceItems(item.options,index,(d,n)->{
                    d.dismiss();run(item,item.min+n,"");
                }).setNegativeButton(L10n.t("取消"),null).show();
    }
    private void text(Item item){
        EditText field=new EditText(app);
        field.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        field.setFilters(new InputFilter[]{new InputFilter.LengthFilter(4096)});
        field.setMaxLines(6);
        LinearLayout content=app.panel();content.addView(field,-1,-2);
        AlertDialog editor=app.dialog(item.title,content).setNegativeButton(L10n.t("取消"),null)
                .setPositiveButton(L10n.t("套用"),null).show();
        editor.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!live()){editor.dismiss();return;}
            if(run(item,item.arg,field.getText().toString()))editor.dismiss();
        });
    }
    private void number(Item item){
        EditText field=new EditText(app);
        field.setInputType(InputType.TYPE_CLASS_NUMBER|(item.min<0?InputType.TYPE_NUMBER_FLAG_SIGNED:0));
        field.setText(String.valueOf(value(item)));field.setSelectAllOnFocus(true);
        LinearLayout content=app.panel();content.addView(field,-1,-2);
        String bounds=item.min+" – "+item.max+(item.step>1?"  /  "+item.step:"");
        app.label(content,bounds);
        AlertDialog editor=app.dialog(item.title,content).setNegativeButton(L10n.t("取消"),null)
                .setPositiveButton(L10n.t("套用"),null).show();
        editor.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!live()){editor.dismiss();return;}
            try{
                int n=Integer.parseInt(field.getText().toString().trim());
                if(n>=item.min && n<=item.max && (n==item.max || (n-(long)item.min)%item.step==0)){
                    if(run(item,n,""))editor.dismiss();
                    return;
                }
            }catch(NumberFormatException ignored){}
            field.setError(bounds);
        });
    }
    private void range(Item item,boolean continuous){
        LinearLayout heading=row(controls,BG);
        stretch(heading,label(item.title,14,INK));
        int initial=value(item);
        Button shown=key(String.valueOf(initial),()->number(item));
        shown.setTextColor(MINT);
        shown.setMinWidth(dp(78));heading.addView(shown);
        SeekBar bar=new SeekBar(app);
        long span=Math.max(0,item.max-(long)item.min);
        bar.setMax((int)Math.min(Integer.MAX_VALUE,(span+item.step-1)/item.step));
        bar.setProgress((int)Math.max(0,Math.min(bar.getMax(),Math.round((initial-(double)item.min)/item.step))));
        bar.setContentDescription(item.title);
        bar.setOnSeekBarChangeListener(new Studio.Slider(){
            boolean tracking;
            int requested=initial;
            public void onStartTrackingTouch(SeekBar b){tracking=true;}
            public void onProgressChanged(SeekBar b,int progress,boolean user){
                if(!user || !live())return;
                requested=(int)Math.min(item.max,item.min+(long)item.step*progress);
                shown.setText(String.valueOf(requested));
                if(!tracking){finish();return;}
                if(continuous && value(item)!=requested
                        && (dispatch(doc,item.slot,requested,null)&SUCCESS)!=0){
                    updateSwatch();
                    preview.redraw();
                }
            }
            private void finish(){
                if(!live())return;
                if(value(item)!=requested)run(item,requested,"");
                else if(initial!=requested){
                    app.workspaceUpdated();
                    refresh(true);
                }
            }
            public void onStopTrackingTouch(SeekBar b){tracking=false;finish();}
        });
        controls.addView(bar,-1,dp(40));
    }
    private boolean run(Item item,int arg,String text){
        if(!live())return false;
        hideKeys();
        byte[] input=text.isEmpty()?null:text.getBytes(java.nio.charset.StandardCharsets.UTF_8);
        int result=dispatch(doc,item.slot,arg,input);
        boolean ok=(result&SUCCESS)!=0;
        if((result&BUCKET)!=0)app.tool=Board.BUCKET;
        if(ok)app.workspaceUpdated();
        else app.notice(L10n.t("目前工具無法套用這項設定"));
        if(ok && (result&CLOSE)!=0)dismissPanel();
        else refresh(true);
        return ok;
    }

    // The input rectangle is the same one used to present the last RGBA frame.
    // Keep the buffer stable over a drag so a small edit never allocates an
    // Android bitmap per motion event.
    private final class Preview extends View {
        private final RectF rect=new RectF();
        private final Paint paint=new Paint(Paint.FILTER_BITMAP_FLAG|Paint.ANTI_ALIAS_FLAG);
        private int id,pointer=-1;
        private float x,y;
        private boolean dirty,shown;
        private Bitmap bitmap;
        private ByteBuffer data;
        Preview(){super(WorkspacePanel.this.app);setBackgroundColor(BG);}
        void setup(int next){
            if(next!=id){abort();id=next;shown=false;}
            setVisibility(id==0?GONE:VISIBLE);
            setContentDescription(current.name);
            redraw();
        }
        void redraw(){dirty=true;postInvalidateOnAnimation();}
        protected void onSizeChanged(int w,int h,int oldW,int oldH){
            abort();
            float width=Math.min(w,h*5f),height=Math.min(h,w*5f);
            rect.set((w-width)*.5f,(h-height)*.5f,(w+width)*.5f,(h+height)*.5f);
            dirty=true;
            shown=false;
        }
        private boolean paintFrame(){
            float edge=Math.max(rect.width(),rect.height());
            float scale=Math.min(640f,Math.max(480f,edge))/edge;
            int w=Math.max(96,Math.round(rect.width()*scale));
            int h=Math.max(96,Math.round(rect.height()*scale));
            if(bitmap==null || bitmap.getWidth()!=w || bitmap.getHeight()!=h){
                data=ByteBuffer.allocateDirect(w*h*4);
                bitmap=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);
            }
            data.clear();
            if(!Workspace.panelPreview(doc,id,data,w,h))return false;
            data.rewind();
            bitmap.copyPixelsFromBuffer(data);
            return true;
        }
        protected void onDraw(Canvas canvas){
            if(id==0 || rect.isEmpty() || !live())return;
            if(dirty){shown=paintFrame();dirty=false;}
            if(shown)canvas.drawBitmap(bitmap,null,rect,paint);
            else{
                paint.setColor(DIM);paint.setTextSize(dp(14));
                canvas.drawText(L10n.t("無法顯示預覽"),dp(12),dp(26),paint);
            }
        }
        void abort(){
            if(pointer>=0 && live())Workspace.panelDrag(doc,id,3,x,y);
            pointer=-1;
        }
        @Override public void onWindowFocusChanged(boolean focused){
            super.onWindowFocusChanged(focused);
            if(!focused && pointer>=0){abort();redraw();}
        }
        protected void onDetachedFromWindow(){abort();super.onDetachedFromWindow();}
        public boolean performClick(){super.performClick();return true;}
        public boolean onTouchEvent(MotionEvent e){
            if(!live() || id==0 || rect.isEmpty())return false;
            int action=e.getActionMasked();
            if(action==MotionEvent.ACTION_CANCEL){
                abort();redraw();return true;
            }
            if(action==MotionEvent.ACTION_DOWN){
                if(!shown || !rect.contains(e.getX(),e.getY()))return false;
                pointer=e.getPointerId(0);
            }
            if(pointer<0)return false;
            int index=e.findPointerIndex(pointer);
            if(index<0){abort();redraw();return true;}
            x=Math.max(0f,Math.min(1f,(e.getX(index)-rect.left)/rect.width()));
            y=Math.max(0f,Math.min(1f,(e.getY(index)-rect.top)/rect.height()));
            if(action==MotionEvent.ACTION_DOWN){
                if(!Workspace.panelDrag(doc,id,0,x,y)){pointer=-1;return false;}
                redraw();
            }else if(action==MotionEvent.ACTION_MOVE){
                if(Workspace.panelDrag(doc,id,1,x,y))redraw();
            }else if(action==MotionEvent.ACTION_UP || action==MotionEvent.ACTION_POINTER_UP && e.getActionIndex()==index){
                pointer=-1;
                if(Workspace.panelDrag(doc,id,2,x,y))app.workspaceUpdated();
                else Workspace.panelDrag(doc,id,3,x,y);
                refresh(true);
                performClick();
            }
            return true;
        }
    }
}
