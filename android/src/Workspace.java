package studio.irism.experimental;

import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;

// Shared command numbers and colour encoding: core/include/workspace.h.
final class Workspace {
    static { System.loadLibrary("irism"); }
    private Workspace() {}
    static native boolean figureCanvas(long doc,ByteBuffer rgba,int w,int h);
    static native boolean figurePreview(long doc,ByteBuffer rgba,int w,int h);
    static native boolean figureDrag(long doc,int phase,float x,float y);
    static native boolean brushMark(long doc,int kind,float size,ByteBuffer alpha);
    static native boolean brushPreview(long doc,int kind,float size,int opacity,ByteBuffer pixels);
    static native long infer(String directory,byte[] prompt,long seed);
    static native boolean takePose(long doc,long result);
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
    static native int photoDecode(String path,ByteBuffer out);
    static native boolean photoSet(long doc,float[] points,int w,int h);
    static native float[] photoDetect(String dir,ByteBuffer rgba,int w,int h);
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
