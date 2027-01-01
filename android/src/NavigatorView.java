package studio.irism.experimental;

import android.graphics.*;
import android.view.MotionEvent;
import android.view.View;

// Read the retained composition without draining the engine's dirty rect.
final class NavigatorView extends View {
    private final Studio app;
    private final Board board;
    private final CanvasTransform camera;
    private final RectF page=new RectF();
    private final Paint paper=new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Paint outline=new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path frame=new Path();
    private int owner=-1;
    NavigatorView(Studio app){
        super(app);this.app=app;board=app.board;camera=board.workspaceView();
        setContentDescription(L10n.t("導航器，拖曳平移畫布"));setBackgroundColor(0xff414347);
        outline.setStyle(Paint.Style.STROKE);
    }
    @Override protected void onDraw(Canvas c){
        Bitmap content=board.workspaceBitmap();
        if(content.isRecycled() || board!=app.board || getWidth()<=8 || getHeight()<=8)return;
        float s=Math.min((getWidth()-8f)/camera.width,(getHeight()-8f)/camera.height);
        float x=(getWidth()-camera.width*s)*.5f,y=(getHeight()-camera.height*s)*.5f;
        page.set(x,y,getWidth()-x,getHeight()-y);
        c.drawBitmap(content,null,page,paper);
        frame.rewind();
        for(int i=0;i<4;i++){
            float u=(i==0||i==3)?0:board.getWidth(),v=i<2?0:board.getHeight();
            float a=x+s*camera.toX(u,v),b=y+s*camera.toY(u,v);
            if(i==0)frame.moveTo(a,b);else frame.lineTo(a,b);
        }
        frame.close();
        outline.setStrokeWidth(3.5f);outline.setColor(0x99091b21);c.drawPath(frame,outline);
        outline.setStrokeWidth(1.6f);outline.setColor(0xff82e2e5);c.drawPath(frame,outline);
    }

    @Override public boolean onTouchEvent(MotionEvent e){
        if(!app.ready() || board!=app.board || page.isEmpty())return false;
        int action=e.getActionMasked();
        if(action==MotionEvent.ACTION_DOWN){
            if(!page.contains(e.getX(),e.getY()))return false;
            owner=e.getPointerId(0);getParent().requestDisallowInterceptTouchEvent(true);
        }
        int i=e.findPointerIndex(owner);
        if(i<0 || action==MotionEvent.ACTION_CANCEL || action==MotionEvent.ACTION_UP ||
                (action==MotionEvent.ACTION_POINTER_UP && e.getActionIndex()==i)){
            owner=-1;getParent().requestDisallowInterceptTouchEvent(false);return true;
        }
        float u=Math.max(0,Math.min(1,(e.getX(i)-page.left)/page.width()));
        float v=Math.max(0,Math.min(1,(e.getY(i)-page.top)/page.height()));
        focus(board,u*camera.width,v*camera.height);
        postInvalidateOnAnimation();return true;
    }
    // The same document point is restored after a tab switch even when its
    // previous view was rotated or mirrored on a different screen.
    static void focus(Board board,float x,float y){
        CanvasTransform camera=board.workspaceView();
        double a=Math.toRadians(camera.angle);
        float dx=(x-camera.width*.5f)*camera.scale*(camera.flipped?-1:1);
        float dy=(y-camera.height*.5f)*camera.scale;
        camera.anchor(camera.centerX()+(float)(Math.cos(a)*dx-Math.sin(a)*dy),
                camera.centerY()+(float)(Math.sin(a)*dx+Math.cos(a)*dy),1);
        camera.move(board.getWidth()*.5f,board.getHeight()*.5f,1);
        board.postInvalidateOnAnimation();
    }
}
