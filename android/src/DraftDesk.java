package studio.irism.experimental;

import android.app.AlertDialog;
import android.content.SharedPreferences;
import android.graphics.*;
import android.text.InputFilter;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.*;
import java.nio.ByteBuffer;
import java.util.ArrayList;

/** Drawing stays on Board. Both the compact and the desktop layout use this
 * toolbar and an independent native rig, never a second drawing document. */
final class DraftDesk {
    private final Studio app;
    private final SharedPreferences prefs;
    private final ArrayList<Button> pens=new ArrayList<>();
    private final String[] joints=PoseRunner.choices(730);
    private final Frame full=new Frame(), fast=new Frame();
    private final Paint paint=new Paint(Paint.FILTER_BITMAP_FLAG);
    private final RectF page=new RectF();
    private FrameLayout viewport;
    private LinearLayout strip,dock,actions;
    private View tray,floatBar,inspector,referencePanel;
    private Bitmap reference;
    private boolean tucked;
    private float refX=8,refY=8;
    private Runnable unhook;
    private EditText prompt;
    private Button fold,clean,phone,existing,adjust,body,undo,redo,advanced;
    private Button[] modes;
    private FigureEditor controls;
    private String description="";
    private boolean toolsVisible,folded,dirty=true,dragging,visible,reported,small,sidebar;
    private long session;
    private int oldVisibility;
    private int dp(int n){return app.dp(n);}
    private int info(int id){return app.doc==0?0:Workspace.info(app.doc,id);}
    DraftDesk(Studio host,SharedPreferences options){
        app=host;prefs=options;folded=options.getBoolean("draft.collapsed",false);
    }
    boolean active(){return session!=0 && app.doc==session;}
    void reset(){
        if(active()){
            if(app.board!=null)app.board.cancel();
            Workspace.action(session,703,0);
        }
        session=0;description="";dropInspector();release();reference(null);
    }
    private void release(){
        if(unhook!=null){unhook.run();unhook=null;}
        fast.release();full.release();visible=dragging=reported=false;dirty=true;
    }
    void beforeLayout(){
        if(prompt!=null)description=prompt.getText().toString();
        dropInspector();
        pens.clear();dock=null;floatBar=null;viewport=null;referencePanel=null;
        visible=false;dirty=true;
    }
    private void dropInspector(){
        if(controls!=null)controls.unbind();
        if(inspector!=null && inspector.getParent() instanceof ViewGroup)
            ((ViewGroup)inspector.getParent()).removeView(inspector);
        if(inspector!=null && dock!=null && sidebar)dock.setVisibility(oldVisibility);
        controls=null;inspector=null;sidebar=false;
    }
    void brushButton(Button pen){pens.add(pen);}
    boolean tryBrush(MotionEvent e){
        for(Button b:pens)if(hit(b,e)){if(accept())b.performClick();return true;}
        return false;
    }
    static boolean hit(View v,MotionEvent e){
        if(v==null||!v.isShown())return false;
        int[] p=new int[2];v.getLocationOnScreen(p);
        float x=e.getRawX()-p[0],y=e.getRawY()-p[1];
        return x>=0 && y>=0 && x<v.getWidth() && y<v.getHeight();
    }
    boolean owns(MotionEvent e){return hit(viewport,e)||hit(strip,e)||hit(inspector,e);}
    private LinearLayout row(){
        LinearLayout v=new LinearLayout(app);v.setGravity(Gravity.CENTER_VERTICAL);
        v.setBackgroundColor(DeskStyle.CAP);return v;
    }
    private Button item(LinearLayout parent,String name,Runnable clicked){
        Button b=new Button(app);b.setText(name);b.setAllCaps(false);b.setSingleLine();
        b.setMinWidth(0);b.setMinimumWidth(dp(33));b.setMinHeight(0);b.setMinimumHeight(0);
        b.setTextSize(small?12:13);b.setPadding(dp(9),0,dp(9),0);b.setTooltipText(name);
        b.setOnClickListener(v->{if(app.ready()){hideKeyboard();clicked.run();}});
        parent.addView(b,-2,-1);tone(b,false);return b;
    }
    private void tone(Button b,boolean on){
        b.setSelected(on);b.setTextColor(on?DeskStyle.ACTIVE:DeskStyle.INK);
        b.setBackgroundColor(on?DeskStyle.SELECT:DeskStyle.CAP);
    }
    private void enabled(Button b,boolean on){b.setEnabled(on);b.setAlpha(on?1:.48f);}
    private void hideKeyboard(){
        if(prompt==null||!prompt.hasFocus())return;
        InputMethodManager keyboard=(InputMethodManager)app.getSystemService(Studio.INPUT_METHOD_SERVICE);
        if(keyboard!=null)keyboard.hideSoftInputFromWindow(prompt.getWindowToken(),0);
        prompt.clearFocus();app.board.requestFocus();
    }
    private HorizontalScrollView scroll(LinearLayout parent,LinearLayout line){
        HorizontalScrollView scroller=new HorizontalScrollView(app);
        scroller.setFillViewport(true);scroller.setHorizontalFadingEdgeEnabled(true);
        scroller.setFadingEdgeLength(dp(10));scroller.setHorizontalScrollBarEnabled(true);
        scroller.addView(line,-2,-1);
        parent.addView(scroller,new LinearLayout.LayoutParams(0,-1,1));return scroller;
    }
    void header(LinearLayout root,boolean visible){
        toolsVisible=visible;
        int width=app.getResources().getConfiguration().screenWidthDp;
        small=width<610;
        strip=row();strip.setFocusableInTouchMode(true);
        root.addView(strip,-1,dp(small?42:37));
        fold=item(strip,"▾",()->{
            folded=!folded;prefs.edit().putBoolean("draft.collapsed",folded).apply();sync();
        });
        clean=item(strip,L10n.t("智慧清稿"),()->app.chooseWorkspaceTool(Board.CLEAN,""));
        LinearLayout content=row();tray=scroll(strip,content);
        existing=item(content,L10n.t("編輯人偶"),()->begin(true));
        item(content,L10n.t("＋人偶"),()->begin(false));
        phone=width<830?item(content,L10n.t("文字構圖…"),this::phonePrompt):null;
        item(content,L10n.t("明暗小稿"),this::values);
        item(content,L10n.t("照片姿勢"),()->app.openExtraFile(11));
        item(content,L10n.t("參考圖片"),()->app.openExtraFile(14));
        actions=row();
        prompt=new EditText(app);
        prompt.setHint(L10n.t("描述想畫的畫面…"));prompt.setSingleLine();prompt.setTextSize(13);
        prompt.setTextColor(DeskStyle.INK);prompt.setHintTextColor(DeskStyle.DIM);
        prompt.setFilters(new InputFilter[]{new InputFilter.LengthFilter(320)});
        prompt.setPadding(dp(10),0,dp(10),0);prompt.setBackgroundColor(DeskStyle.FIELD);
        prompt.setImeOptions(EditorInfo.IME_ACTION_DONE);prompt.setText(description);
        prompt.setOnEditorActionListener((v,id,e)->{hideKeyboard();return true;});
        prompt.setMinWidth(dp(112));
        actions.addView(prompt,new LinearLayout.LayoutParams(dp(small?143:235),-1,1));
        adjust=item(actions,L10n.t("調整目前"),this::adjust);
        adjust.setContentDescription(L10n.t("調整目前人偶"));
        Button generate=item(actions,L10n.t("重新生成")+" ▾",this::regenerate);
        tone(generate,true);
        if(width>=830)content.addView(actions,new LinearLayout.LayoutParams(-2,-1,1));
    }
    private void phonePrompt(){
        LinearLayout box=app.panel();
        EditText input=new EditText(app);input.setHint(L10n.t("描述想畫的畫面…"));
        input.setText(prompt.getText());input.setMaxLines(4);
        input.setFilters(new InputFilter[]{new InputFilter.LengthFilter(320)});
        box.addView(input,-1,-2);
        AlertDialog sheet=new AlertDialog.Builder(app).setTitle(L10n.t("文字構圖…")).setView(box)
                .setPositiveButton(L10n.t("重新生成"),null)
                .setNegativeButton(L10n.t("取消"),null)
                .setNeutralButton(L10n.t("調整目前人偶"),null).show();
        enabled(sheet.getButton(-3),active()||info(1661)!=0);
        for(int i:new int[]{-1,-3}){
            final int target=i;
            sheet.getButton(i).setOnClickListener(v->{
                if(input.getText().toString().trim().isEmpty()){input.setError(L10n.t("請輸入描述"));return;}
                prompt.setText(input.getText());sheet.dismiss();
                if(target==-1)regenerate();else adjust();
            });
        }
        input.requestFocus();
    }
    FrameLayout mount(Board board){
        viewport=new FrameLayout(app);
        viewport.addView(board,-1,-1);board.setFocusableInTouchMode(true);
        LinearLayout bar=row();
        floatBar=bar;bar.setElevation(dp(5));
        FrameLayout.LayoutParams lp=new FrameLayout.LayoutParams(-1,dp(small?42:37),Gravity.BOTTOM);
        lp.setMargins(dp(4),0,dp(4),dp(4));viewport.addView(bar,lp);
        Button accept=item(bar,L10n.t("回畫筆"),this::accept);
        tone(accept,true);accept.setContentDescription(L10n.t("套用並回畫筆"));
        item(bar,L10n.t("取消"),this::cancel);
        LinearLayout tools=row();scroll(bar,tools);
        String[] names={L10n.t("關節"),L10n.t("環繞"),L10n.t("平移"),L10n.t("光源")};
        modes=new Button[names.length];
        for(int i=0;i<4;i++){
            int k=i;modes[k]=item(tools,names[k],()->edit(709,k));
        }
        body=item(tools,L10n.t("部位"),this::jointMenu);
        undo=item(tools,"↶",()->edit(704,0));undo.setContentDescription(L10n.t("復原"));
        redo=item(tools,"↷",()->edit(705,0));redo.setContentDescription(L10n.t("重做"));
        advanced=item(tools,L10n.t("進階"),this::inspector);
        placeReference();sync();return viewport;
    }
    // UI-only image: never in the layer stack, undo history, saves or exports.
    void reference(Bitmap image){
        reference=image;tucked=false;refX=refY=8;placeReference();
    }
    private void placeReference(){
        if(viewport==null)return;
        if(referencePanel!=null)viewport.removeView(referencePanel);
        referencePanel=null;
        if(reference==null)return;
        LinearLayout panel=new LinearLayout(app);referencePanel=panel;
        panel.setOrientation(LinearLayout.VERTICAL);panel.setElevation(dp(5));
        panel.setBackgroundColor(DeskStyle.FIELD);
        LinearLayout title=row();panel.addView(title,-1,dp(36));
        Button tab=item(title,(tucked?"▸ ":"▾ ")+L10n.t("參考圖片"),()->{tucked=!tucked;placeReference();});
        tab.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
        item(title,"×",()->reference(null)).setContentDescription(L10n.t("關閉"));
        int width=dp(tucked?152:small?188:260),height=dp(small?162:222);
        ImageView photo=new ImageView(app);photo.setImageBitmap(reference);
        photo.setScaleType(ImageView.ScaleType.FIT_CENTER);
        photo.setVisibility(tucked?View.GONE:View.VISIBLE);
        panel.addView(photo,-1,height);
        View.OnTouchListener move=new View.OnTouchListener(){
            float x,y;boolean moved;
            public boolean onTouch(View v,MotionEvent e){
                switch(e.getActionMasked()){
                    case MotionEvent.ACTION_DOWN:
                        x=e.getRawX();y=e.getRawY();moved=false;break;
                    case MotionEvent.ACTION_MOVE:
                        float dx=e.getRawX()-x,dy=e.getRawY()-y;
                        if(!moved && Math.abs(dx)+Math.abs(dy)<dp(4))break;
                        moved=true;x=e.getRawX();y=e.getRawY();
                        refX=panel.getX()+dx;refY=panel.getY()+dy;
                        positionReference();break;
                    case MotionEvent.ACTION_UP:if(!moved && v==tab)tab.performClick();break;
                }
                return true;
            }
        };
        tab.setOnTouchListener(move);photo.setOnTouchListener(move);
        panel.addOnLayoutChangeListener((v,l,t,r,b,pl,pt,pr,pb)->positionReference());
        viewport.addView(panel,new FrameLayout.LayoutParams(width,-2));
    }
    private void positionReference(){
        if(referencePanel==null||viewport==null)return;
        refX=Math.max(0,Math.min(refX,viewport.getWidth()-referencePanel.getWidth()));
        refY=Math.max(0,Math.min(refY,viewport.getHeight()-referencePanel.getHeight()));
        referencePanel.setX(refX);referencePanel.setY(refY);
    }
    void bindDock(LinearLayout pane){
        dock=pane;
        if(active()&&dock!=null)attachInspector();
    }
    private void attachInspector(){
        if(!active()||inspector!=null||controls!=null||dock==null)return;
        controls=FigureEditor.embed(app);
        inspector=controls.panel();
        LinearLayout body=(LinearLayout)dock.getParent();
        oldVisibility=dock.getVisibility();
        sidebar=true;dock.setVisibility(View.GONE);
        int panelWidth=Math.min(312,Math.max(232,app.getResources().getConfiguration().screenWidthDp/4));
        body.addView(inspector,body.indexOfChild(dock),new LinearLayout.LayoutParams(dp(panelWidth),-1));
        controls.focusJoint();advanced.setText(L10n.t("收合"));
    }
    private void inspector(){
        if(!active())return;
        if(sidebar){dropInspector();advanced.setText(L10n.t("進階"));return;}
        if(dock!=null){attachInspector();return;}
        FigureEditor editor=FigureEditor.embed(app);
        AlertDialog dialog=new AlertDialog.Builder(app).setView(editor.panel())
            .setPositiveButton(L10n.t("回畫筆"),(v,k)->accept())
            .setNegativeButton(L10n.t("完成"),null).create();
        dialog.setOnDismissListener(d->{editor.unbind();if(active())redraw(false);});
        dialog.show();editor.focusJoint();
    }
    private boolean usable(){return app.ready()&&active()&&info(1660)!=0;}
    void sync(){
        if(strip==null)return;
        if(active()&&info(1660)==0){session=0;dropInspector();release();}
        boolean edit=active();
        app.syncCleanup();
        strip.setVisibility((toolsVisible && app.tool!=Board.CLEAN)||edit?View.VISIBLE:View.GONE);
        clean.setVisibility(edit?View.GONE:View.VISIBLE);
        fold.setText(folded&&!edit?L10n.t("構圖")+" ▸":"▾");
        fold.setContentDescription(L10n.t(folded&&!edit?"顯示構圖工具":"隱藏構圖工具"));
        fold.setVisibility(edit?View.GONE:View.VISIBLE);
        tray.setVisibility(folded&&!edit?View.GONE:View.VISIBLE);
        boolean canEdit=info(1661)!=0;
        existing.setVisibility(!edit&&canEdit?View.VISIBLE:View.GONE);
        enabled(adjust,edit||canEdit);
        LinearLayout line=(LinearLayout)existing.getParent();
        for(int j=1;j<line.getChildCount();j++){
            View v=line.getChildAt(j);
            if(v instanceof Button && v!=phone){
                v.setVisibility(edit?View.GONE:View.VISIBLE);
            }
        }
        if(referencePanel!=null)referencePanel.setVisibility(edit?View.GONE:View.VISIBLE);
        if(floatBar!=null)floatBar.setVisibility(edit?View.VISIBLE:View.GONE);
        if(edit&&floatBar!=null){
            for(int i=0;i<4;i++)tone(modes[i],info(709)==i);
            int j=info(730);
            body.setText((j>=0&&j<joints.length?joints[j]:L10n.t("部位"))+" ▾");
            enabled(undo,info(704)!=0);enabled(redo,info(705)!=0);
        }
    }
    boolean begin(boolean existing){
        if(!app.ready())return false;
        if(active())return existing;
        if(!Workspace.action(app.doc,existing?1661:1660,0)){
            app.notice(existing?L10n.t("無法調整目前人偶"):L10n.t("無法開啟人偶編輯器"));return false;
        }
        session=app.doc;Workspace.action(session,726,1);
        if(android.os.Build.VERSION.SDK_INT>=33)unhook=Back.install(app,this::cancel);
        Workspace.action(session,709,0);
        attachInspector();sync();redraw(false);return true;
    }
    boolean accept(){
        if(!usable())return false;
        if(!Workspace.action(session,1662,0)){
            app.notice(L10n.t("無法套用，請確認圖層與畫布限制"));return false;
        }
        afterInsert();return true;
    }
    private void afterInsert(){
        session=0;dropInspector();release();sync();app.resumeInk();app.refreshWorkspace();
    }
    void cancel(){
        if(!active())return;
        app.board.cancel();
        if(!Workspace.action(session,703,0))return;
        session=0;dropInspector();release();sync();
        app.refresh();app.board.invalidate();
    }
    void edit(int op,int arg){
        if(!usable())return;
        if(op==709&&arg==0)Workspace.action(session,726,1);
        if(!Workspace.action(session,op,arg))return;
        if(controls!=null){
            if(op==709||op==730)controls.focusJoint();
            else controls.rebuild();
        }
        sync();redraw(false);
    }
    private void jointMenu(){
        if(!usable()||joints.length==0)return;
        new AlertDialog.Builder(app).setTitle(L10n.t("部位"))
            .setSingleChoiceItems(joints,info(730),(d,n)->{
                d.dismiss();edit(709,0);edit(730,n);
                if(dock==null)inspector();
            }).show();
    }
    @android.annotation.TargetApi(33)
    private static final class Back {
        static Runnable install(Studio app,Runnable cancel){
            android.window.OnBackInvokedCallback callback=cancel::run;
            android.window.OnBackInvokedDispatcher dispatcher=app.getOnBackInvokedDispatcher();
            dispatcher.registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,callback);
            return ()->dispatcher.unregisterOnBackInvokedCallback(callback);
        }
    }
    private void adjust(){adjust(phrase());}
    void adjust(String phrase){
        if(phrase.isEmpty())return;
        if(!phrase.contentEquals(prompt.getText()))prompt.setText(phrase);
        if(!active()&&!begin(true))return;
        if(!Workspace.command(session,727,0,phrase)){
            app.notice(L10n.t("無法調整目前人偶"));return;
        }
        if(controls!=null)controls.rebuild();
        sync();redraw(false);
    }
    private String phrase(){
        String value=prompt.getText().toString().trim();
        if(value.isEmpty()){prompt.requestFocus();prompt.setError(L10n.t("請輸入描述"));}
        return value;
    }
    private void replace(Runnable confirm){
        if(info(448)==0){confirm.run();return;}
        new AlertDialog.Builder(app).setTitle(L10n.t("替換目前的明暗小稿？"))
            .setMessage(L10n.t("未插入畫布的加筆會遺失。"))
            .setPositiveButton(L10n.t("繼續"),(d,i)->{if(app.ready())confirm.run();})
            .setNegativeButton(L10n.t("取消"),null).show();
    }
    private void regenerate(){
        String value=phrase();if(value.isEmpty())return;
        new AlertDialog.Builder(app).setTitle(L10n.t("重新生成"))
            .setItems(new String[]{L10n.t("三張構圖"),L10n.t("四張構圖")},(d,i)->{
                replace(()->PoseRunner.run(app,null,value,3+i,ok->{
                    if(ok)compare();else app.notice(L10n.t("無法更新構圖，請檢查描述或候選"));
                }));
            }).setNegativeButton(L10n.t("取消"),null).show();
    }
    private void values(){
        String[] options=info(430)>0?
            new String[]{L10n.t("從目前畫面"),L10n.t("從空白開始"),L10n.t("構圖與明暗小稿")}:
            new String[]{L10n.t("從目前畫面"),L10n.t("從空白開始")};
        new AlertDialog.Builder(app).setTitle(L10n.t("明暗小稿")).setItems(options,(d,i)->{
            if(i==2){compare();return;}
            replace(()->{
                if(Workspace.action(app.doc,456,i))compare();
                else app.notice(L10n.t("無法繪製構圖預覽"));
            });
        }).setNegativeButton(L10n.t("取消"),null).show();
    }
    private void compare(){
        if(!app.ready()||info(430)==0)return;
        ValueEditor.open(app,()->{if(active())redraw(false);},this::afterInsert);
    }
    boolean key(KeyEvent key){
        int k=key.getKeyCode();
        if(k==KeyEvent.KEYCODE_ESCAPE){if(app.board.busy())app.board.cancel();else cancel();return true;}
        if(!app.ready())return false;
        if(key.isCtrlPressed()||key.isMetaPressed()){
            if(k==KeyEvent.KEYCODE_Z||k==KeyEvent.KEYCODE_Y){edit(k==KeyEvent.KEYCODE_Y||key.isShiftPressed()?705:704,0);return true;}
        }else if(k==KeyEvent.KEYCODE_P||k==KeyEvent.KEYCODE_B||k==KeyEvent.KEYCODE_N){
            accept();return true;
        }
        return false;
    }
    private static final class Frame{
        Bitmap bitmap;ByteBuffer pixels;
        void release(){if(bitmap!=null)bitmap.recycle();bitmap=null;pixels=null;}
        boolean render(long doc,int w,int h){
            if(bitmap==null||bitmap.getWidth()!=w||bitmap.getHeight()!=h){
                release();bitmap=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);
                bitmap.setDensity(Bitmap.DENSITY_NONE);pixels=ByteBuffer.allocateDirect(w*h*4);
            }
            pixels.clear();
            if(!Workspace.figureCanvas(doc,pixels,w,h))return false;
            pixels.rewind();bitmap.copyPixelsFromBuffer(pixels);return true;
        }
    }
    void redraw(boolean quick){
        dirty=true;
        if(app.board!=null)app.board.postInvalidateOnAnimation();
    }
    void draw(Canvas c,CanvasTransform v){
        Frame frame=dragging?fast:full;
        if(dirty||frame.bitmap==null){
            int edge=dragging?448:MemoryBudget.mib()<512?768:1152;
            float scale=edge/(float)Math.max(v.width,v.height);
            int w=Math.max(1,Math.round(v.width*scale)),h=Math.max(1,Math.round(v.height*scale));
            visible=frame.render(session,w,h);dirty=false;
        }
        if(visible){
            page.set(0,0,v.width,v.height);
            c.drawBitmap(frame.bitmap,null,page,paint);
        }else if(!reported){
            reported=true;app.notice(L10n.t("無法預覽人偶"));
        }
    }
    boolean drag(int phase,float x,float y){
        if(!active()||(!visible&&phase==0))return false;
        boolean ok=Workspace.figureDrag(session,phase,Math.max(0,Math.min(1,x)),Math.max(0,Math.min(1,y)));
        dragging=ok&&phase<2;
        redraw(dragging);return ok;
    }
    void afterDrag(){
        sync();if(controls!=null)controls.focusJoint();
    }
}
