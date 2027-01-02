#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include "workspace.h"

#define API(name) JNICALL Java_studio_irism_experimental_Bridge_##name
#define SESSION JNIEnv *env, jclass cls, jlong handle
#define DOC ((void *)(intptr_t)handle)

JNIEXPORT jlong API(create)(JNIEnv *env, jclass cls, jint w, jint h, jint layers) {
    if (!iw_mobile_fits(w,h,layers))
        return 0;
    return (jlong)(intptr_t)gw_create(w, h, layers);
}
JNIEXPORT jlong API(open)(JNIEnv *env, jclass cls, jstring file) {
    const char *name = (*env)->GetStringUTFChars(env, file, NULL);
    if (!name) return 0;
    void *doc = gw_open(name, false);
    (*env)->ReleaseStringUTFChars(env, file, name);
    return (jlong)(intptr_t)doc;
}
JNIEXPORT void API(drop)(SESSION) { gw_drop(DOC); }
JNIEXPORT jint API(info)(SESSION, jint field) { return DOC ? (jint)gw_info(DOC, field) : 0; }
JNIEXPORT jboolean API(action)(SESSION, jint command, jint arg) {
    return DOC && gw_action(DOC, command, arg);
}
JNIEXPORT jboolean API(point)(SESSION, jboolean first, jfloat x, jfloat y, jfloat p,
        jint source, jint tip, jfloat size, jint curve, jfloat tx, jfloat ty, jint time, jint buttons, jint opacity) {
    if (!DOC || !isfinite(x) || !isfinite(y) || !isfinite(p) || opacity<1 || opacity>255) return JNI_FALSE;
    bool reported = source == 3 && p > 0.f;
    gw_pen_context(DOC, source, tip == 2, buttons, reported);
    gw_pen_axes(DOC, tx, ty, -1.f, (uint32_t)time);
    float pressure = reported ? gw_pressure(p, curve) : 1.f;
    if (first) return gw_begin(DOC, x, y, pressure, tip, size, gw_wheel_value(DOC, 0), (uint8_t)opacity);
    gw_move(DOC, x, y, pressure);
    return JNI_TRUE;
}
JNIEXPORT jboolean API(render)(SESSION, jobject dest, jint side) {
    if (!DOC || !dest || side < 0 || side > 768) return JNI_FALSE;
    size_t count = side ? (size_t)side * side : gw_info(DOC, 0) * gw_info(DOC, 1);
    uint8_t *out = (*env)->GetDirectBufferAddress(env, dest);
    if (!out || (*env)->GetDirectBufferCapacity(env, dest) < (jlong)(4 * count)) return JNI_FALSE;
    const uint8_t *bytes = side ? gw_wheel_bgra(DOC, side) : gw_pixels(DOC);
    if (!bytes) return JNI_FALSE;
    if (!side) memcpy(out, bytes, 4 * count);
    else for (size_t i = 0; i < count * 4; i += 4) {
        out[i] = bytes[i+2]; out[i+1] = bytes[i+1]; out[i+2] = bytes[i]; out[i+3] = 255;
    }
    return JNI_TRUE;
}
JNIEXPORT jint API(color)(SESSION, jint field) { return DOC ? (jint)gw_wheel_value(DOC, field) : 0; }
JNIEXPORT jboolean API(pick)(SESSION, jint field, jint value) {
    return DOC && gw_wheel_set(DOC, field, value);
}
JNIEXPORT jboolean API(wheel)(SESSION, jint phase, jint side, jfloat x, jfloat y) {
    return DOC && gw_wheel_event(DOC, phase, side, x, y);
}
JNIEXPORT jlong API(snapshot)(SESSION) { return DOC ? (jlong)(intptr_t)gw_snapshot(DOC) : 0; }
// Consumes the detached snapshot on every path, including conversion errors.
JNIEXPORT jboolean API(write)(SESSION, jstring path, jboolean png) {
    const char *name = path ? (*env)->GetStringUTFChars(env, path, NULL) : NULL;
    bool ok = gw_write_and_release(DOC, name, png);
    if (name) (*env)->ReleaseStringUTFChars(env, path, name);
    return ok;
}

