package studio.irism.experimental;

import android.app.ActivityManager;
import android.content.Context;

/**
 * The Java heap describes only part of the process. Art tiles, preview
 * surfaces and decoders also need native memory. Stable device limits keep
 * yesterday's draft readable after a restart. Separately evict caches under
 * pressure without changing the document's dimensions.
 */
final class MemoryBudget {
    static { System.loadLibrary("irism"); }
    private MemoryBudget() {}

    private static native int budget(int mib);
    private static native int limit(int field);
    static native boolean fits(int width, int height, int layers);
    static native void trim(long doc, int level);

    static void initialize(Context context) {
        ActivityManager am = context.getSystemService(ActivityManager.class);
        if (am == null) return;
        ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
        am.getMemoryInfo(info);
        long heap = Math.min(am.getMemoryClass(), Runtime.getRuntime().maxMemory() >> 20);
        // Retain the existing small-device allowance. Larger devices can
        // use up to a seventh of physical memory or three normal Java heaps.
        long target = Math.min((info.totalMem >> 20) / 7, heap * 3);
        budget(am.isLowRamDevice() ? 256 : (int)Math.max(256, Math.min(1024, target)));
    }

    static int mib() { return budget(0); }
    static int side() { return limit(0); }
    static int pixels() { return limit(1); }
    static int layers() { return limit(2); }
    static int pages() { return limit(6); }
    static int inputBytes() { return limit(3); }
}
