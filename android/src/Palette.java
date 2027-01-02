package studio.irism.experimental;

import android.graphics.*;
import android.view.*;
import android.widget.*;
import java.nio.ByteBuffer;
import java.util.Locale;

final class Palette {
    private final Studio app;
    private final Button[] shades=new Button[5], roles=new Button[4],lights=new Button[2];
    private final Button[] locks=new Button[3];
    private TextView current;
    private Disc disc;
    private final Chip[] chips=new Chip[3];

    // The native wheel holds the selected ink. Store only the other colour
    // with the open document, so no duplicate RGB can drift from the wheel.
    static final class Inks {
        int alternate=0xffffff,selected;
        boolean transparent;
        int rgb(long doc,int slot){return slot==selected?Bridge.color(doc,1):alternate;}
        void save(long doc,android.content.SharedPreferences prefs){
            if(doc==0)return;
            byte[] bytes=Workspace.inkDump(doc);
            if(bytes==null)return;
            prefs.edit().putString("inks.settings",android.util.Base64.encodeToString(bytes,android.util.Base64.NO_WRAP))
                    .putInt("inks.fore",rgb(doc,0)).putInt("inks.back",rgb(doc,1))
                    .putInt("inks.slot",selected).putBoolean("inks.clear",transparent).apply();
        }
        void load(long doc,android.content.SharedPreferences prefs){
            String data=prefs.getString("inks.settings","");
            if(doc==0||data.isEmpty()||data.length()>90000)return;
            try{
                if(!Workspace.inkLoad(doc,android.util.Base64.decode(data,android.util.Base64.NO_WRAP)))return;
            }catch(IllegalArgumentException corrupt){return;}
            selected=prefs.getInt("inks.slot",0)==1?1:0;
            int main=prefs.getInt("inks.fore",Bridge.color(doc,1))&0xffffff;
            int back=prefs.getInt("inks.back",0xffffff)&0xffffff;
            alternate=selected==0?back:main;
            Bridge.pick(doc,5,selected==0?main:back);
            transparent=prefs.getBoolean("inks.clear",false);
        }
        void select(long doc,int slot){
            if(slot==2){transparent=!transparent;return;}
            if(slot!=selected){
                int previous=Bridge.color(doc,1);
                if(!Bridge.pick(doc,5,alternate))return;
                selected=slot;alternate=previous;
            }
            transparent=false;
        }
    }