#define WORK(name) JNICALL Java_studio_irism_experimental_Workspace_##name
JNIEXPORT jlong WORK(open)(JNIEnv *env, jclass cls, jstring file) {
    if (!file) return 0;
    const char *name = (*env)->GetStringUTFChars(env, file, NULL);
    if (!name) return 0;
    void *doc = iw_open_mobile(name);
    (*env)->ReleaseStringUTFChars(env, file, name);
    return (jlong)(intptr_t)doc;
}
JNIEXPORT jint WORK(info)(SESSION, jint field) { return (jint)iw_info(DOC, field); }
static bool allowed(void *doc, jint op) {
    if (!doc) return false;
    if (op==241 || op==242 || op==247)
        return iw_info(doc,241)<iw_mobile_limit(6);
    switch(op) {
        case 11: {
            uint32_t count=iw_info(doc,18);
            return count>0 && count<=iw_mobile_limit(2) && gw_info(doc,2)<=iw_mobile_limit(2)-count;
        }
        case 10: case 201: case 203: case 207: case 209: case 226: case 233: case 260:
        case 370: case 371: case 375: case 380: case 431: case 433: case 1250:
            return gw_info(doc,2)<iw_mobile_limit(2);
        default: return op<290 || op>307 || gw_info(doc,2)<iw_mobile_limit(2);
    }
}
JNIEXPORT jboolean WORK(action)(SESSION, jint op, jint arg) {
    return allowed(DOC,op) && iw_action(DOC,op,arg);
}
static char *get_text(JNIEnv *env,jbyteArray bytes) {
    if (!bytes) return NULL;
    jsize n=(*env)->GetArrayLength(env,bytes);
    if (n<0 || n>65536) return NULL;
    char *str=malloc((size_t)n+1);
    if (!str) return NULL;
    if (n) (*env)->GetByteArrayRegion(env,bytes,0,n,(jbyte *)str);
    if ((*env)->ExceptionCheck(env) || memchr(str,0,n)) {free(str);return NULL;}
    str[n]=0;
    return str;
}
JNIEXPORT jboolean WORK(commandUtf8)(SESSION,jint op,jint arg,jbyteArray bytes) {
    if (!allowed(DOC,op)) return JNI_FALSE;
    char *s=get_text(env,bytes);
    bool ok=s && iw_command(DOC,op,arg,s);
    free(s);
    return ok;
}
JNIEXPORT jboolean WORK(placeBytes)(SESSION,jobject src,jint w,jint h,jint x,jint y,jbyteArray bytes) {
    if (!DOC || !src) return JNI_FALSE;
    jlong n=(*env)->GetDirectBufferCapacity(env,src);
    char *s=get_text(env,bytes);
    bool ok=s && n>0 && iw_place_rgba(DOC,(*env)->GetDirectBufferAddress(env,src),(size_t)n,w,h,x,y,s);
    free(s);
    return ok;
}
JNIEXPORT jbyteArray WORK(contentBytes)(SESSION) {
    size_t n=iw_text_content(DOC,NULL,0);
    if (!n || n>65536) return NULL;
    uint8_t *p=malloc(n+1);
    if (!p) return NULL;
    n=iw_text_content(DOC,p,n+1);
    jbyteArray bytes=(*env)->NewByteArray(env,(jsize)n);
    if (bytes) (*env)->SetByteArrayRegion(env,bytes,0,(jsize)n,(const jbyte *)p);
    free(p);
    return bytes;
}
JNIEXPORT jboolean WORK(preview)(SESSION,jint i,jobject dst,jint w,jint h){
    if (!DOC || !dst) return JNI_FALSE;
    jlong n=(*env)->GetDirectBufferCapacity(env,dst);
    return n>0 && iw_preview(DOC,i,(*env)->GetDirectBufferAddress(env,dst),(size_t)n,w,h);
}
JNIEXPORT jboolean WORK(thumbnail)(SESSION,jint i,jobject dst,jint side){
    if (!DOC || !dst) return JNI_FALSE;
    jlong n=(*env)->GetDirectBufferCapacity(env,dst);
    return n>0 && iw_thumbnail(DOC,i,(*env)->GetDirectBufferAddress(env,dst),(size_t)n,side);
}
JNIEXPORT jboolean WORK(canWrite)(SESSION,jint format){return iw_can_write(DOC,format);}
JNIEXPORT jboolean WORK(write)(SESSION,jstring path,jint format){
    const char *p=path ? (*env)->GetStringUTFChars(env,path,NULL):NULL;
    bool ok=iw_export(DOC,p,format);
    if (p) (*env)->ReleaseStringUTFChars(env,path,p);
    return ok;
}
JNIEXPORT jboolean WORK(place)(SESSION,jstring path){
    if (!DOC || !path || gw_info(DOC,2)>=iw_mobile_limit(2)) return JNI_FALSE;
    const char *p=(*env)->GetStringUTFChars(env,path,NULL);
    bool ok=p && iw_place(DOC,p);
    if (p) (*env)->ReleaseStringUTFChars(env,path,p);
    return ok;
}
JNIEXPORT jboolean WORK(gesture)(SESSION, jint tool, jint phase, jfloat x, jfloat y) {
    if (!DOC || (phase==0 && (tool==20 || tool==22 || tool==24) && gw_info(DOC,2)>=iw_mobile_limit(2))) return JNI_FALSE;
    return iw_gesture(DOC,tool,phase,x,y);
}
JNIEXPORT jboolean WORK(selection)(SESSION, jobject dest) {
    if (!dest) return JNI_FALSE;
    jlong n = (*env)->GetDirectBufferCapacity(env, dest);
    return n>0 && iw_selection(DOC, (*env)->GetDirectBufferAddress(env, dest), (size_t)n);
}
JNIEXPORT jint WORK(layerState)(SESSION, jint index) { return (jint)iw_layer_state(DOC,index); }
JNIEXPORT jboolean WORK(loadBrushes)(SESSION, jstring file) {
    if (!file) return JNI_FALSE;
    const char *name=(*env)->GetStringUTFChars(env, file, NULL);
    if (!name) return JNI_FALSE;
    bool ok=iw_load_brushes(DOC,name);
    (*env)->ReleaseStringUTFChars(env,file,name);
    return ok;
}
JNIEXPORT jbyteArray WORK(brushBytes)(SESSION, jint tip) {
    uint8_t name[1024];
    jsize n=(jsize)iw_brush_name(DOC,tip,name,sizeof name);
    jbyteArray bytes=(*env)->NewByteArray(env,n);
    if(bytes && n) (*env)->SetByteArrayRegion(env,bytes,0,n,(const jbyte*)name);
    return bytes;
}
JNIEXPORT jbyteArray WORK(nameBytes)(SESSION, jint index) {
    uint8_t name[1024];
    jsize n=(jsize)iw_layer_name(DOC,index,name,sizeof name);
    jbyteArray bytes=(*env)->NewByteArray(env,n);
    if (bytes && n) (*env)->SetByteArrayRegion(env,bytes,0,n,(const jbyte*)name);
    return bytes;
}

