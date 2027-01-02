package studio.irism.experimental;

import android.app.AlertDialog;
import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.os.Handler;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import android.widget.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.Executor;

/** SAF grants read access to selected inputs. Rust receives only private,
 * bounded staging paths. Never turn a content URI into a filesystem path. */
final class ExternalTools {
    private final Studio app;
    private final long doc;
    private final Executor io;
    private final Handler ui;
    private final LinkedHashMap<String,Input> sources=new LinkedHashMap<>();
    private static final long TOTAL=8432880846L;
    private static final int CHUNK=16*1024*1024;
    private boolean volumes;
    private int skipped;
    private volatile boolean cancel;
    private static final long MB=1024L*1024;
    private static final class Input{
        final Uri uri;final long bytes;
        Input(Uri uri,long bytes){this.uri=uri;this.bytes=bytes;}
    }
    ExternalTools(Studio app,Executor io,Handler ui){this.app=app;this.io=io;this.ui=ui;doc=app.doc;}
    private boolean current(){return app.alive()&&doc==app.doc;}
    static boolean catalogFile(String name){
        return name!=null && name.length()<=16 && name.toLowerCase(Locale.ROOT)
                .matches("(pose-(0[0-9]|1[0-2])\\.irsa|light-(0[0-9]|1[0-2])\\.irsl)");
    }
    static String partName(int index){
        return String.format(Locale.ROOT,"Irism-reference-data1-%02d.bin",index);
    }
    static int part(String filename,long bytes){
        for(int i=1;i<=5;i++)if(partName(i).equalsIgnoreCase(filename)
                &&bytes==(i<5?1700000000L:TOTAL-6800000000L))return i;
        return 0;
    }
    private void add(String name,Uri uri,long size){
        if(volumes){
            int i=part(name,size);
            if(i==0||sources.putIfAbsent(partName(i),new Input(uri,size))!=null)skipped++;
            return;
        }
        if(!catalogFile(name)||size<=0||size>2048*MB){skipped++;return;}
        if(sources.putIfAbsent(name.toLowerCase(Locale.ROOT),new Input(uri,size))!=null)skipped++;
    }
    private void inspect(Uri file){
        if(file==null||!"content".equals(file.getScheme())){skipped++;return;}
        String[] columns={OpenableColumns.DISPLAY_NAME,OpenableColumns.SIZE};
        try(Cursor c=app.getContentResolver().query(file,columns,null,null,null)){
            if(c!=null&&c.moveToFirst())add(c.getString(0),file,c.getLong(1));else skipped++;
        }catch(RuntimeException invalid){skipped++;}
    }
    private void scanFolder(Uri tree){
        String[] columns={DocumentsContract.Document.COLUMN_DISPLAY_NAME,DocumentsContract.Document.COLUMN_SIZE,
                DocumentsContract.Document.COLUMN_DOCUMENT_ID};
        Uri folder=DocumentsContract.buildChildDocumentsUriUsingTree(tree,DocumentsContract.getTreeDocumentId(tree));
        try(Cursor c=app.getContentResolver().query(folder,columns,null,null,null)){
            while(c!=null&&c.moveToNext()&&c.getPosition()<4096){
                String name=c.getString(0);
                if(catalogFile(name))add(name,DocumentsContract.buildDocumentUriUsingTree(tree,c.getString(2)),c.getLong(1));
            }
        }
    }
    void result(Intent data,boolean binary){
        volumes=binary;
        app.loading=true;
        io.execute(()->{
            try{
                if(!binary)scanFolder(data.getData());
                else if(data.getClipData()==null)inspect(data.getData());
                else{
                    ClipData list=data.getClipData();
                    skipped=Math.max(0,list.getItemCount()-5);
                    for(int i=0;i<Math.min(5,list.getItemCount());i++)inspect(list.getItemAt(i).getUri());
                }
            }catch(RuntimeException error){sources.clear();}
            ui.post(()->{
                if(!current())return;
                app.loading=false;
                if(skipped!=0||sources.size()!=(binary?5:26)){app.notice(L10n.t("請確認檔案與資料夾"));return;}
                confirm();
            });
        });
    }
    private void confirm(){
        LinearLayout box=app.panel();
        long total=0;
        for(Input input:sources.values())total+=input.bytes;
        final long required=total;
        String title=L10n.t("參考庫");
        app.label(box,sources.size()+"   ·   "+((required+MB-1)/MB)+" MiB");
        app.label(box,L10n.t("將複製參考庫至本機。"));
        AlertDialog ask=app.dialog(title,box).setNegativeButton(L10n.t("取消"),null)
            .setPositiveButton(L10n.t("匯入"),null).show();
        ask.getButton(-1).setOnClickListener(v->{
            if(!current()||!app.ready())return;
            File root=app.getNoBackupFilesDir();
            if(root==null||required>root.getUsableSpace()-256*MB){
                app.notice(L10n.t("無法使用暫存空間"));return;
            }
            ask.dismiss();copy(root,title,required);
        });
    }
    static boolean localCopy(Studio app,String path){
        if(path.isEmpty()||!path.equals(app.getSharedPreferences("drawing",0).getString("atlas.catalog","")))return false;
        File dir=new File(path);
        try{
            return dir.isAbsolute()&&dir.getName().matches("irism-import-[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}")
                &&app.getNoBackupFilesDir().getCanonicalFile().equals(dir.getCanonicalFile().getParentFile())
                &&java.nio.file.Files.isDirectory(dir.toPath(),java.nio.file.LinkOption.NOFOLLOW_LINKS);
        }catch(IOException|SecurityException error){return false;}
    }
    static boolean removeCopy(Studio app,String path){
        if(!localCopy(app,path))return false;
        File dir=new File(path);File[] files=dir.listFiles();
        if(files==null)return false;
        for(File f:files)if(!catalogFile(f.getName())||!f.getName().equals(f.getName().toLowerCase(Locale.ROOT))||!java.nio.file.Files.isRegularFile(
                f.toPath(),java.nio.file.LinkOption.NOFOLLOW_LINKS))return false;
        if(Workspace.info(app.doc,2160)!=0&&!Workspace.action(app.doc,2160,1))return false;
        for(File f:files)if(!f.delete())return false;
        if(!dir.delete())return false;
        app.getSharedPreferences("drawing",0).edit().remove("atlas.catalog").apply();return true;
    }
    private static void cleanup(File dir){
        if(!dir.isDirectory())return;
        File[] copies=dir.listFiles();
        if(copies!=null)for(File f:copies)if(f.isFile())f.delete();
        dir.delete();
    }
    private void copy(File root,String title,long total){
        app.loading=true;
        AlertDialog progress=new AlertDialog.Builder(app).setTitle(title).setMessage("0%")
            .setCancelable(false).setNegativeButton(L10n.t("取消"),(d,i)->cancel=true).show();
        File dir=new File(root,"irism-import-"+UUID.randomUUID());
        io.execute(()->{
            long written=0;
            boolean success=false,created=false;
            try{
                if(!dir.mkdir())throw new IOException();
                created=true;
                android.system.Os.chmod(dir.getAbsolutePath(),0700);
                if(volumes){
                    unpack(dir,progress);written=TOTAL;
                }
                byte[] b=new byte[128*1024];int displayed=0;
                if(!volumes)for(Map.Entry<String,Input> item:sources.entrySet()){
                    Input source=item.getValue();
                    File dst=new File(dir,item.getKey());
                    if(!dst.createNewFile())throw new IOException();
                    try(InputStream in=app.getContentResolver().openInputStream(source.uri);
                        OutputStream out=new FileOutputStream(dst)){
                        if(in==null)throw new IOException();
                        long left=source.bytes;
                        while(left>0){
                            if(cancel||!app.alive())throw new IOException();
                            int count=in.read(b,0,(int)Math.min(left,b.length));if(count<=0)throw new IOException();
                            out.write(b,0,count);left-=count;written+=count;
                            int percent=(int)(written*100/total);
                            if(percent>displayed){displayed=percent;ui.post(()->{if(progress.isShowing())progress.setMessage(percent+"%");});}
                        }
                        if(in.read()!=-1)throw new IOException();
                    }
                }
                success=written==total;
            }catch(IOException|RuntimeException|android.system.ErrnoException|OutOfMemoryError invalid){success=false;}
            boolean ready=success,owned=created;
            ui.post(()->{
                if(progress.isShowing())progress.dismiss();
                boolean keep=false;
                try{
                    if(!current())return;
                    app.loading=false;
                    if(cancel)return;
                    if(!ready){app.notice(L10n.t("請確認檔案與資料夾"));return;}
                    keep=Workspace.command(doc,2160,0,dir.getAbsolutePath());
                    if(keep)app.getSharedPreferences("drawing",0).edit().putString("atlas.catalog",dir.getAbsolutePath()).apply();
                    else app.notice(L10n.t("請確認檔案與資料夾"));
                    app.artist.resources();
                }finally{if(owned&&!keep)io.execute(()->cleanup(dir));}
            });
        });
    }
    private void unpack(File dir,AlertDialog progress)throws IOException{
        java.nio.ByteBuffer block=java.nio.ByteBuffer.allocateDirect(CHUNK);
        long handle=Workspace.atlasOpen(dir.getAbsolutePath());
        if(handle==0)throw new IOException();
        InputStream stream=null;int current=0;
        long position=0;
        long[] segment=new long[4];
        try{
            while(!cancel&&app.alive()){
                int status=Workspace.atlasNext(handle,segment);
                if(status==0)return;
                if(status==2)continue;
                int volume=(int)segment[0];
                long offset=segment[1],length=segment[2];
                Input source=sources.get(partName(volume));
                if(status!=1||source==null||volume<current||offset<0||length<1||length>CHUNK||
                    offset>source.bytes-length)throw new IOException();
                if(volume!=current){
                    if(stream!=null)stream.close();
                    stream=app.getContentResolver().openInputStream(source.uri);
                    if(stream==null)throw new IOException();
                    current=volume;position=0;
                }
                if(stream==null||position>offset)throw new IOException();
                while(position<offset&&!cancel){
                    long read=stream.skip(offset-position);
                    if(read<=0)throw new IOException();
                    position+=read;
                }
                java.nio.channels.ReadableByteChannel channel=java.nio.channels.Channels.newChannel(stream);
                block.clear();block.limit((int)length);
                while(block.hasRemaining()&&!cancel){
                    int read=channel.read(block);
                    if(read<=0)throw new IOException();
                    position+=read;
                }
                if(cancel||!Workspace.atlasWrite(handle,block,(int)length))throw new IOException();
                int percent=(int)Math.min(99,segment[3]*100/TOTAL);
                ui.post(()->{if(progress.isShowing())progress.setMessage(L10n.t("驗證中…")+" "+percent+"%");});
            }
            throw new IOException();
        }finally{
            Workspace.atlasClose(handle);
            if(stream!=null)stream.close();
        }
    }
}
