package studio.irism.experimental;

import android.graphics.*;
import android.view.*;
import android.widget.*;
import java.nio.ByteBuffer;
import java.util.Locale;

final class Palette {
    private final Studio app;
    private final Button[] shades=new Button[5], roles=new Button[4],lights=new Button[2];
    private Button lock;
    private TextView current;
    private Disc disc;
    private final Chip[] chips=new Chip[3];

    // The native wheel holds the selected ink. Store only the other colour
    // with the open document, so no duplicate RGB can drift from the wheel.
    static final class Inks {
        int alternate=0xffffff,selected;
        boolean transparent;
        int rgb(long doc,int slot){return slot==selected?Bridge.color(doc,1):alternate;}
        void select(long doc,int slot){
            if(slot==2){transparent=!transparent;return;}
            if(slot!=selected){
                int previous=Bridge.color(doc,1);
                boolean lock=Bridge.color(doc,3)!=0;
                if(lock&&!Bridge.pick(doc,1,0))return;
                boolean changed=Bridge.pick(doc,0,alternate);
                if(lock)Bridge.pick(doc,1,1);
                if(!changed)return;
                selected=slot;alternate=previous;
            }
            transparent=false;
        }
    }

    Palette(Studio app){this.app=app;}
    static android.graphics.drawable.BitmapDrawable checker(Studio app){
        int span=Math.max(2,app.dp(5));
        Bitmap tile=Bitmap.createBitmap(2*span,2*span,Bitmap.Config.ARGB_8888);
        Canvas canvas=new Canvas(tile);
        canvas.drawColor(0xffadb4b8);
        Paint paint=new Paint();paint.setColor(0xfff7f7f7);
        canvas.drawRect(0,0,span,span,paint);canvas.drawRect(span,span,2*span,2*span,paint);
        android.graphics.drawable.BitmapDrawable background=new android.graphics.drawable.BitmapDrawable(app.getResources(),tile);
        background.setTileModeXY(Shader.TileMode.REPEAT,Shader.TileMode.REPEAT);
        return background;
    }
    private final class Chip extends View {
        final int slot;
        final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
        Chip(int i,String label){
            super(app);slot=i;setFocusable(true);
            setContentDescription(label);setTooltipText(label);
            setOnClickListener(v->{
                if(!app.ready() || disc.pointer>=0)return;
                app.inks().select(app.doc,slot);update();
            });
        }
        @Override protected void onDraw(Canvas canvas){
            if(app.doc==0)return;
            int w=getWidth(),h=getHeight(),edge=app.dp(3);
            paint.setColor(0xff101418);canvas.drawRect(0,0,w,h,paint);
            paint.setColor(isPressed()||isFocused()?Color.WHITE:isSelected()?Studio.MINT:0xff8a939b);
            int p=Math.max(1,app.dp(1));
            canvas.drawRect(p,p,w-p,h-p,paint);
            if(slot!=2){
                paint.setColor(0xff000000|app.inks().rgb(app.doc,slot));
                canvas.drawRect(edge,edge,w-edge,h-edge,paint);
            }else{
                int step=Math.max(2,app.dp(5));
                for(int x=edge;x<w-edge;x+=step)for(int y=edge;y<h-edge;y+=step){
                    paint.setColor(((x-edge)/step+(y-edge)/step)%2==0?0xfff7f7f7:0xff80868d);
                    canvas.drawRect(x,y,Math.min(x+step,w-edge),Math.min(y+step,h-edge),paint);
                }
            }
        }
    }
    private void chip(FrameLayout group,int i,String label,int x,int y,int w,int h){
        Chip c=chips[i]=new Chip(i,label);
        FrameLayout.LayoutParams p=new FrameLayout.LayoutParams(app.dp(w),app.dp(h));
        p.leftMargin=app.dp(x);p.topMargin=app.dp(y);
        group.addView(c,p);
    }
    View inlineDisc(int side,boolean compact){
        LinearLayout row=new LinearLayout(app);
        row.setGravity(Gravity.CENTER);
        FrameLayout group=new FrameLayout(app);
        int block=compact?31:40,offset=compact?15:19,width=block+offset;
        int strip=compact?22:28;
        chip(group,1,L10n.t("背景色"),offset,offset,block,block);
        chip(group,0,L10n.t("前景色"),0,0,block,block);
        chip(group,2,L10n.t("透明色"),0,width+3,width,strip);
        row.addView(group,app.dp(width),app.dp(width+3+strip));
        disc=new Disc();row.addView(disc,side,side);sync();
        return row;
    }
    void sync(){
        Inks inks=app.inks();
        int active=inks.transparent?2:inks.selected;
        for(Chip c:chips){c.setSelected(c.slot==active);c.invalidate();}
        chips[inks.selected].bringToFront();
        disc.invalidate();
    }
    void show(){
        LinearLayout box=app.panel();
        int room=app.getResources().getDisplayMetrics().heightPixels*2/3-app.dp(222);
        int side=Math.min(app.dp(268),Math.min(Math.max(app.dp(150),room),
                app.getResources().getDisplayMetrics().widthPixels*3/4));
        int space=Math.max(app.dp(88),app.getResources().getDisplayMetrics().widthPixels*3/4-app.dp(59));
        box.addView(inlineDisc(Math.min(side,space),false),-1,-2);
        current=app.label(box,"");current.setGravity(Gravity.CENTER);
        LinearLayout light=app.bar(box);
        for(int i=0;i<2;i++){
            final int n=i;
            lights[i]=app.button(light,n==0?L10n.t("以現色設光源"):L10n.t("以現色設環境"),()->{
                Workspace.action(app.doc,50+n,Bridge.color(app.doc,1));
                update();
            });
        }
        lock=app.button(light,L10n.t("鎖明度"),()->{
            Bridge.pick(app.doc,1,Bridge.color(app.doc,3)==0?1:0);update();
        });
        LinearLayout row=app.bar(box);
        String[] names={L10n.t("固有"),L10n.t("受光"),L10n.t("反射"),L10n.t("陰影")};
        for(int i=0;i<4;i++){
            final int n=i;
            roles[i]=app.button(row,names[i],()->{if(Workspace.action(app.doc,55,n))app.inks().transparent=false;update();});
        }
        android.app.AlertDialog[] panel={null};
        Button glaze=app.button(box,L10n.t("藏色筆"),()->{panel[0].dismiss();app.glazeBrush();});
        boolean usingGlaze=app.tool==Board.DRAW && app.tip==3;
        glaze.setSelected(usingGlaze);
        glaze.setTextColor(usingGlaze?Color.WHITE:Studio.MINT);
        glaze.setBackgroundColor(usingGlaze?DeskStyle.SELECT:DeskStyle.HEADER_BG);
        LinearLayout strips=app.bar(box);
        for(int i=0;i<5;i++){
            final int n=i;
            shades[i]=app.button(strips,"",()->{if(Bridge.pick(app.doc,4,n))app.inks().transparent=false;update();});
            shades[i].setContentDescription((L10n.t("藏色") + " ")+(i+1));
        }
        String[] levels={L10n.t("光源強度"),L10n.t("環境反射"),L10n.t("陰影深度")};
        for(int i=0;i<3;i++){
            final int field=52+i;
            app.range(box,levels[i],0,100,Workspace.info(app.doc,field),"%",n->{
                Workspace.action(app.doc,field,n);update();
            });
        }
        update();
        panel[0]=app.dialog(L10n.t("調色"),box).setPositiveButton(L10n.t("完成"),null)
            .setOnDismissListener(d->{if(app.doc!=0){Bridge.wheel(app.doc,3,256,0,0);app.refresh();}}).show();
    }
    private void update(){
        if(app.doc==0)return;
        if(current==null){sync();app.refresh();return;}
        int rgb=Bridge.color(app.doc,1);
        current.setText(app.inks().transparent?L10n.t("透明色"):
                String.format(Locale.ROOT,"#%06X    ·    OKLCH   L %.1f",rgb,Bridge.color(app.doc,2)/10f));
        Studio.highlight(lock,Bridge.color(app.doc,3)!=0);
        for(int i=0;i<2;i++)Studio.swatch(lights[i],Workspace.info(app.doc,50+i));
        for(int i=0;i<4;i++)Studio.swatch(roles[i],Workspace.info(app.doc,60+i));
        for(int i=0;i<5;i++)Studio.swatch(shades[i],Bridge.color(app.doc,10+i));
        sync();app.refresh();
    }