JNIEXPORT jboolean WORK(figureCanvas)(SESSION,jobject dst,jint w,jint h) {
    if(!DOC || !dst || w<=0 || h<=0 || w>1536 || h>1536)return JNI_FALSE;
    jlong n=(*env)->GetDirectBufferCapacity(env,dst);
    return n>0 && iw_figure_canvas(DOC,(*env)->GetDirectBufferAddress(env,dst),(size_t)n,w,h);
}
JNIEXPORT jboolean WORK(figurePreview)(SESSION,jobject dst,jint w,jint h) {
    jlong n=dst?(*env)->GetDirectBufferCapacity(env,dst):0;
    return n>0 && iw_figure_preview(DOC,(*env)->GetDirectBufferAddress(env,dst),(size_t)n,w,h);
}
JNIEXPORT jboolean WORK(figureDrag)(SESSION,jint phase,jfloat x,jfloat y) {
    return iw_figure_drag(DOC,phase,x,y);
}
JNIEXPORT jboolean WORK(fitPressure)(JNIEnv *env,jclass cls,jfloatArray samples,jint count,jfloatArray xy) {
    if(!samples||!xy||count<24||count>8192||(*env)->GetArrayLength(env,samples)<count||(*env)->GetArrayLength(env,xy)<6)return JNI_FALSE;
    jfloat *raw=(*env)->GetFloatArrayElements(env,samples,NULL);
    if(!raw)return JNI_FALSE;
    float points[6];
    bool ok=iw_pressure_fit(raw,count,points,6);
    (*env)->ReleaseFloatArrayElements(env,samples,raw,JNI_ABORT);
    if(ok)(*env)->SetFloatArrayRegion(env,xy,0,6,points);
    return ok&&!(*env)->ExceptionCheck(env);
}
static bool get_curve(JNIEnv *env,jfloatArray xy,jint count,float *data) {
    if(!xy||count<1||count>16||(*env)->GetArrayLength(env,xy)<count*2)return false;
    (*env)->GetFloatArrayRegion(env,xy,0,count*2,data);
    return !(*env)->ExceptionCheck(env);
}
JNIEXPORT jboolean WORK(validPressure)(JNIEnv *env,jclass cls,jfloatArray xy,jint count) {
    float data[32];return get_curve(env,xy,count,data)&&iw_pressure_valid(data,count);
}
JNIEXPORT jfloat WORK(mapPressure)(JNIEnv *env,jclass cls,jfloat pressure,jfloatArray xy,jint count) {
    float data[32];return get_curve(env,xy,count,data)?iw_pressure_value(pressure,data,count):gw_pressure(pressure,0);
}
JNIEXPORT jboolean WORK(transferClipboard)(SESSION,jlong next){
    return iw_transfer_clipboard(DOC,(void*)(intptr_t)next);
}
JNIEXPORT jboolean WORK(valueMark)(SESSION,jint tool,jint tone,jfloat diameter,jfloatArray points,jint count){
    if(!DOC || !points || count<1 || count>8192 || (*env)->GetArrayLength(env,points)<count*2)return JNI_FALSE;
    jfloat *xy=(*env)->GetFloatArrayElements(env,points,NULL);
    if(!xy)return JNI_FALSE;
    bool ok=iw_value_mark(DOC,tool,tone,diameter,xy,(size_t)count);
    (*env)->ReleaseFloatArrayElements(env,points,xy,JNI_ABORT);
    return ok;
}
JNIEXPORT jboolean WORK(brushMark)(SESSION,jint kind,jfloat size,jobject dst) {
    jlong n=dst?(*env)->GetDirectBufferCapacity(env,dst):0;
    return n>0 && iw_brush_mark(DOC,kind,size,(*env)->GetDirectBufferAddress(env,dst),(size_t)n);
}
JNIEXPORT jboolean WORK(brushPreview)(SESSION,jint kind,jfloat size,jint opacity,jobject dst) {
    jlong n=dst?(*env)->GetDirectBufferCapacity(env,dst):0;
    return n>0 && opacity>=0 && opacity<=255 && iw_brush_preview(DOC,kind,size,opacity,(*env)->GetDirectBufferAddress(env,dst),(size_t)n);
}

