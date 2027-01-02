package studio.irism.experimental;

// The 20 slots are documented in navigation.h. A transform owns no native
// handle, so changing documents never leaks a gesture or a camera.
final class CanvasTransform {
    static {System.loadLibrary("irism");}
    private static native boolean step(double[] data,int op,double a,double b,double c,double d);
    static native int route(int phase,int owner,int source,int flags);
    static native int button(int side,int flags);

    private final double[] data=new double[20];
    final int width,height;
    float scale=1f,left,top,angle;
    boolean flipped;
    private float lastX=Float.NaN,lastY;
    CanvasTransform(int width,int height){
        if(width<=0 || height<=0)throw new IllegalArgumentException();
        this.width=width;this.height=height;
        data[0]=width;data[1]=height;
    }
    private void update(int op,double a,double b,double c,double d){
        if(!step(data,op,a,b,c,d))return;
        scale=(float)data[4];angle=(float)data[7];flipped=data[8]!=0;
        left=(float)data[18];top=(float)data[19];
        lastX=Float.NaN;
    }
    float centerX(){return (float)data[5];}
    float centerY(){return (float)data[6];}
    // Both components of one sample share a single inverse projection.
    private boolean map(float x,float y){
        if(lastX==x && lastY==y)return true;
        if(!step(data,5,x,y,0,0))return false;
        lastX=x;lastY=y;return true;
    }
    float toX(float x,float y){return map(x,y)?(float)data[16]:Float.NaN;}
    float toY(float x,float y){return map(x,y)?(float)data[17]:Float.NaN;}
    float toX(float x){return toX(x,(float)data[3]/2f);}
    float toY(float y){return toY((float)data[2]/2f,y);}
    boolean contains(float x,float y){
        return map(x,y)&&data[16]>=0&&data[16]<width&&data[17]>=0&&data[17]<height;
    }
    void resize(int w,int h){update(0,w,h,0,0);}
    void center(){update(1,0,0,0,0);}
    void anchor(float x,float y,float span){update(2,x,y,span,0);}
    void move(float x,float y,float span){move(x,y,span,0);}
    void move(float x,float y,float span,float rotation){update(3,x,y,span,rotation);}
    void change(float factor,float rotation,boolean flip){update(4,factor,rotation,flip?1:0,0);}
    void translate(float dx,float dy){update(7,dx,dy,0,0);}
    void scroll(float x,float y,float dx,float dy){update(10,x,y,dx,dy);}
}
