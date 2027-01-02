package studio.irism.experimental;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.widget.Button;
// Single-stroke pictograms drawn in a 24-unit grid, independent of emoji fonts.
final class DockIcon extends Button {
    static final int NEW=0, OPEN=1, SAVE=2, EXPORT=3, UNDO=4, REDO=5, MINUS=6, PLUS=7, FIT=8,
            MIRROR=9, FULL=10, PAN=11, MOVE=12, SELECT=13, WAND=14, PICK=15, INK=16,
            PENCIL=17, BRUSH=18, ERASE=19, FILL=20, LINE=21, RECT=22, OVAL=23, SETTINGS=24,
            LAYERS=25, UP=26, DOWN=27, COPY=28, EYE=29, TURN=30,
            NAVIGATE=31, PERSON=32, PASTE=33, CUT=34, CLEAR=35, EDIT_PEN=36, GLAZE=37, IMPORT=38, DELETE=39;
    private final Paint line=new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape=new Path();
    private final int code;
    private boolean chosen;
    DockIcon(Studio app,int code,String label,Runnable run){
        super(app);this.code=code;
        setBackgroundColor(DeskStyle.HEADER_BG);setMinimumWidth(0);setMinimumHeight(0);
        setPadding(0,0,0,0);setContentDescription(label);setTooltipText(label);
        setOnClickListener(v->{if(app.ready())run.run();});
        line.setStyle(Paint.Style.STROKE);
        line.setStrokeJoin(Paint.Join.ROUND);line.setStrokeCap(Paint.Cap.ROUND);
        line.setStrokeWidth(1.65f);
        glyph();
    }
    void select(boolean on){if(chosen!=on){chosen=on;invalidate();}}
    private void segments(float... v){
        shape.moveTo(v[0],v[1]);for(int i=2;i<v.length;i+=2)shape.lineTo(v[i],v[i+1]);
    }
    private void box(float l,float t,float r,float b){shape.addRect(l,t,r,b,Path.Direction.CW);}
    private void dot(float x,float y,float r){shape.addCircle(x,y,r,Path.Direction.CW);}
    private void glyph(){
        if(DeskStyle.draw(code,shape))return;
        switch(code){
            case MINUS: segments(4,12,20,12);if(code==PLUS)segments(12,4,12,20);break;
            case FIT:case FULL: segments(3,9,3,3,9,3);segments(15,3,21,3,21,9);
                segments(3,15,3,21,9,21);segments(15,21,21,21,21,15);
                if(code==FIT)box(7,8,17,16);break;
            case MIRROR: segments(12,2,12,22);segments(9,6,2,18,9,18,9,6);segments(15,6,22,18,15,18,15,6);break;
            case LINE: box(2,17,6,21);box(18,3,22,7);segments(6,17,18,7);break;
            case LAYERS: segments(2,8,12,3,22,8,12,13,2,8);
                segments(2,12,12,17,22,12);segments(2,16,12,21,22,16);break;
            case UP:case DOWN: segments(5,15,12,8,19,15);break;
            case EYE: shape.moveTo(2,12);shape.quadTo(12,-1,22,12);
                shape.quadTo(12,25,2,12);dot(12,12,3);break;
            case NAVIGATE: box(2,4,22,20);box(5,7,15,14);break;
            case PERSON: dot(12,4,2.2f);
                segments(3,7,12,9,21,7);segments(12,9,12,14);
                segments(6,22,12,14,18,22);break;
            case CLEAR: segments(3,8,3,4,7,4);segments(10,4,15,4);segments(18,4,21,4,21,8);
                segments(21,11,21,14);segments(21,17,21,20,16,20);
                segments(13,20,9,20);segments(6,20,3,20,3,17);segments(3,14,3,11);
                segments(2,2,22,22);break;
            case EDIT_PEN: segments(2,21,5,11,11,6,17,12,13,17,2,21,8,15);
                dot(9,14,1.4f);segments(15,4,22,4);segments(18.5f,1,18.5f,7);break;
        }
    }
    @Override protected void onDraw(Canvas c){
        if(chosen||isPressed())c.drawColor(DeskStyle.SELECT);
        line.setColor(chosen?DeskStyle.ACTIVE:DeskStyle.DIM);
        float scale=Math.min(getWidth(),getHeight())*0.62f/24f;
        c.save();c.translate(getScrollX()+getWidth()*0.5f,getScrollY()+getHeight()*0.5f);
        c.scale(scale,code==DOWN?-scale:scale);
        c.translate(-12,-12);c.drawPath(shape,line);c.restore();
    }
}
