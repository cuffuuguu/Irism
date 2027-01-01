#include <jni.h>
#include <stdlib.h>
#include <string.h>
#include "panels.h"

#define PANEL(name) JNICALL Java_studio_irism_experimental_WorkspacePanel_##name
#define SESSION JNIEnv *env, jclass cls, jlong session
#define DOC ((void *)(intptr_t)session)

JNIEXPORT jint PANEL(state)(SESSION, jint slot) {
    (void)env; (void)cls;
    return (jint)iw_panel_state(DOC, (uint32_t)slot);
}

JNIEXPORT jboolean PANEL(leave)(SESSION, jboolean confirmed) {
    (void)env; (void)cls;
    return iw_panel_leave(DOC, confirmed != JNI_FALSE);
}

JNIEXPORT jint PANEL(dispatch)(SESSION, jint slot, jint value, jbyteArray bytes) {
    (void)cls;
    if (!bytes) return (jint)iw_panel_dispatch(DOC, (uint32_t)slot, value, NULL);
    jsize n = (*env)->GetArrayLength(env, bytes);
    if (n < 0 || n > 65536) return 0;
    char *text = malloc((size_t)n + 1);
    if (!text) return 0;
    if (n) (*env)->GetByteArrayRegion(env, bytes, 0, n, (jbyte *)text);
    text[n] = 0;
    jint status = 0;
    if (!(*env)->ExceptionCheck(env) && !memchr(text, 0, n))
        status = (jint)iw_panel_dispatch(DOC, (uint32_t)slot, value, text);
    free(text);
    return status;
}
