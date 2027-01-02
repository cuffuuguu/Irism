package studio.irism.experimental;

import android.graphics.Bitmap;
import java.io.File;
import java.io.IOException;
import java.util.Arrays;

// Receives no studio, active document, user paths or brush data. All calls
// concerning a disposable session remain on the same thread.
final class WorkspaceCheck {
    private static final int W=160, H=96;
    private String step="建立暫存資料夾";
    private int light, heavy;

    private static void require(boolean ok){
        if(!ok)throw new IllegalStateException();
    }

    private static int[] frame(long doc, Bitmap target, boolean full){
        require(BitmapRenderer.renderBitmap(doc,target,full));
        int[] pixels=new int[W*H];
        target.getPixels(pixels,0,W,0,0,W,H);
        return pixels;
    }

    private static int width(int[] pixels, int[] empty, int x){
        int count=0;
        for(int y=0;y<H;y++)if(pixels[y*W+x]!=empty[y*W+x])count++;
        return count;
    }

    private void roundtrip(long doc, Bitmap bitmap, int[] expected, File file, boolean png){
        String label=png?"PNG":"IRSP";
        step=label+" 儲存";
        String path=file.getAbsolutePath();
        long snapshot=Bridge.snapshot(doc);
        require(snapshot!=0);
        // write consumes the snapshot on both success and failure.
        require(Bridge.write(snapshot,path,png));
        step=label+" 開啟副本";
        long reopened=Workspace.open(path);
        require(reopened!=0);
        try{
            require(Bridge.info(reopened,0)==W && Bridge.info(reopened,1)==H);
            if(!png){
                step="IRSP 圖層數量和作用層";
                require(Bridge.info(reopened,2)==Bridge.info(doc,2));
                require(Bridge.info(reopened,3)==Bridge.info(doc,3));
            }
            step=label+" 重開逐像素比對";
            require(Arrays.equals(expected,frame(reopened,bitmap,true)));
        }finally{Bridge.drop(reopened);}
    }

