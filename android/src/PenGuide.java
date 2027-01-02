package studio.irism.experimental;

import android.app.Dialog;
import android.content.SharedPreferences;
import android.graphics.*;
import android.os.Build;
import android.view.*;
import android.widget.*;

// Only the knots and navigation settings are persisted. Raw samples and
// strokes have no document handle and live for one invocation of setup.
final class PenGuide {
    private final Studio app;
    private final SharedPreferences prefs;
    private float[] curve=new float[32];
    private int count;
    final PenSignals signals;
    int button(MotionEvent e,int type){return signals.button(e,type);}
    boolean scroll(MotionEvent e,CanvasTransform view){return signals.scroll(e,view);}
    private boolean custom;
    int zoom,rotation,pan;
    boolean invertZoom,invertTurn,invertPan;
    PenGuide(Studio a,SharedPreferences p){
        app=a;prefs=p;signals=new PenSignals(a,p);reset(curve);count=3;
        int n=p.getInt("pen.count",0);
        if(n>=1 && n<=16){
            float[] test=new float[32];
            for(int k=0;k<n*2;k++)test[k]=p.getFloat("pen.p"+k,Float.NaN);
            if(Workspace.validPressure(test,n)){
                count=n;curve=test;custom=p.getBoolean("pen.enabled",false);
            }
        }
        zoom=rate("ring.zoom");rotation=rate("ring.rotation");pan=rate("ring.pan");
        invertZoom=p.getBoolean("ring.zoom.reverse",false);
        invertTurn=p.getBoolean("ring.rotate.reverse",false);
        invertPan=p.getBoolean("ring.pan.reverse",false);
    }
    private int rate(String name){return Math.max(10,Math.min(400,prefs.getInt(name,100)));}
    private static void reset(float[] t){for(int i=0;i<6;i++)t[i]=i<2?.10f:i<4?.5f:.95f;}
    float map(float input){return custom?Workspace.mapPressure(input,curve,count):input;}
    void show(){if(app.ready())new Setup().start();}
    private final class Setup {
        private final Dialog dialog=new Dialog(app,android.R.style.Theme_Material_NoActionBar);
        private final LinearLayout root=app.panel();
        private final float[] points=curve.clone(),samples=new float[8192];
        private int used=count,sampleCount,step;
        private final boolean[] reversed={invertZoom,invertTurn,invertPan};
        private final int[] speeds={zoom,rotation,pan};
        private int first=app.barrel,second=app.barrel2;
        private boolean only=app.penOnly,enabled=custom,twist=app.twist;
        private final Trial pad=new Trial();
        private final Graph graph=new Graph();
        private final TextView status=new TextView(app);
        private final CheckBox toggle=new CheckBox(app);
        private final ViewFlipper pages=new ViewFlipper(app);
        private final Button next,back;
        private final PenSignals.Learn learn=signals.new Learn();
        Setup(){
            Studio.keepSystemBarsClear(root);dialog.setContentView(root);
            root.addView(pages,new LinearLayout.LayoutParams(-1,0,1));
            LinearLayout pressure=page("你希望筆壓有什麼手感？");
            hint(pressure,L10n.t("請用平常的力道，從輕到重畫幾筆。"));
            LinearLayout group=new LinearLayout(app);
            boolean wide=app.getResources().getConfiguration().screenWidthDp>=610;
            group.setOrientation(wide?LinearLayout.HORIZONTAL:LinearLayout.VERTICAL);
            pressure.addView(group,-1,-2);
            if(wide){
                group.addView(pad,new LinearLayout.LayoutParams(0,dp(220),1));
                group.addView(graph,dp(240),dp(220));
            }else{
                group.addView(pad,-1,dp(136));group.addView(graph,-1,dp(135));
            }
            status.setTextColor(DeskStyle.ACTIVE);pressure.addView(status,-1,-2);
            toggle.setText(L10n.t("使用個人曲線"));toggle.setChecked(enabled);
            toggle.setOnCheckedChangeListener((b,on)->{enabled=on;drawBoth();});
            pressure.addView(toggle,-1,-2);
            LinearLayout buttons=new LinearLayout(app);pressure.addView(buttons,-1,-2);
            button(buttons,L10n.t("自動調整筆壓"),()->{
                if(!Workspace.fitPressure(samples,sampleCount,points)){
                    status.setText(L10n.t("筆壓變化不足，請再試幾筆。"));return;}
                used=3;toggle.setChecked(true);status.setText(L10n.t("個人筆壓曲線"));drawBoth();
            });
            button(buttons,L10n.t("還原線性"),()->{
                reset(points);used=3;toggle.setChecked(false);status.setText("");drawBoth();
            });
            button(buttons,L10n.t("清除試筆"),()->{
                pad.n=0;sampleCount=0;status.setText("");drawBoth();
            });
            LinearLayout motion=page("你希望如何操作畫布？");
            app.options(motion,new String[]{L10n.t("手寫筆＋手指"),L10n.t("僅手寫筆")},only?1:0,i->only=i==1);
            app.options(motion,new String[]{L10n.t("雙指平移縮放"),L10n.t("加上旋轉")},twist?1:0,i->twist=i==1);
            hint(motion,L10n.t("手寫筆第一側鍵"));app.options(motion,app.BARRELS,first,i->first=i);
            hint(motion,L10n.t("手寫筆第二側鍵"));app.options(motion,app.BARRELS,second,i->second=i);
            String[] names={L10n.t("縮放速度"),L10n.t("旋轉速度"),L10n.t("平移速度")};
            for(int i=0;i<3;i++){
                int k=i;
                CheckBox flip=new CheckBox(app);
                TextView label=hint(motion,names[i]+"    "+speeds[i]+"%");
                LinearLayout r=new LinearLayout(app);motion.addView(r,-1,dp(46));
                SeekBar slider=new SeekBar(app);slider.setMax(78);slider.setProgress((speeds[i]-10)/5);
                slider.setContentDescription(names[i]);
                slider.setOnSeekBarChangeListener(new Studio.Slider(){
                    public void onProgressChanged(SeekBar s,int progress,boolean user){
                        if(user){speeds[k]=10+progress*5;label.setText(names[k]+"    "+speeds[k]+"%");}
                    }
                });
                r.addView(slider,new LinearLayout.LayoutParams(0,-1,1));
                flip.setText(L10n.t("轉向相反"));flip.setChecked(reversed[i]);flip.setTextSize(13);
                flip.setOnCheckedChangeListener((b,chosen)->reversed[k]=chosen);r.addView(flip);
            }
            LinearLayout keys=page("你希望如何使用快捷鍵？");
            app.button(keys,L10n.t("自訂快捷鍵"),app::shortcuts);
            app.button(keys,L10n.t("搜尋指令"),()->{dialog.dismiss();app.findCommand();});
            LinearLayout special=page("你希望如何使用特殊鍵？");
            learn.attach(special);
            dialog.setOnKeyListener((d,key,e)->step==3 && learn.key(e));
            LinearLayout footer=new LinearLayout(app);
            root.addView(footer,-1,dp(52));
            button(footer,L10n.t("略過"),dialog::dismiss);
            back=button(footer,L10n.t("上一步"),()->jump(step-1));
            next=button(footer,L10n.t("下一步"),()->jump(step+1));
            button(footer,L10n.t("完成"),this::accept);
            dialog.setOnDismissListener(d->prefs.edit().putBoolean("pen.setup.done",true).apply());
            jump(0);
        }
        void jump(int i){
            step=Math.max(0,Math.min(3,i));pages.setDisplayedChild(step);
            back.setEnabled(step>0);next.setVisibility(step==3?View.GONE:View.VISIBLE);
        }
        int dp(int v){return app.dp(v);}
        Button button(LinearLayout line,String text,Runnable action){
            Button b=new Button(app);b.setText(text);b.setTextSize(13);b.setAllCaps(false);
            b.setPadding(dp(3),dp(2),dp(3),dp(2));b.setMinWidth(0);
            b.setOnClickListener(v->action.run());
            line.addView(b,new LinearLayout.LayoutParams(0,-2,1));return b;
        }
        LinearLayout page(String title){
            ScrollView scroll=new ScrollView(app);
            pages.addView(scroll,-1,-1);LinearLayout pane=app.panel();scroll.addView(pane,-1,-2);
            pane.setPadding(dp(16),dp(10),dp(16),dp(10));
            TextView h=hint(pane,L10n.t(title));h.setTextColor(DeskStyle.ACTIVE);h.setTextSize(19);
            return pane;
        }
        TextView hint(LinearLayout pane,String text){
            TextView t=new TextView(app);t.setTextColor(DeskStyle.INK);t.setTextSize(14);
            t.setText(text);t.setPadding(0,dp(8),0,dp(8));pane.addView(t,-1,-2);return t;
        }
        void start(){
            Window w=dialog.getWindow();
            if(Build.VERSION.SDK_INT>=30)w.setDecorFitsSystemWindows(false);else root.setFitsSystemWindows(true);
            dialog.show();w.setLayout(-1,-1);root.requestApplyInsets();
        }
        void accept(){
            if(!Workspace.validPressure(points,used)){app.notice(L10n.t("無法儲存設定"));return;}
            if(!learn.save()){app.notice(L10n.t("無法儲存設定"));return;}
            count=used;curve=points.clone();custom=enabled;
            app.penOnly=only;app.twist=twist;app.barrel=first;app.barrel2=second;
            zoom=speeds[0];rotation=speeds[1];pan=speeds[2];
            invertZoom=reversed[0];invertTurn=reversed[1];invertPan=reversed[2];
            SharedPreferences.Editor e=prefs.edit().putInt("pen.count",used).putBoolean("pen.enabled",enabled)
                .putBoolean("penOnly",only).putBoolean("twist",twist).putInt("barrel",first).putInt("barrel2",second)
                .putInt("ring.zoom",zoom).putInt("ring.rotation",rotation).putInt("ring.pan",pan)
                .putBoolean("ring.zoom.reverse",invertZoom).putBoolean("ring.rotate.reverse",invertTurn)
                .putBoolean("ring.pan.reverse",invertPan);
            for(int j=0;j<used*2;j++)e.putFloat("pen.p"+j,points[j]);
            e.apply();dialog.dismiss();
        }
        void drawBoth(){pad.invalidate();graph.invalidate();}
        float out(float raw){return enabled?Workspace.mapPressure(raw,points,used):raw;}
        private final class Trial extends View {
            int n;
            final float[] x=new float[8192],y=new float[8192],p=new float[8192];
            final boolean[] start=new boolean[8192];
            final Paint brush=new Paint(Paint.ANTI_ALIAS_FLAG);
            Trial(){super(app);setBackgroundColor(Color.WHITE);brush.setColor(0xff173047);
                brush.setStrokeCap(Paint.Cap.ROUND);setContentDescription(L10n.t("試筆"));}
            void sample(MotionEvent ev,int hist,boolean pen,boolean begin){
                if(n>=p.length)return;
                boolean live=hist<0;
                x[n]=(live?ev.getX():ev.getHistoricalX(hist))/Math.max(1,getWidth());
                y[n]=(live?ev.getY():ev.getHistoricalY(hist))/Math.max(1,getHeight());
                float raw=live?ev.getPressure():ev.getHistoricalPressure(hist);
                start[n]=begin;p[n]=pen&&Float.isFinite(raw)?Math.max(0,Math.min(1,raw)):-1;
                if(p[n]>0&&sampleCount<samples.length)samples[sampleCount++]=p[n];
                if(live)status.setText(p[n]<0?L10n.t("只接受數位筆筆壓"):
                    Math.round(100*p[n])+"% → "+Math.round(100*out(p[n]))+"%    ·    "+sampleCount);
                n++;
            }
            public boolean onTouchEvent(MotionEvent ev){
                int act=ev.getActionMasked();
                if(act==MotionEvent.ACTION_DOWN)getParent().requestDisallowInterceptTouchEvent(true);
                if(ev.getPointerCount()!=1||(act!=MotionEvent.ACTION_DOWN&&act!=MotionEvent.ACTION_MOVE))return true;
                int tool=ev.getToolType(0);boolean pen=tool==MotionEvent.TOOL_TYPE_STYLUS||tool==MotionEvent.TOOL_TYPE_ERASER;
                for(int j=0;j<ev.getHistorySize();j++)sample(ev,j,pen,false);
                sample(ev,-1,pen,act==MotionEvent.ACTION_DOWN);drawBoth();return true;
            }
            protected void onDraw(Canvas c){
                float w=getWidth(),h=getHeight();
                for(int i=0;i<n;i++){
                    int j=start[i]||i==0?i:i-1;
                    brush.setStrokeWidth(Math.max(1,dp(15)*(p[i]<0?.25f:out(p[i]))));
                    c.drawLine(w*x[j],h*y[j],w*x[i],h*y[i],brush);
                }
            }
        }
        private final class Graph extends View {
            private int selected=-1;
            private final Paint line=new Paint(Paint.ANTI_ALIAS_FLAG);
            private final GestureDetector events=new GestureDetector(app,new GestureDetector.SimpleOnGestureListener(){
                @Override public boolean onDown(MotionEvent e){return true;}
                @Override public boolean onDoubleTap(MotionEvent e){
                    int i=closest(e);
                    if(i>=0&&used>1){
                        System.arraycopy(points,2*i+2,points,2*i,(used-i-1)*2);
                        used--;selected=-1;drawBoth();
                    }
                    return true;
                }
            });
            Graph(){super(app);setBackgroundColor(DeskStyle.FIELD);setContentDescription(L10n.t("筆壓曲線"));}
            float px(float raw){return dp(12)+raw*(getWidth()-dp(24));}
            float py(float val){return getHeight()-dp(12)-val*(getHeight()-dp(24));}
            int closest(MotionEvent ev){
                double distance=dp(18);int at=-1;
                for(int j=0;j<used;j++){
                    double d=Math.hypot(px(points[2*j])-ev.getX(),py(points[2*j+1])-ev.getY());
                    if(d<distance){distance=d;at=j;}
                }
                return at;
            }
            public boolean onTouchEvent(MotionEvent e){
                int act=e.getActionMasked();
                if(e.getPointerCount()!=1)return true;
                if(act==MotionEvent.ACTION_DOWN)getParent().requestDisallowInterceptTouchEvent(true);
                if(act==MotionEvent.ACTION_DOWN&&e.getEventTime()-lastUp<=ViewConfiguration.getDoubleTapTimeout()
                        &&Math.hypot(lastX-e.getX(),lastY-e.getY())<dp(16)){
                    events.onTouchEvent(e);selected=-1;return true;
                }
                events.onTouchEvent(e);
                if(act==MotionEvent.ACTION_UP||act==MotionEvent.ACTION_CANCEL){
                    if(act==MotionEvent.ACTION_UP){lastUp=e.getEventTime();lastX=e.getX();lastY=e.getY();}
                    selected=-1;return true;
                }
                float x=(e.getX()-px(0))/(px(1)-px(0)),y=(py(0)-e.getY())/(py(0)-py(1));
                if(act==MotionEvent.ACTION_DOWN){
                    selected=closest(e);int j=0;
                    while(j<used&&points[2*j]<x)j++;
                    float gap=(j<used?points[j*2]:1)-(j>0?points[j*2-2]:0);
                    if(selected<0&&gap>=.021f&&used<16){
                        System.arraycopy(points,2*j,points,2*j+2,(used-j)*2);
                        used++;selected=j;
                    }
                }
                int i=selected;
                if(i>=0&&i<used){
                    points[2*i]=Math.max(i>0?points[2*i-2]+.01f:.01f,Math.min(i+1<used?points[2*i+2]-.01f:.99f,x));
                    points[2*i+1]=Math.max(i>0?points[2*i-1]:0,Math.min(i+1<used?points[2*i+3]:1,y));
                    toggle.setChecked(true);drawBoth();
                }
                return true;
            }
            long lastUp=-1000;float lastX,lastY;
            protected void onDraw(Canvas canvas){
                line.setColor(DeskStyle.DIM);line.setAlpha(85);line.setStrokeWidth(1);
                for(int i=0;i<5;i++){
                    float v=i*.25f;
                    canvas.drawLine(px(0),py(v),px(1),py(v),line);canvas.drawLine(px(v),py(0),px(v),py(1),line);
                }
                canvas.drawLine(px(0),py(0),px(1),py(1),line);
                line.setColor(DeskStyle.ACTIVE);line.setStrokeWidth(dp(2));float x=px(0),y=py(0);
                for(int j=0;j<=used;j++){
                    float xx=j<used?px(points[j*2]):px(1),yy=j<used?py(points[j*2+1]):py(1);
                    canvas.drawLine(x,y,xx,yy,line);if(j<used)canvas.drawCircle(xx,yy,dp(5),line);
                    x=xx;y=yy;
                }
                if(sampleCount>0){
                    float raw=samples[sampleCount-1];line.setColor(0xffffc264);canvas.drawCircle(px(raw),py(out(raw)),dp(5),line);
                }
            }
        }
    }
}
