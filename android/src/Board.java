package studio.irism.experimental;

import android.graphics.*;
import android.os.Build;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import java.nio.ByteBuffer;

// A second finger cancels a tentative touch edit before navigation. A pen
// keeps its stream until lift even when another pointer starts or leaves.
final class Board extends View {
    static final int DRAW=0, RECT=1, ELLIPSE=2, LASSO=3, WAND=4, BUCKET=5,
            MOVE=6, PICK=7, PAN=-1, FIGURE=-2, CLEAN=25;
    private final Studio app;
    private final CanvasTransform view;
    private final Bitmap image;
    private ByteBuffer fallback, selection;
    private Bitmap border;
    private final Paint paint=new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Paint outline=new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path=new Path();
    private final RectF rect=new RectF();
    private boolean dirty=true, full=true, navigated;
    private int ownerSource;
    private int owner=-1, pairA=-1, pairB=-1;
    private int operation, tip;
    private float startX,startY, x,y, force,firstAngle,hoverX,hoverY;
    private boolean hover;
    private int previousCombine=-1;
    private static boolean pathTool(int id){return id==LASSO || id>=12 && id<=19 || id>=25 && id<=28;}
    private static boolean liquid(int id){return id>=16&&id<=19;}
    private static boolean rectangle(int id){return id==RECT || id==9 || id==20;}
    private static boolean ellipse(int id){return id==ELLIPSE || id==10 || id==22;}
    private static boolean line(int id){return id==8 || id==11 || id==21 || id==23 || id==24 || id==29;}