    private final class Disc extends View {
        final ByteBuffer bytes=ByteBuffer.allocateDirect(256*256*4);
        final Bitmap image=Bitmap.createBitmap(256,256,Bitmap.Config.ARGB_8888);
        final Paint paint=new Paint(Paint.FILTER_BITMAP_FLAG);
        final Rect rect=new Rect();
        int pointer=-1, display=-1, locked=-1;
        long session;
        private boolean changed=true;
        Disc(){super(app);setContentDescription(L10n.t("OKLCH 色環"));}
        protected void onDraw(Canvas c){
            if(app.doc==0)return;
            int rgb=Bridge.color(app.doc,1), lockState=Bridge.color(app.doc,3);
            if(changed || display!=rgb || locked!=lockState || session!=app.doc){
                if(!Bridge.render(app.doc,bytes,256))return;
                bytes.rewind();image.copyPixelsFromBuffer(bytes);
                changed=false;display=rgb;locked=lockState;session=app.doc;
            }
            rect.set(0,0,getWidth(),getHeight());c.drawBitmap(image,null,rect,paint);
        }
        @Override protected void onDetachedFromWindow(){
            if(pointer>=0 && session!=0 && app.doc==session)Bridge.wheel(session,3,256,0,0);
            pointer=-1;super.onDetachedFromWindow();
        }
        public boolean onTouchEvent(MotionEvent e){
            if(app.doc==0 || getWidth()==0 || getHeight()==0)return false;
            int action=e.getActionMasked();
            if(action==MotionEvent.ACTION_DOWN){
                if(current==null && !app.ready())return false;
                pointer=e.getPointerId(0);getParent().requestDisallowInterceptTouchEvent(true);
            }
            if(pointer<0)return true;
            int i=e.findPointerIndex(pointer);
            if(i<0 || action==MotionEvent.ACTION_CANCEL){
                Bridge.wheel(app.doc,3,256,0,0);pointer=-1;
            }else if(action==MotionEvent.ACTION_DOWN || action==MotionEvent.ACTION_MOVE){
                if(Bridge.wheel(app.doc,action==MotionEvent.ACTION_DOWN?0:1,256,
                    e.getX(i)/getWidth(),e.getY(i)/getHeight()))app.inks().transparent=false;
            }else if((action==MotionEvent.ACTION_UP || action==MotionEvent.ACTION_POINTER_UP)
                    && e.getActionIndex()==i){
                Bridge.wheel(app.doc,2,256,0,0);pointer=-1;
            }
            if(pointer<0)getParent().requestDisallowInterceptTouchEvent(false);
            changed=true;
            update();return true;
        }
    }
}
