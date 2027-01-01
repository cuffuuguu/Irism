#include <jni.h>
#include <stdint.h>
#include "recovery.h"

#define API(name) JNICALL Java_studio_irism_experimental_Recovery_##name
#define HANDLE(id) ((void *)(intptr_t)(id))
#define STATE_ARGS JNIEnv *env, jclass cls, jlong tracker, jlong doc

JNIEXPORT jlong API(create)(JNIEnv *env, jclass cls, jlong doc, jboolean saved) {
    return doc ? (jlong)(intptr_t)iw_recovery_new(HANDLE(doc), saved != JNI_FALSE) : 0;
}
JNIEXPORT void API(drop)(JNIEnv *env, jclass cls, jlong tracker) {
    if (tracker) iw_recovery_drop(HANDLE(tracker));
}
JNIEXPORT jint API(state)(STATE_ARGS) {
    return tracker && doc ? (jint)iw_recovery_state(HANDLE(tracker), HANDLE(doc)) : 32;
}
JNIEXPORT jint API(delay)(STATE_ARGS) {
    return tracker && doc ? (jint)iw_recovery_delay(HANDLE(tracker), HANDLE(doc)) : -1;
}
JNIEXPORT jlong API(begin)(STATE_ARGS, jboolean force) {
    if (!tracker || !doc) return 0;
    return (jlong)iw_recovery_begin(HANDLE(tracker), HANDLE(doc), force != JNI_FALSE);
}
JNIEXPORT jboolean API(finish)(JNIEnv *env, jclass cls, jlong tracker, jlong ticket, jint result) {
    return tracker && ticket && iw_recovery_finish(HANDLE(tracker), (uint64_t)ticket, (uint32_t)result);
}
JNIEXPORT jint API(write)(JNIEnv *env, jclass cls, jlong snapshot, jstring path) {
    if (!snapshot) return 0;
    const char *name = path ? (*env)->GetStringUTFChars(env, path, NULL) : NULL;
    jint result = (jint)iw_recovery_write(HANDLE(snapshot), name);
    if (name) (*env)->ReleaseStringUTFChars(env, path, name);
    return result;
}
JNIEXPORT jboolean API(archive)(JNIEnv *env, jclass cls, jint rank, jboolean pinned, jboolean writing) {
    return rank < 0 || iw_recovery_archive((uint32_t)rank, pinned != JNI_FALSE, writing != JNI_FALSE);
}
JNIEXPORT jint API(keep)(JNIEnv *env, jclass cls) {
    return (jint)iw_recovery_keep();
}
