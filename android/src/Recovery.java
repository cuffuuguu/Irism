package studio.irism.experimental;

// Each open document owns one tracker. Only the activity thread touches
// trackers and live sessions; the worker takes ownership of a snapshot.
final class Recovery {
    static { System.loadLibrary("irism"); }
    private Recovery() {}
    static final int DIRTY=1, WRITING=2, RETRY=4, FULL=8, BUSY=16, WRONG=32;
    static final int FAILED=0, SAVED=1, DISK_FULL=2;
    static native long create(long doc,boolean saved);
    static native void drop(long tracker);
    static native int state(long tracker,long doc);
    static native int delay(long tracker,long doc);
    static native long begin(long tracker,long doc,boolean force);
    static native boolean finish(long tracker,long ticket,int result);
    static native int write(long snapshot,String path);
    static native boolean archive(int rank,boolean pinned,boolean writing);
    static native int keep();
}