    Palette(Studio app){this.app=app;}
    static android.graphics.drawable.BitmapDrawable checker(Studio app){
        int span=Math.max(2,app.dp(5));
        Bitmap tile=Bitmap.createBitmap(2*span,2*span,Bitmap.Config.ARGB_8888);
        Canvas canvas=new Canvas(tile);
        canvas.drawColor(0xffadb4b8);
        Paint paint=new Paint();paint.setColor(0xfff7f7f7);
        canvas.drawRect(0,0,span,span,paint);canvas.drawRect(span,span,2*span,2*span,paint);
        android.graphics.drawable.BitmapDrawable background=new android.graphics.drawable.BitmapDrawable(app.getResources(),tile);
        background.setTileModeXY(Shader.TileMode.REPEAT,Shader.TileMode.REPEAT);
        return background;
    }
    private final class Chip extends View {
        final int slot;
        final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
        Chip(int i,String label){
            super(app);slot=i;setFocusable(true);
            setContentDescription(label);setTooltipText(label);
            setOnClickListener(v->{
                if(!app.ready() || disc.pointer>=0)return;
                app.inks().select(app.doc,slot);update();
            });
        }
        @Override protected void onDraw(Canvas canvas){
            if(app.doc==0)return;
            int w=getWidth(),h=getHeight(),edge=app.dp(3);
            paint.setColor(0xff101418);canvas.drawRect(0,0,w,h,paint);
            paint.setColor(isPressed()||isFocused()?Color.WHITE:isSelected()?Studio.MINT:0xff8a939b);
            int p=Math.max(1,app.dp(1));
            canvas.drawRect(p,p,w-p,h-p,paint);
            if(slot!=2){
                paint.setColor(0xff000000|app.inks().rgb(app.doc,slot));
                canvas.drawRect(edge,edge,w-edge,h-edge,paint);
            }else{
                int step=Math.max(2,app.dp(5));
                for(int x=edge;x<w-edge;x+=step)for(int y=edge;y<h-edge;y+=step){
                    paint.setColor(((x-edge)/step+(y-edge)/step)%2==0?0xfff7f7f7:0xff80868d);
                    canvas.drawRect(x,y,Math.min(x+step,w-edge),Math.min(y+step,h-edge),paint);
                }
            }
        }
    }
    private void chip(FrameLayout group,int i,String label,int x,int y,int w,int h){
        Chip c=chips[i]=new Chip(i,label);
        FrameLayout.LayoutParams p=new FrameLayout.LayoutParams(app.dp(w),app.dp(h));
        p.leftMargin=app.dp(x);p.topMargin=app.dp(y);
        group.addView(c,p);
    }
    View inlineDisc(int side,boolean compact){
        LinearLayout row=new LinearLayout(app);
        row.setGravity(Gravity.CENTER);
        FrameLayout group=new FrameLayout(app);
        int block=compact?31:40,offset=compact?15:19,width=block+offset;
        int strip=compact?22:28;
        chip(group,1,L10n.t("背景色"),offset,offset,block,block);
        chip(group,0,L10n.t("前景色"),0,0,block,block);
        chip(group,2,L10n.t("透明色"),0,width+3,width,strip);
        row.addView(group,app.dp(width),app.dp(width+3+strip));
        disc=new Disc();row.addView(disc,side,side);sync();
        return row;
    }
    void sync(){
        Inks inks=app.inks();
        int active=inks.transparent?2:inks.selected;
        for(Chip c:chips){c.setSelected(c.slot==active);c.invalidate();}
        // Keep the foreground swatch in front, even while editing the background.
        disc.invalidate();
    }
    void show(){
        LinearLayout box=app.panel();
        int room=app.getResources().getDisplayMetrics().heightPixels*2/3-app.dp(222);
        int side=Math.min(app.dp(268),Math.min(Math.max(app.dp(150),room),
                app.getResources().getDisplayMetrics().widthPixels*3/4));
        int space=Math.max(app.dp(88),app.getResources().getDisplayMetrics().widthPixels*3/4-app.dp(59));
        box.addView(inlineDisc(Math.min(side,space),false),-1,-2);
        current=app.label(box,"");current.setGravity(Gravity.CENTER);
        LinearLayout lockBar=app.bar(box);
        String[] captions={L10n.t("鎖明度"),L10n.t("鎖彩度"),L10n.t("鎖色相")};
        for(int i=0;i<3;i++){
            int bit=1<<i;
            locks[i]=app.button(lockBar,captions[i],()->{
                Workspace.action(app.doc,1800,Workspace.info(app.doc,1800)^bit);update();
            });
        }
        LinearLayout resources=app.bar(box);
        app.button(resources,L10n.t("色彩歷史"),this::history);
        app.button(resources,L10n.t("光源與環境色"),this::lighting);
        LinearLayout blends=app.bar(box);
        app.button(blends,L10n.t("中間色"),()->app.artist.grid(false,this::update));
        app.button(blends,L10n.t("近似色"),()->app.artist.grid(true,this::update));
        app.button(blends,L10n.t("色彩混合"),()->app.artist.mix(this::update));
        LinearLayout light=app.bar(box);
        for(int i=0;i<2;i++){
            final int n=i;
            lights[i]=app.button(light,n==0?L10n.t("以現色設光源"):L10n.t("以現色設環境"),()->{
                Workspace.action(app.doc,50+n,Bridge.color(app.doc,1));
                update();
            });
        }
        LinearLayout row=app.bar(box);
        String[] names={L10n.t("固有"),L10n.t("受光"),L10n.t("反射"),L10n.t("陰影")};
        for(int i=0;i<4;i++){
            final int n=i;
            roles[i]=app.button(row,names[i],()->{if(Workspace.action(app.doc,55,n))app.inks().transparent=false;update();});
        }
        android.app.AlertDialog[] panel={null};
        Button glaze=app.button(box,L10n.t("藏色筆"),()->{panel[0].dismiss();app.glazeBrush();});
        boolean usingGlaze=app.tool==Board.DRAW && app.tip==3;
        glaze.setSelected(usingGlaze);
        glaze.setTextColor(usingGlaze?Color.WHITE:Studio.MINT);
        glaze.setBackgroundColor(usingGlaze?DeskStyle.SELECT:DeskStyle.HEADER_BG);
        LinearLayout strips=app.bar(box);
        for(int i=0;i<5;i++){
            final int n=i;
            shades[i]=app.button(strips,"",()->{if(Bridge.pick(app.doc,4,n))app.inks().transparent=false;update();});
            shades[i].setContentDescription((L10n.t("藏色") + " ")+(i+1));
        }
        String[] levels={L10n.t("光源強度"),L10n.t("環境反射"),L10n.t("陰影深度")};
        for(int i=0;i<3;i++){
            final int field=52+i;
            app.range(box,levels[i],0,100,Workspace.info(app.doc,field),"%",n->{
                Workspace.action(app.doc,field,n);update();
            });
        }
        app.button(box,L10n.t("藏色")+"…",this::tune);
        update();
        panel[0]=app.dialog(L10n.t("調色"),box).setPositiveButton(L10n.t("完成"),null)
            .setOnDismissListener(d->{if(app.doc!=0){Bridge.wheel(app.doc,3,256,0,0);app.refresh();}}).show();
    }
    private void update(){
        if(app.doc==0)return;
        if(current==null){sync();app.refresh();return;}
        int rgb=Bridge.color(app.doc,1);
        current.setText(app.inks().transparent?L10n.t("透明色"):
                String.format(Locale.ROOT,"#%06X    ·    OKLCH   L %.1f",rgb,Bridge.color(app.doc,2)/10f));
        int mask=Workspace.info(app.doc,1800);
        for(int i=0;i<3;i++)Studio.highlight(locks[i],(mask&(1<<i))!=0);
        for(int i=0;i<2;i++)Studio.swatch(lights[i],Workspace.info(app.doc,50+i));
        for(int i=0;i<4;i++)Studio.swatch(roles[i],Workspace.info(app.doc,60+i));
        for(int i=0;i<5;i++)Studio.swatch(shades[i],Bridge.color(app.doc,10+i));
        sync();app.refresh();
    }

