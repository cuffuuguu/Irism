package studio.irism.experimental;

import android.app.AlertDialog;
import android.app.Dialog;
import android.content.Context;
import android.graphics.*;
import android.os.Build;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.nio.ByteBuffer;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;

/** Only the reviewed 20 landmarks go into a new editable scene. */
final class PhotoPose extends View {
    private static final ExecutorService WORK=Executors.newSingleThreadExecutor();
    private static final String[][] MODELS={
        {"detector.bin","17f2507f241ddde51f2d360abdca440fd3e9ed44eb089e5469b62a9071d7a574"},
        {"landmarks.bin","27dc083df45052162433c898a9d8a3d23bb3a1206e9e522c64f55f5b6de4e874"}
    };
    private static final int[] PARENTS={0,1,2,1,4,5,6,1,8,9,10,0,12,13,14,0,16,17,18};
    private final String[] NAMES={
        L10n.t("骨盆"),L10n.t("胸腔"),L10n.t("頸部"),L10n.t("頭部"),
        L10n.t("右肩"),L10n.t("右肘"),L10n.t("右腕"),L10n.t("右手"),
        L10n.t("左肩"),L10n.t("左肘"),L10n.t("左腕"),L10n.t("左手"),
        L10n.t("右髖"),L10n.t("右膝"),L10n.t("右踝"),L10n.t("右腳尖"),
        L10n.t("左髖"),L10n.t("左膝"),L10n.t("左踝"),L10n.t("左腳尖")};

    private static String hash(InputStream in,OutputStream out)throws Exception {
        MessageDigest md=MessageDigest.getInstance("SHA-256");
        byte[] buf=new byte[65536];
        int total=0;
        for(int n;(n=in.read(buf))!=-1;){
            total+=n;
            if(total>32*1024*1024)throw new IOException();
            md.update(buf,0,n);
            if(out!=null)out.write(buf,0,n);
        }
        if(total==0)throw new IOException();
        StringBuilder text=new StringBuilder(64);
        for(byte b:md.digest())text.append(String.format(java.util.Locale.ROOT,"%02x",b&255));
        return text.toString();
    }

    private static File models(Context app)throws Exception {
        File dir=new File(app.getNoBackupFilesDir(),"photo-v1");
        if(!dir.isDirectory() && !dir.mkdirs())throw new IOException();
        for(String[] model:MODELS){
            String name=model[0],expected=model[1];
            File dst=new File(dir,name);
            if(dst.isFile() && dst.length()>0 && dst.length()<=32*1024*1024)try(InputStream in=new FileInputStream(dst)){
                if(expected.equals(hash(in,null)))continue;
            }
            File part=File.createTempFile("photo-",".part",dir);
            try{
                try(InputStream in=app.getAssets().open("photo/"+name);
                    FileOutputStream out=new FileOutputStream(part)){
                    if(!expected.equals(hash(in,out)))throw new IOException();
                    out.getFD().sync();
                }
                if(!part.renameTo(dst))throw new IOException();
            }finally{if(part.exists())part.delete();}
        }
        return dir;
    }

