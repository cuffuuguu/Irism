package studio.irism.experimental;

import java.nio.ByteBuffer;

final class Bridge {
    static { System.loadLibrary("irism"); }
    private Bridge() {}
    static native long create(int width, int height, int layers);
    static native long open(String file);
    static native void drop(long session);
    static native int info(long session, int field);
    static native boolean action(long session, int command, int value);
    static boolean point(long session, boolean first, float x, float y, float pressure,
        int source, int tip, float size, int curve, float tiltX, float tiltY, int time, int buttons) {
        return point(session,first,x,y,pressure,source,tip,size,curve,tiltX,tiltY,time,buttons,255);
    }
    static native boolean point(long session, boolean first, float x, float y, float pressure,
        int source, int tip, float size, int curve, float tiltX, float tiltY, int time, int buttons, int opacity);
    static native boolean render(long session, ByteBuffer out, int wheelSide);
    static native int color(long session, int field);
    static native boolean pick(long session, int field, int value);
    static native boolean wheel(long session, int phase, int side, float x, float y);
    static native long snapshot(long session);
    static native boolean write(long copy, String path, boolean png);
}
