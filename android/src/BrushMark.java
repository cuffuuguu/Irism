package studio.irism.experimental;

import android.graphics.*;
import android.graphics.drawable.Drawable;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.LruCache;
import java.lang.ref.WeakReference;
import java.nio.ByteBuffer;
import java.util.concurrent.Executors;
import java.util.concurrent.ExecutorService;

// Render visible rows on demand. Only the scratch document is used on the
// worker. A per-document brush (including a local texture) stays on the UI
// thread and is sampled while idle, never during a stroke.
final class BrushMark extends Drawable {
    private static final ExecutorService INK=Executors.newSingleThreadExecutor(r->new Thread(r,"Irism-tip"));
    private static final Handler MAIN=new Handler(Looper.getMainLooper());
    private static final LruCache<Integer,Bitmap> STOCK=new LruCache<>(32);
    private final WeakReference<Studio> owner;
    private final int w,h,id,size;
    private final long doc;
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);
    private boolean requested;
    private Bitmap sample;

    BrushMark(Studio app,int width,int height,int kind){
        owner=new WeakReference<>(app);
        doc=app.doc;w=width;h=height;id=kind;
        size=id<6?19:Math.max(6,Math.min(32,Workspace.info(doc,490+id)));
        paint.setColor(DeskStyle.INK);
        if(!custom())sample=STOCK.get(cacheKey());
    }
    private boolean custom(){return id>=20 && id<148;}
    private int cacheKey(){return (id<<8)|size;}
    static Bitmap stamp(long session,int id,int size){
        ByteBuffer buf=ByteBuffer.allocateDirect(224*48);
        if(!Workspace.brushMark(session,id,size,buf))return null;
        Bitmap image=Bitmap.createBitmap(224,48,Bitmap.Config.ALPHA_8);
        buf.rewind();
        image.copyPixelsFromBuffer(buf);
        return image;
    }
    private void request(){
        requested=true;
        if(custom()){scheduleSelf(this::customStamp,SystemClock.uptimeMillis()+50);return;}
        INK.execute(()->{
            Bitmap saved=STOCK.get(cacheKey());
            if(saved==null){
                long scratch=Bridge.create(32,32,1);
                if(scratch==0)return;
                try{saved=stamp(scratch,id,size);}
                finally{Bridge.drop(scratch);}
                if(saved!=null)STOCK.put(cacheKey(),saved);
            }
            final Bitmap ready=saved;
            MAIN.post(()->{sample=ready;invalidateSelf();});
        });
    }
    private void customStamp(){
        Studio s=owner.get();
        if(s==null || !s.alive() || s.doc!=doc || getCallback()==null)return;
        if(!s.ready()){scheduleSelf(this::customStamp,SystemClock.uptimeMillis()+250);return;}
        sample=stamp(s.doc,id,size);
        invalidateSelf();
    }
    public int getIntrinsicWidth(){return w;}
    public int getIntrinsicHeight(){return h;}
    public void draw(Canvas canvas){
        if(sample!=null){canvas.drawBitmap(sample,null,getBounds(),paint);return;}
        if(!requested)request();
        Rect b=getBounds();
        if(id>=3 && id<=5){
            for(int i=0;i<3;i++)canvas.drawCircle(b.centerX()+(i-1)*w*.21f,b.centerY(),h*(.10f+.05f*i),paint);
        }
    }
    public int getOpacity(){return PixelFormat.TRANSLUCENT;}
    public void setAlpha(int alpha){paint.setAlpha(alpha);invalidateSelf();}
    public void setColorFilter(ColorFilter filter){paint.setColorFilter(filter);invalidateSelf();}
}