    static void show(Studio app,File photo){
        if(!app.ready()){photo.delete();return;}
        final long doc=app.doc;
        if(Bridge.info(doc,2)>=MemoryBudget.layers()){
            photo.delete();
            app.notice(L10n.t("已達圖層上限，請先騰出一層再置入圖片"));
            return;
        }
        final AtomicBoolean stopped=new AtomicBoolean();
        AlertDialog loading=new AlertDialog.Builder(app).setTitle(L10n.t("正在計算姿勢"))
            .setNegativeButton(android.R.string.cancel,null).show();
        loading.setOnDismissListener(d->stopped.set(true));
        WORK.execute(()->{
            Bitmap picture=null;
            float[] estimate=null;
            try{
                if(stopped.get())return;
                ByteBuffer buffer=ByteBuffer.allocateDirect(1440*1440*4);
                int pair=Workspace.photoDecode(photo.getAbsolutePath(),buffer);
                int w=pair>>>16,h=pair&65535;
                if(w>=32 && h>=32 && w<=1440 && h<=1440 && !stopped.get()){
                    buffer.clear();buffer.limit(w*h*4);
                    Bitmap bitmap=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);
                    bitmap.copyPixelsFromBuffer(buffer);
                    picture=bitmap;
                    buffer.rewind();
                    File dir=models(app.getApplicationContext());
                    if(!stopped.get()){
                        estimate=Workspace.photoDetect(dir.getAbsolutePath(),buffer.slice(),w,h);
                    }
                }
            }catch(Exception|OutOfMemoryError unavailable){
                // Missing model or no reliable detection still permits manual markup.
            }finally{photo.delete();}
            final Bitmap image=picture;
            final float[] detected=estimate;
            app.runOnUiThread(()->{
                boolean visible=app.alive()&&loading.isShowing()&&!stopped.get();
                if(app.alive()&&loading.isShowing())loading.dismiss();
                if(!visible||!app.ready()||doc!=app.doc){
                    if(image!=null)image.recycle();
                    return;
                }
                if(image==null){app.notice(L10n.t("無法讀取照片"));return;}
                new PhotoPose(app,image,detected).review();
            });
        });
    }

    private final Studio app;
    private final long doc;
    private final Bitmap bitmap;
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);
    private final RectF area=new RectF();
    private final boolean detected;
    private final float[] baseline,points;
    private int active, pointer=-1;
    private Button joint,apply;
    private float oldX,oldY;
    private static boolean usable(float[] p){
        if(p==null||p.length!=40)return false;
        for(float a:p)if(!(a>=0f&&a<=1f))return false;
        return true;
    }

    private PhotoPose(Studio app,Bitmap image,float[] estimate){
        super(app);
        this.app=app;
        doc=app.doc;
        bitmap=image;
        detected=usable(estimate);
        baseline=detected?estimate.clone():new float[]{
            .50f,.52f,.50f,.30f,.50f,.20f,.50f,.11f,
            .35f,.23f,.30f,.38f,.27f,.50f,.26f,.55f,
            .65f,.23f,.70f,.38f,.73f,.50f,.74f,.55f,
            .42f,.52f,.40f,.72f,.38f,.91f,.33f,.95f,
            .58f,.52f,.60f,.72f,.62f,.91f,.67f,.95f};
        if(!detected){
            float s=Math.min(1.5f,.68f*image.getHeight()/image.getWidth());
            for(int i=0;i<40;i+=2)baseline[i]=.5f+(baseline[i]-.5f)*s;
        }
        points=baseline.clone();
        setContentDescription(L10n.t("關節微調"));
        setBackgroundColor(0xff15171a);
    }
    private Button add(LinearLayout row,String title,OnClickListener fn){
        Button b=new Button(app);
        b.setText(title);b.setAllCaps(false);b.setTextSize(14);
        b.setTextColor(Studio.TEXT);b.setBackgroundColor(0xff333940);
        b.setOnClickListener(fn);
        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(0,-1,1f);
        params.setMargins(app.dp(2),app.dp(3),app.dp(2),app.dp(3));
        row.addView(b,params);return b;
    }
    private void review(){
        Dialog dialog=new Dialog(app,android.R.style.Theme_Material_NoActionBar);
        LinearLayout body=new LinearLayout(app);
        body.setOrientation(LinearLayout.VERTICAL);body.setBackgroundColor(Studio.BAR);
        if(Build.VERSION.SDK_INT>=30) {
            dialog.getWindow().setDecorFitsSystemWindows(false);
            body.setOnApplyWindowInsetsListener((v,insets)->{
                Insets safe=insets.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout());
                v.setPadding(safe.left,safe.top,safe.right,safe.bottom);return insets;
            });
        }else body.setFitsSystemWindows(true);
        TextView title=new TextView(app);
        title.setText(detected?L10n.t("自動定位 · 請確認關節位置"):L10n.t("手動標記 · 拖曳關節對齊照片"));
        title.setTextColor(Studio.MINT);title.setTextSize(15);
        title.setPadding(app.dp(12),app.dp(8),app.dp(12),app.dp(8));
        body.addView(title);
        body.addView(this,new LinearLayout.LayoutParams(-1,0,1f));

        LinearLayout row=new LinearLayout(app);
        LinearLayout actions=new LinearLayout(app);
        body.addView(row,-1,app.dp(50));
        body.addView(actions,-1,app.dp(54));
        joint=add(row,NAMES[0],v->new AlertDialog.Builder(app).setTitle(L10n.t("關節"))
            .setSingleChoiceItems(NAMES,active,(d,i)->{
                active=i;d.dismiss();refresh();
            }).show());
        add(row,L10n.t("重設"),v->{System.arraycopy(baseline,0,points,0,40);refresh();});
        add(actions,L10n.t("取消"),v->dialog.dismiss());
        apply=add(actions,L10n.t("新增參考層"),v->{
            if(!app.ready()||app.doc!=doc){dialog.dismiss();return;}
            if(!Workspace.photoSet(doc,points,bitmap.getWidth(),bitmap.getHeight())){
                app.notice(L10n.t("請調整重疊的關節，或檢查圖層限制"));return;
            }
            dialog.dismiss();app.refreshWorkspace();
        });
        apply.setTextColor(Studio.MINT);
        refresh();
        dialog.setContentView(body);
        dialog.show();
        dialog.getWindow().setLayout(-1,-1);
        body.requestApplyInsets();
    }
    private void refresh(){
        joint.setText(NAMES[active]);
        apply.setEnabled(detected||!Arrays.equals(points,baseline));
        apply.setAlpha(apply.isEnabled()?1f:.45f);
        invalidate();
    }
    private float x(int i){return area.left+area.width()*points[2*i];}
    private float y(int i){return area.top+area.height()*points[2*i+1];}
    @Override protected void onDraw(Canvas canvas){
        float fit=Math.min((float)getWidth()/bitmap.getWidth(),(float)getHeight()/bitmap.getHeight());
        float w=bitmap.getWidth()*fit,h=bitmap.getHeight()*fit;
        area.set((getWidth()-w)*.5f,(getHeight()-h)*.5f,(getWidth()+w)*.5f,(getHeight()+h)*.5f);
        canvas.drawBitmap(bitmap,null,area,paint);
        for(int layer=0;layer<2;layer++){
            paint.setColor(layer==0?Color.BLACK:Studio.MINT);
            paint.setStrokeWidth(app.dp(layer==0?4:2));
            for(int i=1;i<20;i++){
                int j=PARENTS[i-1];
                canvas.drawLine(x(i),y(i),x(j),y(j),paint);
            }
        }
        for(int k=0;k<=20;k++){
            int i=k==20?active:k;
            float size=app.dp(i==active?7:4);
            paint.setColor(Color.BLACK);
            canvas.drawCircle(x(i),y(i),size+app.dp(1),paint);
            paint.setColor(i==active?0xffffb659:Studio.MINT);
            canvas.drawCircle(x(i),y(i),size,paint);
        }
    }

    @Override public boolean performClick(){super.performClick();return true;}
    @Override public boolean onTouchEvent(MotionEvent e){
        int phase=e.getActionMasked();
        if(phase==MotionEvent.ACTION_CANCEL){
            if(pointer>=0){points[active*2]=oldX;points[active*2+1]=oldY;refresh();}
            pointer=-1;return true;
        }
        if(phase==MotionEvent.ACTION_DOWN){
            if(!area.contains(e.getX(),e.getY()))return false;
            pointer=e.getPointerId(0);
            float best=app.dp(16);
            int near=-1;
            for(int i=0;i<20;i++){
                float d=(float)Math.hypot(e.getX()-x(i),e.getY()-y(i));
                if(d<best || (d==best && i==active)){best=d;near=i;}
            }
            if(near>=0)active=near;
            oldX=points[2*active];oldY=points[2*active+1];
            if(near>=0){refresh();return true;}
        }
        int i=e.findPointerIndex(pointer);
        if(i<0)return true;
        if(phase==MotionEvent.ACTION_MOVE||phase==MotionEvent.ACTION_DOWN){
            points[active*2]=Math.max(0,Math.min(1,(e.getX(i)-area.left)/area.width()));
            points[active*2+1]=Math.max(0,Math.min(1,(e.getY(i)-area.top)/area.height()));
            refresh();
        }else if(phase==MotionEvent.ACTION_UP ||
            phase==MotionEvent.ACTION_POINTER_UP && e.getActionIndex()==i) {
            pointer=-1;performClick();
        }
        return true;
    }
}