    private void tune(){
        LinearLayout box=app.panel();
        String[] names={L10n.t("色相偏移"),L10n.t("彩度"),L10n.t("冷暖")};
        Button[] preview=new Button[5];
        LinearLayout colors=new LinearLayout(app);box.addView(colors,-1,app.dp(36));
        for(int i=0;i<5;i++){
            int k=i;
            Button chip=app.button(colors,"",()->{
                if(Bridge.pick(app.doc,4,k))app.inks().transparent=false;
                update();
            });
            chip.setContentDescription(L10n.t("藏色")+" "+(k+1));
            chip.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));preview[i]=chip;
        }
        Runnable show=()->{
            for(int i=0;i<5;i++)Studio.swatch(preview[i],Bridge.color(app.doc,10+i));
        };
        show.run();
        for(int i=0;i<3;i++){
            int op=1810+i,max=i==0?180:100;
            app.range(box,names[i],-max,max,Workspace.info(app.doc,op),i==0?"°":"%",v->{
                Workspace.action(app.doc,op,v);show.run();update();
            });
        }
        app.dialog(L10n.t("藏色"),box).setPositiveButton(L10n.t("完成"),null)
            .setNeutralButton(L10n.t("重設"),(d,k)->{Workspace.action(app.doc,1813,0);update();}).show();
    }
    private Button sample(LinearLayout line,int color){
        Button b=new Button(app);
        b.setMinWidth(0);b.setMinimumWidth(0);
        b.setLayoutParams(new LinearLayout.LayoutParams(app.dp(38),app.dp(38)));
        b.setContentDescription(String.format(Locale.ROOT,"#%06X",color));Studio.swatch(b,color);
        line.addView(b);return b;
    }
    private void history(){
        LinearLayout box=app.panel();
        CheckBox enabled=new CheckBox(app);enabled.setText(L10n.t("記錄選色"));
        enabled.setChecked(Workspace.info(app.doc,1801)!=0);
        enabled.setOnCheckedChangeListener((v,on)->Workspace.action(app.doc,1801,on?1:0));
        box.addView(enabled);
        LinearLayout row=new LinearLayout(app);box.addView(row,-1,-2);
        Button base=sample(row,Bridge.color(app.doc,1));
        Button candidate=sample(row,Workspace.info(app.doc,1805));
        TextView delta=app.label(row,"");delta.setTextSize(12);
        Runnable compare=()->{
            int old=Bridge.color(app.doc,1),next=Workspace.info(app.doc,1805);
            Studio.swatch(base,old);Studio.swatch(candidate,next);
            int hue=Workspace.info(app.doc,1808);
            delta.setText(String.format(Locale.ROOT,"#%06X → #%06X\nΔL %+.3f   ΔC %+.3f   Δh %s",
                    old,next,Workspace.info(app.doc,1806)/1000f,Workspace.info(app.doc,1807)/1000f,hue==999?"—":hue+"°"));
        };
        compare.run();
        android.app.AlertDialog[] dialog={null};
        int count=Math.min(128,Workspace.info(app.doc,1802));
        LinearLayout strip=null;
        Button[] selected={null};
        int columns=Math.max(4,Math.min(8,(app.getResources().getConfiguration().screenWidthDp-116)/40));
        for(int i=0;i<count;i++){
            if(i%columns==0){strip=new LinearLayout(app);box.addView(strip,-1,-2);}
            int rgb=Workspace.info(app.doc,1900+i);
            Button b=sample(strip,rgb);
            b.setOnClickListener(v->{
                Workspace.action(app.doc,1805,rgb);compare.run();
                if(selected[0]!=null)selected[0].setText("");
                b.setText("✓");b.setPadding(0,0,0,0);selected[0]=b;
            });
        }
        dialog[0]=app.dialog(L10n.t("比較選色"),box).setNegativeButton(L10n.t("取消"),null)
            .setPositiveButton(L10n.t("套用"),(d,k)->{
                if(Workspace.action(app.doc,1809,0))app.inks().transparent=false;
                update();
            }).setNeutralButton(L10n.t("清空"),null).show();
        dialog[0].getButton(-3).setOnClickListener(v->new android.app.AlertDialog.Builder(app)
            .setMessage(L10n.t("清空色彩歷史？")).setNegativeButton(L10n.t("取消"),null)
            .setPositiveButton(L10n.t("清空"),(d,k)->{
                Workspace.action(app.doc,1804,0);dialog[0].dismiss();update();
            }).show());
    }
    private void lighting(){
        LinearLayout box=app.panel();
        String[] names={L10n.t("晨光"),L10n.t("晚霞"),L10n.t("陰天"),L10n.t("月光")};
        android.app.AlertDialog[] menu={null};
        for(int i=0;i<8;i++){
            int k=i;boolean custom=i>=4,has=!custom||Workspace.info(app.doc,1850+k)!=0;
            String label=custom?has?Workspace.inkName(app.doc,k):L10n.t("自訂")+" "+(k-3):names[k];
            LinearLayout row=new LinearLayout(app);row.setGravity(Gravity.CENTER_VERTICAL);
            box.addView(row,-1,-2);
            Runnable use=()->{if(Workspace.action(app.doc,1820,k)){menu[0].dismiss();update();}};
            if(has){
                sample(row,Workspace.info(app.doc,1830+k)).setOnClickListener(v->use.run());
                sample(row,Workspace.info(app.doc,1840+k)).setOnClickListener(v->use.run());
            }
            Button title=app.button(row,label,use);title.setSingleLine(true);title.setEnabled(has);
            title.setEllipsize(android.text.TextUtils.TruncateAt.END);
            title.setLayoutParams(new LinearLayout.LayoutParams(0,app.dp(45),1));
            if(!custom)continue;
            EditText name=new EditText(app);name.setSingleLine();name.setText(label);name.setSelectAllOnFocus(true);
            name.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(24)});
            Button save=app.button(row,L10n.t("儲存"),()->{
                android.app.AlertDialog dialog=new android.app.AlertDialog.Builder(app)
                    .setTitle(L10n.t("色組名稱")).setView(name)
                    .setPositiveButton(L10n.t("儲存"),null)
                    .setNegativeButton(L10n.t("取消"),null).create();
                dialog.setOnDismissListener(d->{
                    if(name.getParent() instanceof ViewGroup)((ViewGroup)name.getParent()).removeView(name);
                });
                dialog.show();
                dialog.getButton(-1).setOnClickListener(v->{
                    if(!Workspace.command(app.doc,1821,k,name.getText().toString().trim())){
                        name.setError(L10n.t("無法儲存設定"));return;
                    }
                    dialog.dismiss();menu[0].dismiss();lighting();
                });
            });
            save.setTextSize(12);
            if(has){
                Button remove=app.button(row,"×",()->new android.app.AlertDialog.Builder(app)
                    .setMessage(L10n.t("刪除")+" "+label+"？").setNegativeButton(L10n.t("取消"),null)
                    .setPositiveButton(L10n.t("刪除"),(d,n)->{Workspace.action(app.doc,1822,k);menu[0].dismiss();lighting();}).show());
                remove.setContentDescription(L10n.t("刪除")+" "+label);
            }
        }
        menu[0]=app.dialog(L10n.t("光源與環境色"),box).setPositiveButton(L10n.t("完成"),null).show();
    }
    private final class Disc extends View {
        final ByteBuffer bytes=ByteBuffer.allocateDirect(256*256*4);
        final Bitmap image=Bitmap.createBitmap(256,256,Bitmap.Config.ARGB_8888);
        final Paint paint=new Paint(Paint.FILTER_BITMAP_FLAG);
        final Rect rect=new Rect();
        int pointer=-1, display=-1, locked=-1;
        long session;
        private boolean changed=true;
        Disc(){super(app);setContentDescription(L10n.t("OKLCH 色環"));}
        protected void onDraw(Canvas c){
            if(app.doc==0)return;
            int rgb=Bridge.color(app.doc,1), lockState=Bridge.color(app.doc,3);
            if(changed || display!=rgb || locked!=lockState || session!=app.doc){
                if(!Bridge.render(app.doc,bytes,256))return;
                bytes.rewind();image.copyPixelsFromBuffer(bytes);
                changed=false;display=rgb;locked=lockState;session=app.doc;
            }
            rect.set(0,0,getWidth(),getHeight());c.drawBitmap(image,null,rect,paint);
        }
        @Override protected void onDetachedFromWindow(){
            if(pointer>=0 && session!=0 && app.doc==session)Bridge.wheel(session,3,256,0,0);
            pointer=-1;super.onDetachedFromWindow();
        }
        public boolean onTouchEvent(MotionEvent e){
            if(app.doc==0 || getWidth()==0 || getHeight()==0)return false;
            int action=e.getActionMasked();
            if(action==MotionEvent.ACTION_DOWN){
                if(current==null && !app.ready())return false;
                pointer=e.getPointerId(0);getParent().requestDisallowInterceptTouchEvent(true);
            }
            if(pointer<0)return true;
            int i=e.findPointerIndex(pointer);
            if(i<0 || action==MotionEvent.ACTION_CANCEL){
                Bridge.wheel(app.doc,3,256,0,0);pointer=-1;
            }else if(action==MotionEvent.ACTION_DOWN || action==MotionEvent.ACTION_MOVE){
                if(Bridge.wheel(app.doc,action==MotionEvent.ACTION_DOWN?0:1,256,
                    e.getX(i)/getWidth(),e.getY(i)/getHeight()))app.inks().transparent=false;
            }else if((action==MotionEvent.ACTION_UP || action==MotionEvent.ACTION_POINTER_UP)
                    && e.getActionIndex()==i){
                Bridge.wheel(app.doc,2,256,0,0);pointer=-1;
            }
            if(pointer<0)getParent().requestDisallowInterceptTouchEvent(false);
            changed=true;
            update();return true;
        }
    }
}