JNIEXPORT jlong WORK(infer)(JNIEnv *env,jclass cls,jstring directory,jbyteArray prompt,jlong seed) {
    if(!directory)return 0;
    char *text=get_text(env,prompt);
    if(!text)return 0;
    const char *dir=(*env)->GetStringUTFChars(env,directory,NULL);
    void *r=dir?iw_infer(dir,text,(uint64_t)seed):NULL;
    if(dir)(*env)->ReleaseStringUTFChars(env,directory,dir);
    free(text);
    return (jlong)(intptr_t)r;
}
JNIEXPORT jboolean WORK(takePose)(SESSION,jlong result) {
    return iw_take_pose(DOC,(void *)(intptr_t)result);
}

#define BUDGET(name) JNICALL Java_studio_irism_experimental_MemoryBudget_##name
JNIEXPORT jint BUDGET(budget)(JNIEnv *env,jclass cls,jint mib){return iw_mobile_budget(mib<0?0:mib);}
JNIEXPORT jint BUDGET(limit)(JNIEnv *env,jclass cls,jint id){return iw_mobile_limit(id);}
JNIEXPORT jboolean BUDGET(fits)(JNIEnv *env,jclass cls,jint w,jint h,jint n){return iw_mobile_fits(w,h,n);}
JNIEXPORT void BUDGET(trim)(SESSION,jint level){if(DOC)iw_mobile_trim(DOC,level);}
JNIEXPORT jbyteArray WORK(schemaBytes)(JNIEnv *env,jclass cls,jint lang){
    size_t n=iw_schema(lang,NULL,0);
    if(!n || n>8388608)return (*env)->NewByteArray(env,0);
    uint8_t *tmp=malloc(n);
    if(!tmp)return (*env)->NewByteArray(env,0);
    size_t a=iw_schema(lang,tmp,n);
    jbyteArray dst=(*env)->NewByteArray(env,(jsize)a);
    if(dst && a)(*env)->SetByteArrayRegion(env,dst,0,(jsize)a,(const jbyte*)tmp);
    free(tmp);return dst;
}
JNIEXPORT jboolean WORK(panelPreview)(SESSION,jint id,jobject dst,jint w,jint h){
    jlong n=dst?(*env)->GetDirectBufferCapacity(env,dst):0;
    return n>0 && iw_panel_preview(DOC,id,(*env)->GetDirectBufferAddress(env,dst),(size_t)n,w,h);
}
JNIEXPORT jboolean WORK(panelDrag)(SESSION,jint id,jint phase,jfloat x,jfloat y){
    return iw_panel_drag(DOC,id,phase,x,y);
}
JNIEXPORT jlong WORK(restore)(JNIEnv *env,jclass cls,jstring path){
    if(!path)return 0;
    const char *p=(*env)->GetStringUTFChars(env,path,NULL);
    if (!p)return 0;
    void *doc=iw_restore(p,true);
    (*env)->ReleaseStringUTFChars(env,path,p);
    return (jlong)(intptr_t)doc;
}
JNIEXPORT jboolean WORK(photoSet)(SESSION,jfloatArray coords,jint w,jint h){
    if(!coords || (*env)->GetArrayLength(env,coords)!=40 || !DOC || gw_info(DOC,2)>=iw_mobile_limit(2))return JNI_FALSE;
    jfloat points[40];
    (*env)->GetFloatArrayRegion(env,coords,0,40,points);
    return !(*env)->ExceptionCheck(env) && iw_photo_set(DOC,points,40,w,h);
}
JNIEXPORT jint WORK(photoDecode)(JNIEnv *env,jclass cls,jstring path,jobject dst){
    jlong n=dst?(*env)->GetDirectBufferCapacity(env,dst):0;
    if(n<=0 || !path)return 0;
    const char *p=(*env)->GetStringUTFChars(env,path,NULL);
    if(!p)return 0;
    uint32_t dims=iw_photo_decode(p,(*env)->GetDirectBufferAddress(env,dst),(size_t)n);
    (*env)->ReleaseStringUTFChars(env,path,p);
    return (jint)dims;
}
JNIEXPORT jfloatArray WORK(photoDetect)(JNIEnv *env,jclass cls,jstring dir,jobject buffer,jint w,jint h){
    jlong n=buffer?(*env)->GetDirectBufferCapacity(env,buffer):0;
    if(n<=0 || !dir)return NULL;
    const char *p=(*env)->GetStringUTFChars(env,dir,NULL);
    if(!p)return NULL;
    jfloat points[40];
    bool ok=iw_photo_detect(p,(*env)->GetDirectBufferAddress(env,buffer),(size_t)n,w,h,points);
    (*env)->ReleaseStringUTFChars(env,dir,p);
    if(!ok)return NULL;
    jfloatArray dst=(*env)->NewFloatArray(env,40);
    if(dst)(*env)->SetFloatArrayRegion(env,dst,0,40,points);
    return dst;
}

JNIEXPORT jbyteArray WORK(catalogBytes)(JNIEnv *env,jclass cls,jint lang,jint section) {
    typedef size_t (*GetCatalog)(uint32_t,uint8_t *,size_t);
    static const GetCatalog tables[]={iw_workflow,iw_brush_schema,iw_filter_schema,iw_pose_schema};
    if(section<0 || (size_t)section>=sizeof tables / sizeof *tables)return NULL;
    GetCatalog get=tables[section];
    size_t n=get(lang,NULL,0);
    if(n==0||n>8388608)return NULL;
    uint8_t *buf=malloc(n);
    if(!buf)return NULL;
    size_t copied=get(lang,buf,n);
    jbyteArray result=copied==n?(*env)->NewByteArray(env,(jsize)n):NULL;
    if(result)(*env)->SetByteArrayRegion(env,result,0,(jsize)n,(const jbyte*)buf);
    free(buf);
    return result;
}
