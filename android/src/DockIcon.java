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
            NAVIGATE=31, PERSON=32, PASTE=33, CUT=34, CLEAR=35, EDIT_PEN=36;
    private final Paint line=new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape=new Path();
    private final int code;
    private boolean chosen;
    DockIcon(Studio app,int code,String label,Runnable run){
        super(app);this.code=code;
        setBackgroundColor(0xff2b2d30);setMinimumWidth(0);setMinimumHeight(0);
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
        switch(code){
            case NEW:segments(14,21,4,21,4,3,14,3,19,8,19,12);segments(13,3,13,9,19,9);
                segments(14,17,22,17);segments(18,13,18,21);break;
            case OPEN:segments(2,18,2,5,9,5,11,8,20,8,20,10);
                segments(2,19,6,10,22,10,18,19,2,19);break;
            case SAVE:segments(3,3,17,3,21,7,21,21,3,21,3,3);
                box(7,3,15,9);box(7,14,17,21);break;
            case EXPORT:segments(3,14,3,20,21,20,21,14);
                segments(6,9,12,3,18,9);segments(12,3,12,16);break;
            case REDO:case UNDO:segments(9,4,3,10,9,16);segments(3,10,14,10);
                shape.cubicTo(19,10,21,14,21,19);break;
            case MINUS:case PLUS:segments(4,12,20,12);if(code==PLUS)segments(12,4,12,20);break;
            case FIT:case FULL:segments(3,9,3,3,9,3);segments(15,3,21,3,21,9);
                segments(3,15,3,21,9,21);segments(15,21,21,21,21,15);
                if(code==FIT)box(7,8,17,16);break;
            case MIRROR:segments(12,2,12,22);segments(9,6,2,18,9,18,9,6);segments(15,6,22,18,15,18,15,6);break;
            case PAN:segments(8,21,2,12,4,11,7,14,6,5,8,4,10,11,10,2,12,2,13,11,14,3,16,4,16,11,
                19,6,21,7,19,17,16,21,8,21);break;
            case MOVE:segments(2,12,22,12);segments(12,2,12,22);segments(9,5,12,2,15,5);
                segments(9,19,12,22,15,19);segments(5,9,2,12,5,15);segments(19,9,22,12,19,15);break;
            case SELECT:shape.addOval(3,4,21,16,Path.Direction.CW);dot(9,17,2.5f);
                shape.moveTo(11,16);shape.quadTo(12,23,19,20);break;
            case WAND:segments(3,20,14,9,16,11,5,22,3,20);
                segments(16,2,16,6);segments(14,4,18,4);segments(18,15,22,15);segments(20,13,20,17);
                segments(8,5,8,8);segments(6,6,10,6);break;
            case PICK:segments(4,18,14,8,16,10,6,20,3,21,4,18);
                segments(12,6,18,12);segments(14,7,19,2,22,5,17,10);break;
            case INK:segments(3,21,7,9,15,5,19,9,15,17,3,21,10,14);
                dot(11,13,1.6f);segments(15,5,18,2,22,6,19,9);break;
            case PENCIL:segments(3,21,5,15,17,3,21,7,9,19,3,21);segments(5,15,9,19);segments(14,6,18,10);break;
            case BRUSH:segments(7,13,19,2,21,4,11,16);shape.cubicTo(10,21,7,21,2,21);
                shape.cubicTo(6,19,2,14,7,13);segments(7,13,11,16);break;
            case ERASE:segments(8,20,2,14,14,2,22,10,12,20,8,20,21,20);segments(7,9,15,17);break;
            case FILL:segments(2,13,12,3,20,11,10,21,2,13);segments(4,13,18,13);
                segments(5,3,11,10);dot(20,18,1.6f);break;
            case LINE:box(2,17,6,21);box(18,3,22,7);segments(6,17,18,7);break;
            case RECT:box(3,5,21,19);break;
            case OVAL:shape.addOval(2,5,22,19,Path.Direction.CW);break;
            case SETTINGS:segments(3,7,8,7);segments(12,7,21,7);dot(10,7,2);
                segments(3,17,13,17);segments(17,17,21,17);dot(15,17,2);break;
            case LAYERS:segments(2,8,12,3,22,8,12,13,2,8);
                segments(2,12,12,17,22,12);segments(2,16,12,21,22,16);break;
            case UP:case DOWN:segments(5,15,12,8,19,15);break;
            case COPY:box(8,8,21,21);segments(5,16,3,16,3,3,16,3,16,5);break;
            case EYE:shape.moveTo(2,12);shape.quadTo(12,-1,22,12);
                shape.quadTo(12,25,2,12);dot(12,12,3);break;
            case TURN:shape.addArc(4,4,20,20,-135,275);segments(4,3,4,9,10,9);break;
            case NAVIGATE:box(2,4,22,20);box(5,7,15,14);break;
            case PERSON:dot(12,4,2.2f);
                segments(3,7,12,9,21,7);segments(12,9,12,14);
                segments(6,22,12,14,18,22);break;
            case PASTE:box(8,2,16,6);segments(8,4,4,4,4,22,20,22,20,4,16,4);
                segments(8,11,16,11);segments(8,15,14,15);break;
            case CUT:dot(6,18,3);dot(18,18,3);
                segments(8,16,19,3);segments(5,3,16,16);break;
            case CLEAR:segments(3,8,3,4,7,4);segments(10,4,15,4);segments(18,4,21,4,21,8);
                segments(21,11,21,14);segments(21,17,21,20,16,20);
                segments(13,20,9,20);segments(6,20,3,20,3,17);segments(3,14,3,11);
                segments(2,2,22,22);break;
            case EDIT_PEN:segments(2,21,5,11,11,6,17,12,13,17,2,21,8,15);
                dot(9,14,1.4f);segments(15,4,22,4);segments(18.5f,1,18.5f,7);break;
        }
    }
    @Override protected void onDraw(Canvas c){
        if(chosen||isPressed())c.drawColor(0xff37545e);
        line.setColor(chosen?0xff93e2ee:0xffc0c7cf);
        float scale=Math.min(getWidth(),getHeight())*0.62f/24f;
        c.save();c.translate(getScrollX()+getWidth()*0.5f,getScrollY()+getHeight()*0.5f);
        c.scale(code==REDO?-scale:scale,code==DOWN?-scale:scale);
        c.translate(-12,-12);c.drawPath(shape,line);c.restore();
    }
}
