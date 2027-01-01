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
    Palette(Studio app){this.app=app;}
    View inlineDisc(){
        disc=new Disc();
        return disc;
    }
    void show(){
        LinearLayout box=app.panel();
        int room=app.getResources().getDisplayMetrics().heightPixels*2/3-app.dp(222);
        int side=Math.min(app.dp(268),Math.min(Math.max(app.dp(150),room),
                app.getResources().getDisplayMetrics().widthPixels*3/4));
        disc=new Disc();
        LinearLayout.LayoutParams layout=new LinearLayout.LayoutParams(side,side);
        layout.gravity=Gravity.CENTER_HORIZONTAL;box.addView(disc,layout);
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
            roles[i]=app.button(row,names[i],()->{Workspace.action(app.doc,55,n);update();});
        }
        app.label(box,L10n.t("藏色"));
        LinearLayout strips=app.bar(box);
        for(int i=0;i<5;i++){
            final int n=i;
            shades[i]=app.button(strips,"",()->{Bridge.pick(app.doc,4,n);update();});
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
        app.dialog(L10n.t("調色"),box).setPositiveButton(L10n.t("完成"),null)
            .setOnDismissListener(d->{if(app.doc!=0){Bridge.wheel(app.doc,3,256,0,0);app.refresh();}}).show();
    }
    private void update(){
        if(app.doc==0)return;
        if(current==null){app.refresh();disc.invalidate();return;}
        int rgb=Bridge.color(app.doc,1);
        current.setText(String.format(Locale.ROOT,"#%06X    ·    OKLCH   L %.1f",rgb,Bridge.color(app.doc,2)/10f));
        Studio.highlight(lock,Bridge.color(app.doc,3)!=0);
        for(int i=0;i<2;i++)Studio.swatch(lights[i],Workspace.info(app.doc,50+i));
        for(int i=0;i<4;i++)Studio.swatch(roles[i],Workspace.info(app.doc,60+i));
        for(int i=0;i<5;i++)Studio.swatch(shades[i],Bridge.color(app.doc,10+i));
        disc.invalidate();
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
                Bridge.wheel(app.doc,action==MotionEvent.ACTION_DOWN?0:1,256,
                    e.getX(i)/getWidth(),e.getY(i)/getHeight());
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
