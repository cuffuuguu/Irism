package studio.irism.experimental;

import android.graphics.*;
import android.graphics.drawable.Drawable;

// Symbolic brush category glyphs. No brush, document or imported artwork is sampled.
final class BrushMark extends Drawable {
    private final int w,h;
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path=new Path();
    BrushMark(int width,int height,int id){
        w=width;h=height;
        paint.setColor(id==16||id==17?0xff9eb6c0:0xffdde6ec);
        float weight=id==11||id==14||id==15?1.25f:id==16||id==19?8:4;
        path.moveTo(1,12);
        path.cubicTo(11,1,22,16,34,7);
        path.cubicTo(22,16+weight,11,1+weight,1,12);
        path.close();
    }
    public int getIntrinsicWidth(){return w;}
    public int getIntrinsicHeight(){return h;}
    public void draw(Canvas c){
        c.save();Rect b=getBounds();
        c.translate(b.left,b.top);c.scale(b.width()/35f,b.height()/19f);
        c.drawPath(path,paint);c.restore();
    }
    public int getOpacity(){return PixelFormat.TRANSLUCENT;}
    public void setAlpha(int alpha){paint.setAlpha(alpha);invalidateSelf();}
    public void setColorFilter(ColorFilter filter){paint.setColorFilter(filter);invalidateSelf();}
}
