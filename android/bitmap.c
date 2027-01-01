#include <android/bitmap.h>
#include <jni.h>
#include <stdint.h>
#include "workspace.h"

// Software ARGB_8888 bitmaps expose RGBA byte order through the NDK.
// AndroidBitmap_unlockPixels notifies Android that the bitmap was changed.
JNIEXPORT jboolean JNICALL
Java_studio_irism_experimental_BitmapRenderer_render(
        JNIEnv *env, jclass cls, jlong handle, jobject bitmap, jboolean full) {
    (void)cls;
    void *doc = (void *)(intptr_t)handle;
    AndroidBitmapInfo info = {0};
    if (!doc || !bitmap ||
        AndroidBitmap_getInfo(env, bitmap, &info) != ANDROID_BITMAP_RESULT_SUCCESS ||
        info.format != ANDROID_BITMAP_FORMAT_RGBA_8888 ||
        (info.flags & ANDROID_BITMAP_FLAGS_IS_HARDWARE) ||
        info.width != gw_info(doc, 0) || info.height != gw_info(doc, 1) ||
        info.width == 0 || info.height == 0 || info.stride / 4 < info.width ||
        SIZE_MAX / info.height < info.stride) {
        return JNI_FALSE;
    }
    void *out = NULL;
    if (AndroidBitmap_lockPixels(env, bitmap, &out) != ANDROID_BITMAP_RESULT_SUCCESS) {
        return JNI_FALSE;
    }
    const bool ok = iw_render(doc, out, (size_t)info.stride * info.height,
                              info.stride, full == JNI_TRUE);
    const int unlocked = AndroidBitmap_unlockPixels(env, bitmap);
    return ok && unlocked == ANDROID_BITMAP_RESULT_SUCCESS ? JNI_TRUE : JNI_FALSE;
}
