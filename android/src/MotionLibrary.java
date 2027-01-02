package studio.irism.experimental;

import android.graphics.*;
import android.util.LruCache;
import android.view.*;
import android.widget.*;
import java.nio.ByteBuffer;
import java.util.concurrent.Executor;
import java.util.concurrent.Executors;

/** Only standalone mannequin thumbnails run off the UI thread. Each choice
 * is applied to the active actor on the UI thread, never to a cached scene. */
final class MotionLibrary extends HorizontalScrollView {
    private static final int W=96,H=112;
    private static final Executor WORK=Executors.newSingleThreadExecutor();
    private static final LruCache<Integer,Bitmap> CACHE=new LruCache<>(20);
    private final LinearLayout row;
    private final Studio app;
    private final Studio.Value pick;
    private final String[] labels=PoseRunner.choices(728);
    MotionLibrary(Studio host,Studio.Value onPick){
        super(host);app=host;pick=onPick;
        setBackgroundColor(DeskStyle.FIELD);setContentDescription(L10n.t("動作庫"));
        setHorizontalFadingEdgeEnabled(true);setFadingEdgeLength(host.dp(8));
        row=new LinearLayout(host);addView(row,-2,-1);
    }
    void reveal(){
        if(row.getChildCount()!=0)return;
        boolean small=app.getResources().getConfiguration().screenWidthDp<610;
        for(int i=0;i<labels.length;i++){
            LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(app.dp(small?86:102),-1);
            p.rightMargin=app.dp(2);
            row.addView(new Tile(app,i),p);
        }
    }
    private static Bitmap render(int index){
        Bitmap cached=CACHE.get(index);
        if(cached!=null)return cached;
        ByteBuffer pixels=ByteBuffer.allocateDirect(W*H*4);
        if(!Workspace.motionPreview(index,pixels,W,H))return null;
        Bitmap image=Bitmap.createBitmap(W,H,Bitmap.Config.ARGB_8888);
        image.setDensity(Bitmap.DENSITY_NONE);
        pixels.rewind();image.copyPixelsFromBuffer(pixels);CACHE.put(index,image);
        return image;
    }
    private final class Tile extends Button {
        private final int index;
        private final Paint paint=new Paint(Paint.FILTER_BITMAP_FLAG);
        private final RectF bounds=new RectF();
        private boolean pending,failed;
        Tile(Studio host,int i){
            super(host);index=i;setAllCaps(false);setText(labels[i]);setSingleLine();
            setTextSize(11);setPadding(host.dp(3),0,host.dp(3),host.dp(4));
            setMinHeight(0);setMinWidth(0);setMinimumWidth(0);setMinimumHeight(0);
            setEllipsize(android.text.TextUtils.TruncateAt.END);
            setGravity(Gravity.CENTER_HORIZONTAL|Gravity.BOTTOM);
            setTooltipText(labels[i]);setContentDescription(labels[i]);
            setBackgroundColor(DeskStyle.PANEL);setTextColor(DeskStyle.INK);
            setOnClickListener(v->{if(app.ready())pick.set(index);});
        }
        @Override protected void onDraw(Canvas c){
            Bitmap bitmap=CACHE.get(index);
            if(bitmap==null&&!pending&&!failed){
                pending=true;
                WORK.execute(()->{
                    boolean ok;
                    try{ok=render(index)!=null;}catch(RuntimeException|OutOfMemoryError unavailable){ok=false;}
                    boolean ready=ok;
                    app.runOnUiThread(()->{failed=!ready;pending=false;if(isAttachedToWindow())invalidate();});
                });
            }
            if(isPressed()||isFocused())c.drawColor(DeskStyle.SELECT);
            if(bitmap!=null){
                float edge=Math.min(getHeight()-app.dp(25),getWidth()*H/(float)W);
                float x=getWidth()*.5f,r=edge*W/(2*H);
                bounds.set(x-r,app.dp(2),x+r,app.dp(2)+edge);
                c.drawBitmap(bitmap,null,bounds,paint);
            }
            super.onDraw(c);
        }
    }
}
