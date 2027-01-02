package studio.irism.experimental;

import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;

// Shared command numbers and colour encoding: core/include/workspace.h.
final class Workspace {
    static { System.loadLibrary("irism"); }
    private Workspace() {}
    static native long atlasOpen(String privatePath);
    static native int atlasNext(long job,long[] segment);
    static native boolean atlasWrite(long job,ByteBuffer bytes,int count);
    static native void atlasClose(long job);
    private static byte[] atlasDigest(ByteBuffer data){
        try{
            java.security.MessageDigest sha=java.security.MessageDigest.getInstance("SHA-256");
            sha.update(data.asReadOnlyBuffer());return sha.digest();
        }catch(java.security.NoSuchAlgorithmException unavailable){return null;}
    }
    static native boolean mixRgba(long doc,ByteBuffer pixels);
    static native byte[] artistData(long doc,int kind);
    static native boolean artistRestore(long doc,byte[] data);
    static native boolean artistExport(long snapshot,String zip,String indices);
    static String artist(long doc,int kind){
        byte[] bytes=artistData(doc,kind);
        return bytes==null?"":new String(bytes,StandardCharsets.UTF_8);
    }
    static native int canvasPreset(int index,int field);
    static native double canvasConvert(String value,int from,int to,int dpi);
    static native int canvasCheck(String w,String h,int unit,int dpi,int pages,int[] pixels);
    static native long canvasCreate(String w,String h,int unit,int dpi,int pages,int rgb,int layers);
    static native boolean liquidActive(long doc);
    private static native byte[] inkData(long doc,int index);
    static String inkName(long doc,int index){
        byte[] data=index>=4&&index<=7?inkData(doc,index):null;
        return data==null?"":new String(data,StandardCharsets.UTF_8);
    }
    static byte[] inkDump(long doc){return inkData(doc,-1);}
    static native boolean inkLoad(long doc,byte[] data);
    static native int penBind(int[] state,int kind,int code,int mods,int action);
    static native int penSpeed(int[] state,int action,int percent);
    static native int penEvent(int[] state,int kind,int code,int mods,int flags,float delta,float[] amount);
    static native byte[] penEncode(int[] state);
    static native boolean penDecode(int[] state,byte[] bytes);
    static native boolean motionPreview(int index,ByteBuffer rgba,int width,int height);
    static native boolean figureCanvas(long doc,ByteBuffer rgba,int w,int h);
    static native boolean figurePreview(long doc,ByteBuffer rgba,int w,int h);
    static native boolean figureDrag(long doc,int phase,float x,float y);
    static native boolean brushMark(long doc,int kind,float size,ByteBuffer alpha);
    static native boolean brushPreview(long doc,int kind,float size,int opacity,ByteBuffer pixels);
    static native boolean canWrite(long doc,int format);
    static native boolean write(long snapshot,String path,int format);
    static native boolean place(long doc,String path);
    static native boolean thumbnail(long doc,int index,ByteBuffer rgba,int side);
    static native boolean fitPressure(float[] samples,int count,float[] xy);
    static native boolean validPressure(float[] xy,int count);
    static native float mapPressure(float value,float[] xy,int count);
    static native boolean valueMark(long doc,int tool,int tone,float diameter,float[] points,int count);
    static native boolean preview(long doc,int index,ByteBuffer rgba,int width,int height);
    private static native boolean commandUtf8(long doc,int op,int arg,byte[] text);
    private static native boolean placeBytes(long doc,ByteBuffer pixels,int width,int height,int x,int y,byte[] text);
    private static native byte[] contentBytes(long doc);
    static String textContent(long doc) {
        byte[] bytes=contentBytes(doc);
        return bytes==null?"":new String(bytes,StandardCharsets.UTF_8);
    }
    private static byte[] utf8(String text){
        return (text==null?"":text).getBytes(StandardCharsets.UTF_8);
    }
    static boolean command(long doc,int op,int arg,String text){
        return commandUtf8(doc,op,arg,utf8(text));
    }
    static boolean placeRgba(long doc,ByteBuffer pixels,int width,int height,int x,int y,String text) {
        return placeBytes(doc,pixels,width,height,x,y,utf8(text));
    }
    static native boolean panelPreview(long doc,int id,ByteBuffer out,int w,int h);
    static native boolean panelDrag(long doc,int id,int phase,float x,float y);
    static native int referenceDecode(String path,ByteBuffer out);
    static native long restore(String path);
    private static native byte[] schemaBytes(int lang);
    private static native byte[] catalogBytes(int lang,int section);
    private static String catalog(int section){
        byte[] bytes=catalogBytes(locale.getAsInt(),section);
        if(bytes==null || bytes.length==0)throw new IllegalStateException("Missing editor catalog");
        return new String(bytes,StandardCharsets.UTF_8);
    }
    static String workflow(){return catalog(0);}
    static String brushSchema(){return catalog(1);}
    static String filterSchema(){return catalog(2);}
    static String poseSchema(){return catalog(3);}
    static java.util.function.IntSupplier locale=()->0;
    static java.util.function.IntFunction<String[]> menuLabels=op->new String[0];
    static String schema(){return new String(schemaBytes(locale.getAsInt()),StandardCharsets.UTF_8);}
    static String[] labels(long doc,int op){return menuLabels.apply(op);}
    static native long open(String file);
    static native boolean loadBrushes(long doc, String path);
    private static native byte[] brushBytes(long doc, int tip);
    static String brushName(long doc, int tip) {
        byte[] name = brushBytes(doc, tip);
        return name == null ? "" : new String(name, StandardCharsets.UTF_8);
    }
    static native boolean action(long doc, int op, int argument);
    static native int info(long doc, int field);
    static native boolean gesture(long doc, int tool, int phase, float x, float y);
    static native boolean selection(long doc, ByteBuffer alpha);
    static native boolean transferClipboard(long previous,long next);
    static native int layerState(long doc, int index);
    private static native byte[] nameBytes(long doc, int index);
    static String layerName(long doc, int index) {
        byte[] name = nameBytes(doc, index);
        return name == null ? "" : new String(name, StandardCharsets.UTF_8);
    }
}