    Board(Studio app,int width,int height){
        super(app);
        this.app=app;
        view=new CanvasTransform(width,height);
        image=Bitmap.createBitmap(width,height,Bitmap.Config.ARGB_8888);
        image.setDensity(Bitmap.DENSITY_NONE);
        outline.setStyle(Paint.Style.STROKE);
        outline.setStrokeJoin(Paint.Join.ROUND);
        setBackgroundColor(0xff141619);
        setContentDescription(L10n.t("繪圖畫布，雙指平移縮放"));
    }
    boolean busy(){return owner>=0 || pairA>=0;}
    Bitmap workspaceBitmap(){return image;}
    CanvasTransform workspaceView(){return view;}
    void changed(){dirty=true;postInvalidateOnAnimation();}
    void center(){view.center();invalidate();}
    void translate(float dx,float dy){view.translate(dx,dy);postInvalidateOnAnimation();}
    void changeView(float factor,float angle,boolean flip){
        if(!busy()){view.change(factor,angle,flip);invalidate();}
    }
    boolean matches(int width,int height){
        return width==view.width && height==view.height && !image.isRecycled();
    }
    void trimScratch(){
        // Neither buffer owns document state. Keep the visible bitmap and
        // selection outline, both of which are still used by the compositor.
        fallback=selection=null;
    }
    void release(){
        image.recycle();
        if(border!=null)border.recycle();
        trimScratch();
    }
    @Override protected void onSizeChanged(int w,int h,int ow,int oh){
        cancel(); view.resize(w,h);
    }
    void updateSelection(){
        if(Workspace.info(app.doc,16)==0){
            if(border!=null)border.recycle();
            border=null;
            invalidate();
            return;
        }
        int w=view.width,h=view.height;
        if(selection==null)selection=ByteBuffer.allocateDirect(w*h);
        selection.clear();
        if(!Workspace.selection(app.doc,selection)){
            if(border!=null)border.recycle();
            border=null;
            invalidate();
            return;
        }
        if(border==null)border=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);
        border.setDensity(Bitmap.DENSITY_NONE);
        // Trace just the inside boundary. Leave colours unchanged on both sides.
        byte[] prev=new byte[w],row=new byte[w],next=new byte[w];
        int[] edge=new int[w];
        selection.rewind();selection.get(row);
        for(int v=0;v<h;v++){
            if(v+1<h)selection.get(next);
            for(int u=0;u<w;u++){
                boolean on=row[u]!=0 && (u==0 || u==w-1 || v==0 || v==h-1 ||
                        row[u-1]==0 || row[u+1]==0 || prev[u]==0 || next[u]==0);
                edge[u]=!on?0:((u+v)&8)==0?Color.BLACK:Color.WHITE;
            }
            border.setPixels(edge,0,w,0,v,w,1);
            byte[] recycled=prev;prev=row;row=next;next=recycled;
        }
        invalidate();
    }
    @Override protected void onDraw(Canvas c){
        if(app.doc==0 || image.isRecycled())return;
        boolean editing=app.drafting.active();
        if(dirty&&!editing){
            if(BitmapRenderer.renderBitmap(app.doc,image,full)){
                dirty=full=false;
            }else{
                full=true;
                if(fallback==null)fallback=ByteBuffer.allocateDirect(view.width*view.height*4);
                fallback.clear();
                if(Bridge.render(app.doc,fallback,0)){
                    fallback.rewind();image.copyPixelsFromBuffer(fallback);dirty=false;
                }
            }
        }
        c.save();
        c.translate(view.centerX(),view.centerY());
        c.rotate(view.angle);
        c.scale(view.flipped?-view.scale:view.scale,view.scale);
        c.translate(-view.width/2f,-view.height/2f);
        paint.setFilterBitmap(view.scale<3f);
        if(editing){
            app.drafting.draw(c,view);
            c.restore();app.meter(view.scale,0);return;
        }
        c.drawBitmap(image,0,0,paint);
        if(border!=null){
            c.save();
            if(owner>=0 && operation==MOVE)c.translate(x-startX,y-startY);
            c.drawBitmap(border,0,0,null);c.restore();
        }
        if(owner>=0 && operation!=DRAW && operation!=PAN){
            rect.set(Math.min(startX,x),Math.min(startY,y),Math.max(startX,x),Math.max(startY,y));
            if(operation==MOVE && border==null)rect.set(x-startX,y-startY,view.width+x-startX,view.height+y-startY);
            // Local correction is only committed on UP. Trace the brush footprint
            // without touching the source or creating an effect during the drag.
            if(operation==CLEAN){
                c.save();c.clipRect(0,0,view.width,view.height);
                outline.setStrokeWidth(Workspace.info(app.doc,379));
                outline.setStrokeCap(Paint.Cap.ROUND);outline.setColor(0x5351dfca);
                if(path.isEmpty())c.drawPoint(x,y,outline);else c.drawPath(path,outline);
                outline.setStrokeCap(Paint.Cap.BUTT);c.restore();
            }
            for(int pass=0;pass<2;pass++){
                outline.setColor(pass==0?0xc0000000:0xffe2fff9);
                outline.setStrokeWidth((pass==0?4f:1.5f)/view.scale);
                if(rectangle(operation))c.drawRect(rect,outline);
                else if(ellipse(operation))c.drawOval(rect,outline);
                else if(line(operation))c.drawLine(startX,startY,x,y,outline);
                else if(pathTool(operation)){
                    if(operation!=CLEAN&&!liquid(operation))c.drawPath(path,outline);
                    if(operation==LASSO)c.drawLine(startX,startY,x,y,outline);
                    else {
                        float radius=liquid(operation)?Workspace.info(app.doc,335)*0.5f:
                                operation>=25?Workspace.info(app.doc,379)*0.5f:app.dp(8)/view.scale;
                        c.drawCircle(x,y,Math.max(2f/view.scale,radius),outline);
                    }
                }
                else if(operation==MOVE){
                    if(border==null)c.drawRect(rect,outline);
                    c.drawLine(startX,startY,x,y,outline);
                }else c.drawCircle(x,y,app.dp(9)/view.scale,outline);
            }
        }
        c.restore();
        if(hover && owner<0 && pairA<0 && (app.tool==DRAW || app.tool==CLEAN || liquid(app.tool)) && view.contains(hoverX,hoverY)){
            int diameter=app.tool==DRAW?app.size:Workspace.info(app.doc,liquid(app.tool)?335:379);
            float radius=Math.max(2f,view.scale*diameter*0.5f);
            outline.setStrokeWidth(3);outline.setColor(0xa0000000);
            c.drawCircle(hoverX,hoverY,radius,outline);
            outline.setStrokeWidth(1);outline.setColor(Color.WHITE);
            c.drawCircle(hoverX,hoverY,radius,outline);
        }
        app.meter(view.scale,force);
    }
    private static boolean pen(int type){
        return type==MotionEvent.TOOL_TYPE_STYLUS || type==MotionEvent.TOOL_TYPE_ERASER;
    }
    // A touchscreen stream can lack an explicit tool type (e.g. API 26
    // injected touch). Keep that stream subject to all finger restrictions.
    private static int toolType(MotionEvent e,int i) {
        int type=e.getToolType(i);
        return type==MotionEvent.TOOL_TYPE_UNKNOWN && e.isFromSource(InputDevice.SOURCE_TOUCHSCREEN)
            ? MotionEvent.TOOL_TYPE_FINGER : type;
    }

    private boolean sample(MotionEvent e,int i,int n,int phase){
        boolean live=n<0;
        float sx=live?e.getX(i):e.getHistoricalX(i,n);
        float sy=live?e.getY(i):e.getHistoricalY(i,n);
        if(!Float.isFinite(sx)||!Float.isFinite(sy))return false;
        if(phase==0){
            if(operation!=PAN && !view.contains(sx,sy))return false;
            startX=view.toX(sx,sy);startY=view.toY(sx,sy);
            path.rewind();path.moveTo(startX,startY);
        }
        if(operation==PAN){
            if(phase==0)view.anchor(sx,sy,1);
            else view.move(sx,sy,1);
            return true;
        }
        x=view.toX(sx,sy);y=view.toY(sx,sy);
        if(operation==FIGURE)return app.drafting.drag(phase,x/view.width,y/view.height);
        if(operation!=DRAW){
            if(pathTool(operation) && phase==1)path.lineTo(x,y);
            return Workspace.gesture(app.doc,operation,phase,x,y);
        }
        boolean stylus=pen(toolType(e,i));
        float pressure=live?e.getPressure(i):e.getHistoricalPressure(i,n);
        force=stylus && Float.isFinite(pressure)?Math.min(1f,Math.max(0f,pressure)):0;
        float tx=Float.NaN,ty=Float.NaN;
        if(stylus){
            float tilt=live?e.getAxisValue(MotionEvent.AXIS_TILT,i):e.getHistoricalAxisValue(MotionEvent.AXIS_TILT,i,n);
            float direction=live?e.getOrientation(i):e.getHistoricalOrientation(i,n);
            double deg=Math.toDegrees(tilt);
            tx=(float)(deg*Math.sin(direction));
            ty=(float)(-deg*Math.cos(direction));
        }
        int ms=(int)(live?e.getEventTime():e.getHistoricalEventTime(n));
        return Bridge.point(app.doc,phase==0,x,y,stylus?app.guide.map(force):1f,stylus?3:0,tip,app.size,app.curve,
                tx,ty,ms,e.getButtonState(),app.opacity);
    }
    private void restoreCombine(){
        if(previousCombine>=0 && app.doc!=0)Workspace.action(app.doc,40,previousCombine);
        previousCombine=-1;
    }
    private void rollback(){
        if(owner>=0 && app.doc!=0){
            if(operation==DRAW)Bridge.action(app.doc,1,0);
            else if(operation==FIGURE)app.drafting.drag(3,0,0);
            else if(operation!=PAN)Workspace.gesture(app.doc,operation,3,x,y);
            changed();
        }
        restoreCombine();
        owner=-1; ownerSource=0; force=0;
    }
    void cancel(){
        rollback();
        pairA=pairB=-1;navigated=hover=false;
    }
    private void twoFinger(MotionEvent e,boolean first){
        int a=e.findPointerIndex(pairA), b=e.findPointerIndex(pairB);
        if(a<0 || b<0){pairA=pairB=-1;return;}
        float ax=e.getX(a),ay=e.getY(a), bx=e.getX(b),by=e.getY(b);
        float span=Math.max(app.dp(12),(float)Math.hypot(bx-ax,by-ay));
        float angle=(float)Math.toDegrees(Math.atan2(by-ay,bx-ax));
        if(first){
            firstAngle=angle;
            view.anchor((ax+bx)/2,(ay+by)/2,span);
        }else view.move((ax+bx)/2,(ay+by)/2,span,app.twist?angle-firstAngle:0);
        postInvalidateOnAnimation();
    }
    private void startPair(MotionEvent e){
        int a=-1;
        for(int i=0;i<e.getPointerCount();i++){
            if(toolType(e,i)!=MotionEvent.TOOL_TYPE_FINGER)continue;
            if(a<0){a=e.getPointerId(i);continue;}
            navigated=true;pairA=a;pairB=e.getPointerId(i);
            twoFinger(e,true);
            return;
        }
    }
    private static int source(MotionEvent event,int index){
        int type=toolType(event,index);
        return pen(type)?2:type==MotionEvent.TOOL_TYPE_FINGER?1:type==MotionEvent.TOOL_TYPE_MOUSE?3:0;
    }
    private int route(MotionEvent e,int action,int index){
        int phase;
        switch(action){
            case MotionEvent.ACTION_DOWN:phase=4;break;
            case MotionEvent.ACTION_POINTER_DOWN:phase=0;break;
            case MotionEvent.ACTION_MOVE:phase=1;break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_POINTER_UP:phase=2;break;
            case MotionEvent.ACTION_CANCEL:return CanvasTransform.route(3,ownerSource,0,0);
            default:return 0;
        }
        int id=e.getPointerId(index), owned=owner>=0?e.findPointerIndex(owner):-1;
        int flags=(app.penOnly?2:0)|((app.tool==PAN||app.space)?4:0)|(navigated?8:0);
        if(phase==0||phase==4){
            int fingers=0;
            for(int k=0;k<e.getPointerCount();k++)if(source(e,k)==1)fingers++;
            if(fingers>=2)flags|=1;
        }
        if(owner==id||pairA==id||pairB==id)flags|=16;
        if(Build.VERSION.SDK_INT>=33 && (e.getFlags()&MotionEvent.FLAG_CANCELED)!=0)flags|=32;
        if(owner>=0&&owned<0)flags|=64;
        return CanvasTransform.route(phase,pairA>=0?4:ownerSource,
            source(e,phase==1&&owned>=0?owned:index),flags);
    }
    @Override public boolean onTouchEvent(MotionEvent e){
        if(app.doc==0 || app.loading || image.isRecycled())return false;
        int action=e.getActionMasked(),i=e.getActionIndex();
        int decision=route(e,action,i);
        if((decision&1)!=0)cancel();
        if((decision&16)!=0){startPair(e);return true;}
        if((decision&32)!=0){pairA=pairB=-1;return true;}
        if((decision&2)!=0){
            if(app.drafting.active()){
                operation=(app.space||e.isButtonPressed(MotionEvent.BUTTON_TERTIARY))?PAN:FIGURE;
                if(sample(e,i,-1,0)){owner=e.getPointerId(i);ownerSource=source(e,i);}
                return true;
            }
            int type=toolType(e,i);
            boolean stylus=pen(type);
            tip=type==MotionEvent.TOOL_TYPE_ERASER?2:app.tip;
            operation=type==MotionEvent.TOOL_TYPE_ERASER?DRAW:app.tool;
            int side=!stylus?0:e.isButtonPressed(MotionEvent.BUTTON_STYLUS_PRIMARY)?app.barrel:
                    e.isButtonPressed(MotionEvent.BUTTON_STYLUS_SECONDARY)?app.barrel2:0;
            boolean selecting=operation>=RECT && operation<=WAND;
            boolean alt=app.alt || (e.getMetaState() & android.view.KeyEvent.META_ALT_ON)!=0;
            boolean shift=(e.getMetaState() & android.view.KeyEvent.META_SHIFT_ON)!=0 || app.shift;
            if(shift&&(e.getMetaState()&(KeyEvent.META_CTRL_ON|KeyEvent.META_META_ON))!=0){
                float sx=e.getX(i),sy=e.getY(i);
                if(view.contains(sx,sy)&&Workspace.action(app.doc,1630,
                        ((int)view.toY(sx,sy))*view.width+(int)view.toX(sx,sy)))app.refreshWorkspace();
                return true;
            }
            int mapped=app.guide.button(e,type);
            if(mapped==0)mapped=CanvasTransform.button(side,(app.space?1:0)|
                (e.isButtonPressed(MotionEvent.BUTTON_SECONDARY)?2:0)|
                (e.isButtonPressed(MotionEvent.BUTTON_TERTIARY)?4:0)|
                (selecting?8:0)|(shift?16:0)|(alt?32:0));
            if(mapped==1)operation=PICK;
            else if(mapped==2)operation=PAN;
            else if(mapped==3){tip=2;operation=DRAW;}
            else if(mapped==4)return true;
            else if(mapped>=5){
                previousCombine=Workspace.info(app.doc,40);
                Workspace.action(app.doc,40,mapped-4);
            }
            if(operation==CLEAN && Workspace.info(app.doc,393)==0){
                app.notice(L10n.t("請選擇可編輯的線稿圖層"));return true;
            }
            // 0x100 keeps the original nib/pressure curve for transparent ink.
            if(operation==DRAW && tip!=2 && app.inks().transparent)tip|=0x100;
            if(operation==DRAW && (Bridge.info(app.doc,5)==0 || Workspace.info(app.doc,12)!=0)){
                app.notice(L10n.t("請選擇可見且未鎖定的圖層"));return true;
            }
            if(sample(e,i,-1,0)){
                owner=e.getPointerId(i);ownerSource=source(e,i);
                if(operation==DRAW || liquid(operation))changed(); else invalidate();
            }else restoreCombine();
            return true;
        }
        if(pairA>=0){
            if((decision&4)!=0)twoFinger(e,false);
            return true;
        }
        if(owner<0)return true;
        int index=e.findPointerIndex(owner);
        if(index<0){cancel();return true;}
        if((decision&4)!=0){
            if(operation==DRAW || pathTool(operation)){
                for(int k=0;k<e.getHistorySize();k++)sample(e,index,k,1);
            }
            sample(e,index,-1,1);
            if(operation==DRAW || liquid(operation))changed();else postInvalidateOnAnimation();
        }else if((decision&8)!=0){
            if(operation==FIGURE){
                if(!sample(e,index,-1,2))app.drafting.drag(3,0,0);
                owner=-1;ownerSource=0;force=0;
                app.drafting.afterDrag();return true;
            }
            if(operation==DRAW)Bridge.action(app.doc,0,0);
            else if(operation!=PAN && !sample(e,index,-1,2)){
                Workspace.gesture(app.doc,operation,3,x,y);
                if(operation>=8)app.notice(L10n.t("無法套用目前工具，請確認圖層及選取範圍"));
            }
            restoreCombine();
            int finished=operation;
            owner=-1;force=0;ownerSource=0;
            app.finishEdit(finished);
            if(Bridge.info(app.doc,6)!=0)app.notice(L10n.t("記憶體不足，請確認此筆是否保留"));
        }
        return true;
    }
    @Override public boolean onHoverEvent(MotionEvent event){
        hover=event.getActionMasked()!=MotionEvent.ACTION_HOVER_EXIT && pen(event.getToolType(0));
        hoverX=event.getX();hoverY=event.getY();
        postInvalidateOnAnimation();
        return super.onHoverEvent(event);
    }
    @Override public boolean onGenericMotionEvent(MotionEvent e){
        if(!busy() && app.guide.scroll(e,view)){postInvalidateOnAnimation();return true;}
        if(!busy() && e.isFromSource(InputDevice.SOURCE_CLASS_POINTER) &&
                e.getActionMasked()==MotionEvent.ACTION_SCROLL){
            float x=e.getAxisValue(MotionEvent.AXIS_HSCROLL),y=e.getAxisValue(MotionEvent.AXIS_VSCROLL);
            if(!Float.isFinite(x)||!Float.isFinite(y))return false;
            PenGuide guide=app.guide;
            if((e.getMetaState()&KeyEvent.META_ALT_ON)!=0){
                view.change(1,(Math.abs(y)>Math.abs(x)?y:x)*(guide.invertTurn?1:-1)*5f*guide.rotation/100,false);
            }else{
                float rate=x!=0?guide.pan*(guide.invertPan?-1:1):guide.zoom*(guide.invertZoom?-1:1);
                view.scroll(e.getX(),e.getY(),x*rate/100,y*rate/100);
            }
            postInvalidateOnAnimation();return true;
        }
        return super.onGenericMotionEvent(e);
    }
}
