package studio.irism.experimental;

import android.graphics.Bitmap;

/** Retain a mutable, document-sized surface across render calls on the UI thread. */
final class BitmapRenderer {
    static { System.loadLibrary("irism"); }
    private BitmapRenderer() {}

    static boolean renderBitmap(long session, Bitmap bitmap, boolean full) {
        return session != 0 && bitmap != null && !bitmap.isRecycled() && bitmap.isMutable()
            && bitmap.getConfig() == Bitmap.Config.ARGB_8888 && render(session, bitmap, full);
    }

    private static native boolean render(long session, Bitmap bitmap, boolean full);
}
