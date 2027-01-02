package studio.irism.experimental;

import android.app.AlertDialog;
import android.app.Dialog;
import android.graphics.*;
import android.graphics.drawable.ColorDrawable;
import android.view.*;
import android.widget.*;
import java.nio.ByteBuffer;

// Candidate edits live in the Rust value sheet until an insertion is accepted.
// No artwork pointer is retained by a detached or reconfigured view.
final class ValueEditor {
    private final Studio app;
    private final long doc;
    private final Dialog panel;
    private final Runnable close,inserted;
    private final LinearLayout root;
    private final Grid grid;
    private final Button[] choices=new Button[4],modes=new Button[4],colors=new Button[3],tools=new Button[4];
    private final Button large,undo,redo,copy,clear;
    private final View ink;
    private final TextView sizeLabel,lowLabel,highLabel;
    private final SeekBar low,high;
    private final int height;
    private int tool,tone,diameter=24;
    private boolean reading,expanded;
    private int info(int op){return Workspace.info(doc,op);}
    private boolean live(){return app.ready()&&app.doc==doc&&panel.isShowing();}
    static void open(Studio app,Runnable close,Runnable inserted){
        if(!app.ready()||Workspace.info(app.doc,430)<1)return;
        new ValueEditor(app,close,inserted).start();
    }
    private ValueEditor(Studio a,Runnable close,Runnable inserted){
        this.app=a;this.doc=a.doc;this.close=close;this.inserted=inserted;
        height=a.getResources().getConfiguration().screenHeightDp<486?36:44;
        expanded=a.getResources().getConfiguration().screenWidthDp<600;
        panel=new Dialog(a,android.R.style.Theme_Material_NoActionBar);
        root=a.panel();root.setBackgroundColor(DeskStyle.PANEL);
        LinearLayout line=toolbar(root);
        boolean independent=info(456)!=0;
        key(line,"‹ "+L10n.t(independent?"明暗小稿":"構圖"),()->panel.dismiss());
        for(int i=0;i<4;i++){
            int index=i;
            choices[i]=key(line,String.valueOf((char)('A'+i)),()->select(index));
        }
        large=key(line,L10n.t("放大此案"),()->{expanded=!expanded;refresh();});
        undo=key(line,L10n.t("復原"),()->apply(446,0));
        redo=key(line,L10n.t("重做"),()->apply(447,0));
        grid=new Grid();
        root.addView(grid,new LinearLayout.LayoutParams(-1,0,1));
        line=toolbar(root);
        String[] kind=PoseRunner.choices(435);
        for(int i=0;i<modes.length;i++){
            int index=i;
            modes[i]=key(line,kind[i],()->apply(435,index));
        }
        if(!independent)key(line,L10n.t("固定姿勢換光"),()->replace(()->apply(432,info(442))));
        line=toolbar(root);ink=line.getParent() instanceof View?(View)line.getParent():line;
        String[] shades={L10n.t("暗"),L10n.t("中"),L10n.t("亮")};
        for(int i=0;i<3;i++){
            int index=i;colors[i]=key(line,shades[i],()->{tone=index;states();});
        }
        String[] marks={L10n.t("筆刷"),L10n.t("套索"),L10n.t("填色"),L10n.t("還原區域")};
        for(int i=0;i<4;i++){
            int index=i;tools[i]=key(line,marks[i],()->{tool=index;states();});
        }
        sizeLabel=caption(line);
        slider(line,128,diameter,n->{diameter=Math.max(1,n);sizeLabel.setText(diameter+" px");},null);
        copy=key(line,L10n.t("複製至下一案"),()->apply(449,(info(442)+1)%info(430)));
        clear=key(line,L10n.t("清除加筆"),()->apply(448,0));
        lowLabel=caption(line);
        low=slider(line,254,info(443),n->lowLabel.setText(L10n.t("暗部上限")+" "+n),n->apply(443,n));
        highLabel=caption(line);
        high=slider(line,255,info(444),n->highLabel.setText(L10n.t("亮部起點")+" "+n),n->apply(444,n));
        int map=0;
        for(String name:new String[]{L10n.t("自適應分界"),L10n.t("取樣色"),L10n.t("暗調"),L10n.t("亮調")}){
            int value=map++;key(line,name,()->apply(445,value));
        }
        LinearLayout bottom=new LinearLayout(app);
        root.addView(bottom,-1,a.dp(height));
        key(bottom,L10n.t("插入三階明暗稿"),()->insert(433)).setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
        if(!independent){
        Button b=key(bottom,L10n.t("插入 3D 參考層"),()->insert(431));
        b.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
        b.setBackgroundColor(DeskStyle.SELECT);b.setTextColor(DeskStyle.ACTIVE);
        }
        Studio.keepSystemBarsClear(root);
        Window win=panel.getWindow();
        if(win!=null&&android.os.Build.VERSION.SDK_INT>=30)win.setDecorFitsSystemWindows(false);
        else root.setFitsSystemWindows(true);
        panel.setContentView(root);
        panel.setOnDismissListener(d->{if(app.alive()&&app.doc==doc&&!committed)close.run();});
    }
    private void start(){
        panel.show();
        Window w=panel.getWindow();
        if(w!=null){
            w.setBackgroundDrawable(new ColorDrawable(DeskStyle.DESK));
            w.setLayout(WindowManager.LayoutParams.MATCH_PARENT,WindowManager.LayoutParams.MATCH_PARENT);
        }
        root.requestApplyInsets();
        panel.setOnKeyListener((d,k,e)->{
            if(e.getAction()!=KeyEvent.ACTION_DOWN||!live())return false;
            if(e.isCtrlPressed()&&(k==KeyEvent.KEYCODE_Z||k==KeyEvent.KEYCODE_Y)){
                apply(e.isShiftPressed()||k==KeyEvent.KEYCODE_Y?447:446,0);return true;}
            if(!e.isCtrlPressed()&&k>=KeyEvent.KEYCODE_A&&k<=KeyEvent.KEYCODE_D){
                select(k-KeyEvent.KEYCODE_A);return true;}
            if(k>=KeyEvent.KEYCODE_1&&k<=KeyEvent.KEYCODE_3){
                tone=k-KeyEvent.KEYCODE_1;apply(435,2);return true;}
            if(k==KeyEvent.KEYCODE_F){expanded=!expanded;refresh();return true;}
            return false;
        });
        refresh();
    }
    private boolean committed;
    private void insert(int op){
        if(live()&&Workspace.action(doc,op,info(442))){
            committed=true;panel.dismiss();inserted.run();
        }else app.notice(L10n.t("目前無法執行此操作"));
    }
    private void replace(Runnable action){
        if(info(448)==0){action.run();return;}
        new AlertDialog.Builder(app).setTitle(L10n.t("替換目前的明暗小稿？"))
                .setMessage(L10n.t("未插入畫布的加筆會遺失。"))
                .setPositiveButton(L10n.t("繼續"),(d,k)->{if(live())action.run();})
                .setNegativeButton(L10n.t("取消"),null).show();
    }
    private void apply(int op,int v){
        if(!live()||reading)return;
        if(!Workspace.action(doc,op,v))app.notice(L10n.t("目前無法執行此操作"));
        refresh();
    }
    private void select(int index){
        if(live()&&index>=0&&index<info(430)&&Workspace.action(doc,442,index)){states();grid.invalidate();}
    }
    private void on(Button b,boolean selected){
        b.setSelected(selected);b.setTextColor(selected?DeskStyle.ACTIVE:DeskStyle.INK);
        b.setBackgroundColor(selected?DeskStyle.SELECT:DeskStyle.TOOLBAR);
    }
    private void states(){
        reading=true;
        for(int i=0;i<4;i++){
            choices[i].setVisibility(i<info(430)?View.VISIBLE:View.GONE);
            on(choices[i],i==info(442));on(modes[i],i==info(435));on(tools[i],i==tool);
            if(i<3)on(colors[i],tone==i);
        }
        large.setText(expanded?L10n.t("並排比較"):L10n.t("放大此案"));
        ink.setVisibility(info(435)==2?View.VISIBLE:View.GONE);
        undo.setEnabled(info(446)!=0);redo.setEnabled(info(447)!=0);
        clear.setEnabled(info(448)!=0);copy.setEnabled(info(430)>1);
        for(Button b:new Button[]{undo,redo,clear,copy})b.setAlpha(b.isEnabled()?1:.45f);
        low.setProgress(info(443));high.setProgress(info(444));
        lowLabel.setText(L10n.t("暗部上限")+" "+low.getProgress());
        highLabel.setText(L10n.t("亮部起點")+" "+high.getProgress());
        sizeLabel.setText(diameter+" px");reading=false;
    }
    private void refresh(){if(live()){states();grid.load();}}
    private LinearLayout toolbar(LinearLayout parent){
        HorizontalScrollView strip=new HorizontalScrollView(app);
        strip.setHorizontalScrollBarEnabled(false);strip.setFillViewport(true);
        LinearLayout line=new LinearLayout(app);line.setGravity(Gravity.CENTER_VERTICAL);
        strip.addView(line,-2,-1);parent.addView(strip,-1,app.dp(height));return line;
    }
    private Button key(LinearLayout line,String title,Runnable click){
        Button b=new Button(app);b.setAllCaps(false);b.setText(title);b.setTextSize(13);
        b.setMinimumWidth(0);b.setMinWidth(app.dp(height));b.setPadding(app.dp(10),0,app.dp(10),0);
        b.setSingleLine();b.setOnClickListener(v->{if(live())click.run();});
        line.addView(b,-2,-1);on(b,false);return b;
    }
    private TextView caption(LinearLayout line){
        TextView l=new TextView(app);l.setSingleLine();l.setTextColor(DeskStyle.INK);
        l.setPadding(app.dp(8),0,0,0);line.addView(l);return l;
    }
    interface Later {void slider(int value);}
    private SeekBar slider(LinearLayout line,int max,int start,Later changed,Later commit){
        SeekBar b=new SeekBar(app);b.setMax(max);b.setProgress(start);
        b.setOnSeekBarChangeListener(new Studio.Slider(){
            public void onProgressChanged(SeekBar s,int n,boolean user){if(user)changed.slider(n);}
            public void onStopTrackingTouch(SeekBar s){if(commit!=null)commit.slider(s.getProgress());}
        });
        line.addView(b,app.dp(140),-1);return b;
    }
    private final class Grid extends View {
        private final Bitmap[] images=new Bitmap[4];
        private final int[] breakdown=new int[4];
        private final RectF[] bounds={new RectF(),new RectF(),new RectF(),new RectF()};
        private final Paint pen=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);
        private final Path stroke=new Path();
        private final float[] points=new float[16384];
        private int n,tracking=-1,index=-1,count;
        private final ByteBuffer pixels=ByteBuffer.allocateDirect(512*512*4);
        Grid(){super(app);setBackgroundColor(DeskStyle.DESK);setContentDescription(L10n.t("構圖與明暗小稿"));}
        void load(){
            tracking=-1;count=Math.min(4,info(430));
            int w=info(454),h=info(455);
            if(w<1||h<1||w>512||h>512)return;
            for(int i=0;i<count;i++){
                pixels.clear();
                if(Workspace.preview(doc,i,pixels,w,h)){
                    Bitmap bmp=images[i];
                    if(bmp==null||bmp.getWidth()!=w||bmp.getHeight()!=h)images[i]=bmp=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);
                    pixels.rewind();bmp.copyPixelsFromBuffer(pixels);
                    breakdown[i]=info(450+i);
                }else images[i]=null;
            }
            invalidate();
        }
        protected void onDraw(Canvas canvas){
            if(!live()||count<=0)return;
            int cols=expanded?1:count==4?2:count,rows=expanded||count!=4?1:2;
            float dx=getWidth()/(float)cols,dy=getHeight()/(float)rows;
            int gap=app.dp(5),top=app.dp(23);
            for(int i=0;i<count;i++){
                RectF r=bounds[i];r.setEmpty();
                if(images[i]==null||expanded&&i!=info(442))continue;
                float x=expanded?0:i%cols*dx,y=expanded?0:i/cols*dy;
                boolean active=info(442)==i;
                pen.setStyle(Paint.Style.FILL);pen.setColor(active?DeskStyle.SELECT:DeskStyle.PANEL);
                canvas.drawRect(x+2,y+2,x+dx-2,y+dy-2,pen);
                Bitmap b=images[i];
                float scale=Math.min((dx-2*gap)/b.getWidth(),(dy-top-2*gap)/b.getHeight());
                if(scale<=0)continue;
                float w=b.getWidth()*scale,h=b.getHeight()*scale;
                float l=x+(dx-w)*.5f,t=y+top+(dy-top-h)*.5f;
                r.set(l,t,l+w,t+h);
                canvas.drawBitmap(b,null,r,pen);
                pen.setColor(active?DeskStyle.ACTIVE:DeskStyle.INK);
                pen.setTextSize(app.dp(dx<app.dp(149)?10:12));
                int stats=breakdown[i];
                canvas.drawText(""+(char)(65+i)+"    "+(stats&255)+" / "+((stats>>8)&255)+" / "+(stats>>16)+"%",x+gap,y+top*.78f,pen);
                if(i==index&&tracking>=0){
                    int save=canvas.save();canvas.clipRect(r);pen.setStrokeCap(Paint.Cap.ROUND);
                    pen.setColor(Color.argb(216,51+tone*76,51+tone*76,51+tone*76));
                    pen.setStrokeWidth(tool==1?2:diameter*scale);pen.setStyle(Paint.Style.STROKE);
                    canvas.drawPath(stroke,pen);canvas.restoreToCount(save);
                }
            }
        }
        private void add(float x,float y){
            RectF r=bounds[index];if(r.isEmpty()||n>=points.length/2)return;
            float u=Math.max(0,Math.min(1,(x-r.left)/r.width()));
            float v=Math.max(0,Math.min(1,(y-r.top)/r.height()));
            if(n==0)stroke.moveTo(x,y);else stroke.lineTo(x,y);
            points[n*2]=u;points[n*2+1]=v;n++;invalidate();
        }
        public boolean onTouchEvent(MotionEvent event){
            if(!live())return false;
            int act=event.getActionMasked();
            int device=event.getToolType(0);
            if(act==MotionEvent.ACTION_DOWN&&app.penOnly&&device!=MotionEvent.TOOL_TYPE_STYLUS
                    &&device!=MotionEvent.TOOL_TYPE_ERASER&&device!=MotionEvent.TOOL_TYPE_MOUSE)return false;
            if(act==MotionEvent.ACTION_CANCEL || event.getPointerCount()!=1 ||
                    (event.getFlags()&0x20)!=0 && android.os.Build.VERSION.SDK_INT>=33){
                tracking=-1;invalidate();return true;
            }
            if(act==MotionEvent.ACTION_DOWN){
                for(int i=0;i<count;i++)if(bounds[i].contains(event.getX(),event.getY())){
                    select(i);index=i;
                    if(info(435)==2){
                        n=0;tracking=event.getPointerId(0);stroke.reset();
                        add(event.getX(),event.getY());
                    }
                    return true;
                }
                return true;
            }
            if(tracking<0||tracking!=event.getPointerId(0))return true;
            for(int j=0;j<event.getHistorySize();j++)add(event.getHistoricalX(0,j),event.getHistoricalY(0,j));
            add(event.getX(),event.getY());
            if(act==MotionEvent.ACTION_UP){
                tracking=-1;
                if(n>0 && info(442)==index)Workspace.valueMark(doc,tool,tone,diameter,points,n);
                refresh();
            }
            return true;
        }
    }
}
