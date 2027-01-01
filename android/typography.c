#include <jni.h>
#include <stdlib.h>
#include <math.h>
#include "typography.h"

#define API(name) JNICALL Java_studio_irism_experimental_StudioTools_##name

struct measure_context {
    JNIEnv *env;
    jobject paint;
    jmethodID total;
    jmethodID widths;
};

static int32_t measure(void *ptr, const uint16_t *chars, uint32_t count, int32_t *advances) {
    struct measure_context *ctx = ptr;
    JNIEnv *env = ctx->env;
    if ((*env)->PushLocalFrame(env, 4) != 0) return -1;
    int32_t result = -1;
    jstring text = (*env)->NewString(env, chars, (jsize)count);
    if (!text) goto end;
    jfloat w = (*env)->CallFloatMethod(env, ctx->paint, ctx->total, text);
    if ((*env)->ExceptionCheck(env) || !(w >= 0 && w < 1e9f)) goto end;
    if (advances) {
        jfloatArray widths = (*env)->NewFloatArray(env, (jsize)count);
        if (!widths) goto end;
        jint n = (*env)->CallIntMethod(env, ctx->paint, ctx->widths, text, widths);
        if ((*env)->ExceptionCheck(env) || n != (jint)count) goto end;
        jfloat *values = (*env)->GetFloatArrayElements(env, widths, NULL);
        if (!values) goto end;
        double x = 0;
        for (uint32_t i = 0; i < count; ++i) {
            x += values[i];
            if (!(x >= 0 && x < 1e9)) break;
            advances[i] = (int32_t)ceil(x);
        }
        (*env)->ReleaseFloatArrayElements(env, widths, values, JNI_ABORT);
        if (!(x >= 0 && x < 1e9)) goto end;
    }
    result = (int32_t)ceilf(w);
end:
    (*env)->PopLocalFrame(env, NULL);
    return result;
}

JNIEXPORT jstring API(typeFamily)(JNIEnv *env, jclass cls, jlong doc) {
    (void)cls;
    jchar family[32];
    size_t n = iw_type_family((void *)(intptr_t)doc, family, 32);
    return (*env)->NewString(env, family, (jsize)n);
}

JNIEXPORT jintArray API(typePlan)(JNIEnv *env, jclass cls, jstring text, jintArray args, jobject paint) {
    (void)cls;
    if (!text || !args || !paint || (*env)->GetArrayLength(env, args) != 7) return NULL;
    jsize count = (*env)->GetStringLength(env, text);
    if (count <= 0 || count > 8192) return NULL;
    jclass font = (*env)->GetObjectClass(env, paint);
    if (!font) return NULL;
    jmethodID total = (*env)->GetMethodID(env, font, "measureText", "(Ljava/lang/String;)F");
    if (!total) return NULL;
    jmethodID widths = (*env)->GetMethodID(env, font, "getTextWidths", "(Ljava/lang/String;[F)I");
    if (!widths) return NULL;
    struct measure_context ctx = {env, paint, total, widths};
    jint options[7];
    (*env)->GetIntArrayRegion(env, args, 0, 7, options);
    if ((*env)->ExceptionCheck(env)) return NULL;
    const jchar *chars = (*env)->GetStringChars(env, text, NULL);
    if (!chars) return NULL;
    jint *words = malloc(sizeof(jint) * IW_TYPE_WORDS);
    size_t n = words ? iw_type_plan(chars, (size_t)count, options, &ctx, measure, words, IW_TYPE_WORDS) : 0;
    (*env)->ReleaseStringChars(env, text, chars);
    jintArray out = NULL;
    if (n && !(*env)->ExceptionCheck(env)) {
        out = (*env)->NewIntArray(env, (jsize)n);
        if (out) (*env)->SetIntArrayRegion(env, out, 0, (jsize)n, words);
    }
    free(words);
    return out;
}
