#include <jni.h>
#include "navigation.h"
#define API(name) JNICALL Java_studio_irism_experimental_CanvasTransform_##name

JNIEXPORT jboolean API(step)(JNIEnv *env,jclass cls,jdoubleArray view,jint op,
                             jdouble a,jdouble b,jdouble c,jdouble d) {
    (void)cls;
    if(!view || (*env)->GetArrayLength(env,view)!=20)return JNI_FALSE;
    jdouble values[20];
    (*env)->GetDoubleArrayRegion(env,view,0,20,values);
    if((*env)->ExceptionCheck(env) || !iw_nav_step(values,20,(uint32_t)op,a,b,c,d))return JNI_FALSE;
    (*env)->SetDoubleArrayRegion(env,view,0,20,values);
    return JNI_TRUE;
}
JNIEXPORT jint API(route)(JNIEnv *env,jclass cls,jint phase,jint owner,jint source,jint flags) {
    (void)env;(void)cls;
    return (jint)iw_nav_route(phase,owner,source,flags);
}
JNIEXPORT jint API(button)(JNIEnv *env,jclass cls,jint side,jint flags) {
    (void)env;(void)cls;
    return (jint)iw_nav_button(side,flags);
}
