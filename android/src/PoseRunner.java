package studio.irism.experimental;

import android.app.AlertDialog;
import android.content.Context;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.concurrent.Executors;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.ThreadLocalRandom;

final class PoseRunner {
    private static final ExecutorService IO=Executors.newSingleThreadExecutor();

    private static final class Catalog {
        static final org.json.JSONObject data=load();
        static org.json.JSONObject load(){
            try{return new org.json.JSONObject(Workspace.poseSchema());}
            catch(Exception e){return new org.json.JSONObject();}
        }
        static org.json.JSONArray list(String key,int op){
            org.json.JSONObject values=data.optJSONObject(key);
            return values==null?null:values.optJSONArray(String.valueOf(op));
        }
    }
    static String[] choices(int op){
        org.json.JSONArray list=Catalog.list("options",op);
        if(list==null)return new String[0];
        String[] values=new String[list.length()];
        for(int i=0;i<values.length;i++)values[i]=list.optString(i,"");
        return values;
    }
    static int[] range(int op){
        org.json.JSONArray r=Catalog.list("ranges",op);
        if(r==null||r.length()!=2)return null;
        return new int[]{r.optInt(0),r.optInt(1)};
    }
    static int[] values(String key){
        org.json.JSONArray a=Catalog.data.optJSONArray(key);
        if(a==null)return new int[0];
        int[] out=new int[a.length()];
        for(int i=0;i<out.length;i++)out[i]=a.optInt(i);
        return out;
    }
    private static String digest(InputStream in,OutputStream out) throws Exception {
        MessageDigest md=MessageDigest.getInstance("SHA-256");
        byte[] buf=new byte[262144];
        for(int n;(n=in.read(buf))!=-1;){
            if(out!=null)out.write(buf,0,n);
            md.update(buf,0,n);
        }
        StringBuilder hex=new StringBuilder(64);
        for(byte b:md.digest())hex.append(String.format(java.util.Locale.ROOT,"%02x",b&255));
        return hex.toString();
    }
    private static File validated;
    private static synchronized File directory(Context app) throws Exception {
        if(validated!=null)return validated;
        File root=new File(app.getNoBackupFilesDir(),"pose-v5");
        if(!root.isDirectory() && !root.mkdirs())throw new IOException();
        org.json.JSONArray weights=Catalog.data.getJSONArray("weights");
        if(weights.length()==0)throw new IOException();
        for(int i=0;i<weights.length();i++){
            org.json.JSONArray pair=weights.getJSONArray(i);
            String[] asset={pair.getString(0),pair.getString(1)};
            if(asset[0].contains("/"))throw new IOException();
            File file=new File(root,asset[0]);
            if(file.isFile())try(InputStream in=new FileInputStream(file)){
                if(asset[1].equals(digest(in,null)))continue;
            }
            File temp=File.createTempFile("model-",".part",root);
            try{
                try(InputStream in=app.getAssets().open("pose/"+asset[0]);
                    FileOutputStream out=new FileOutputStream(temp)){
                    if(!asset[1].equals(digest(in,out)))throw new IOException();
                    out.getFD().sync();
                }
                if(!temp.renameTo(file))throw new IOException();
            }finally{if(temp.exists())temp.delete();}
        }
        return validated=root;
    }
    static long infer(Context app,String phrase,long seed){
        try{return Workspace.infer(directory(app).getAbsolutePath(),phrase.getBytes(StandardCharsets.UTF_8),seed);}
        catch(Exception unavailable){return 0;}
    }
    interface Completion {void ready(boolean success);}

    static void run(Studio app,AlertDialog owner,String phrase,int count,Completion callback){
        long doc=app.doc;
        if(!Workspace.command(doc,439,count,phrase)){callback.ready(false);return;}
        int ticket=Workspace.info(doc,439);
        Runnable cancel=()->{
            if(app.alive()&&app.doc==doc)Workspace.action(doc,440,ticket);
        };
        AlertDialog waiting=new AlertDialog.Builder(app).setTitle(L10n.t("正在計算姿勢"))
            .setMessage("MiniLM  ·  24 DDIM").setNegativeButton(android.R.string.cancel,(dialog,which)->cancel.run())
            .setOnCancelListener(dialog->cancel.run()).show();
        IO.execute(()->{
            long token=infer(app.getApplicationContext(),phrase,ThreadLocalRandom.current().nextInt(1,Integer.MAX_VALUE));
            app.runOnUiThread(()->{
                boolean current=app.alive()&&app.doc==doc&&app.ready()&&(owner==null||owner.isShowing())&&waiting.isShowing()
                    &&Workspace.info(doc,439)==ticket;
                if(app.alive()&&waiting.isShowing())waiting.dismiss();
                Workspace.takePose(current?doc:0,token);
                if(current)callback.ready(Workspace.action(doc,441,ticket));
                else cancel.run();
            });
        });
    }
}