    private void test(long doc, Bitmap image, File directory){
        step="新增圖層";
        require(Workspace.action(doc,10,0));
        require(Bridge.info(doc,2)==2 && Bridge.info(doc,3)==1);
        step="空白畫布";
        int[] empty=frame(doc,image,true);
        step="G 筆合成筆壓";
        require(Bridge.pick(doc,0,0x153751));
        for(int i=0;i<=128;i++){
            require(Bridge.point(doc,i==0,16+i,30,0.12f+0.88f*i/128,3,10,24,0,16,-8,8*i,0,255));
        }
        require(Bridge.action(doc,0,0));
        step="增量更新與整幀比對";
        int[] ink=frame(doc,image,false);
        require(Arrays.equals(ink,frame(doc,image,true)));
        step="G 筆輕重線寬";
        light=width(ink,empty,30);heavy=width(ink,empty,130);
        require(light>0 && heavy>light);

        step="圖層顯示與隱藏";
        require(Bridge.action(doc,5,0) && Arrays.equals(empty,frame(doc,image,false)));
        require(Bridge.action(doc,5,0) && Arrays.equals(ink,frame(doc,image,false)));
        step="矩形選區及填色";
        require(Workspace.gesture(doc,1,0,32,60) && Workspace.gesture(doc,1,2,104,86));
        require(Workspace.info(doc,16)!=0 && Bridge.pick(doc,0,0xd55b46));
        require(Workspace.action(doc,25,0) && Workspace.action(doc,20,0));
        int[] filled=frame(doc,image,false);
        require(filled[70*W+45]!=ink[70*W+45] && filled[70*W+15]==ink[70*W+15]);
        require(Arrays.equals(filled,frame(doc,image,true)));
        step="復原";
        require(Bridge.action(doc,2,0) && Arrays.equals(ink,frame(doc,image,false)));
        step="重做";
        require(Bridge.action(doc,3,0) && Arrays.equals(filled,frame(doc,image,false)));
        roundtrip(doc,image,filled,new File(directory,"study.irsp"),false);
        roundtrip(doc,image,filled,new File(directory,"study.png"),true);
        String[] types={"psd","psb","clip"};
        for(int i=0;i<types.length;i++){
            step=types[i]+" 雙圖層輸出";
            String path=new File(directory,"study."+types[i]).getAbsolutePath();
            require(Workspace.canWrite(doc,i+1));
            long copy=Bridge.snapshot(doc);
            require(copy!=0 && Workspace.write(copy,path,i+1));
            step=types[i]+" 重開圖層";
            long other=Workspace.open(path);
            require(other!=0);
            try{
                require(Bridge.info(other,2)==2 && Bridge.info(other,0)==W && Bridge.info(other,1)==H);
                step=types[i]+" 重開像素";
                int[] actual=frame(other,image,true);
                require(actual[70*W+45]==filled[70*W+45] && actual[30*W+130]==filled[30*W+130]);
            }finally{Bridge.drop(other);}
        }
        step="文字構圖與縮圖";
        java.nio.ByteBuffer pixels=java.nio.ByteBuffer.allocateDirect(128*128*4);
        require(Workspace.thumbnail(doc,1,pixels,64));
        int revision=Bridge.info(doc,4);
        for(int n=3;n<=4;n++){
            require(Workspace.command(doc,430,n,"揮手，仰視，逆光")&&Workspace.info(doc,430)==n);
            for(int i=0;i<n;i++)require(Workspace.preview(doc,i,pixels,128,96));
            require(Bridge.info(doc,4)==revision);
        }
        require(Workspace.action(doc,433,0) && Bridge.info(doc,2)==3 && Bridge.action(doc,2,0));
        step="新增向量圖層";
        require(Workspace.command(doc,260,0,"線画") && Workspace.info(doc,260)==1);
        require(Workspace.layerName(doc,Bridge.info(doc,3)).equals("線画"));
        step="向量筆壓";
        for(int j=0;j<=24;j++)require(Bridge.point(doc,j==0,24+j*4,54,0.12f+0.88f*j/24,3,10,24,0,16,-8,8*j,0,255));
        require(Bridge.action(doc,0,0) && !Arrays.equals(filled,frame(doc,image,true)));
        require(Bridge.action(doc,2,0) && Arrays.equals(filled,frame(doc,image,true)));
    }

    private static boolean cleanup(File dir){
        File[] files=dir.listFiles();
        if(files==null)return false;
        boolean clean=true;
        for(File f:files)clean&=f.isFile() && f.delete();
        return dir.delete() && clean;
    }

    static String run(File cache){
        WorkspaceCheck check=new WorkspaceCheck();
        File directory=null;
        String failed=null;
        boolean clean=true;
        try{
            directory=java.nio.file.Files.createTempDirectory(cache.toPath(),"workspace-check-").toFile();
            check.step="建立 160 × 96 測試畫布";
            long doc=Bridge.create(W,H,1);
            require(doc!=0);
            try{
                Bitmap image=Bitmap.createBitmap(W,H,Bitmap.Config.ARGB_8888);
                try{check.test(doc,image,directory);}
                finally{image.recycle();}
            }finally{Bridge.drop(doc);}
        }catch(IOException|RuntimeException|LinkageError|OutOfMemoryError problem){
            failed=check.step+"（"+problem.getClass().getSimpleName()+"）";
        }finally{
            if(directory!=null){
                try{clean=cleanup(directory);}
                catch(RuntimeException problem){clean=false;}
            }
        }
        if(!clean)failed=failed==null?"清理測試暫存檔":failed+"、清理測試暫存檔";
        return failed!=null?"未通過　"+failed:
            "通過\nG 筆合成線寬 "+check.light+" → "+check.heavy+" px\n增量與整幀、圖層、選區填色、復原重做、IRSP 和 PNG 重開像素一致。\nPSD、PSB、CLIP 雙層與取樣點、向量筆跡及構圖預覽通過。";
    }
}
