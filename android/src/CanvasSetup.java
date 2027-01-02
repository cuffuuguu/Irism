package studio.irism.experimental;

import android.app.AlertDialog;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.math.BigDecimal;
import java.math.RoundingMode;
import java.util.Locale;

/** Draft settings only. The open drawing is never resized or replaced by this dialog. */
final class CanvasSetup {
    interface Submit { boolean accept(Settings settings); }
    static final class Settings {
        final String w,h;
        final int unit,dpi,pages,color,layers,width,height,error;
        Settings(String w,String h,int unit,int dpi,int pages,int color,int layers){
            this.w=w;this.h=h;this.unit=unit;this.dpi=dpi;this.pages=pages;this.color=color;this.layers=layers;
            int[] px=new int[2];
            int trouble=Workspace.canvasCheck(w,h,unit,dpi,pages,px);
            if(trouble==0 && (layers<=0||pages>MemoryBudget.pages()||!MemoryBudget.fits(px[0],px[1],layers)))trouble=7;
            if(color<0||color>0xffffff)trouble=8;
            error=trouble;width=px[0];height=px[1];
        }
        long create(){return error==0?Workspace.canvasCreate(w,h,unit,dpi,pages,color,layers):0;}
    }
    private final Studio app;
    private final Submit submit;
    private final String[] names={L10n.t("自訂"),"2048 × 2048","1920 × 1080","1080 × 1920",
        "A3","A4","A5","A6","JIS B4","JIS B5","JIS B6","A5 "+L10n.t("正方形"),"B5 "+L10n.t("正方形"),L10n.t("明信片")};
    private static final String[] UNITS={"px","mm","cm","in"};
    private static final String[] DPI={"72","96","144","150","300","350","600","1200"};
    private EditText w,h,dpi,pages,layers,color;
    private Button presets,units,confirm;
    private TextView message;
    private Paper preview;
    private int unit,preset=1;
    private boolean changing;
    CanvasSetup(Studio host,Submit done){app=host;submit=done;}
    private int dp(int n){return app.dp(n);}
    private LinearLayout row(LinearLayout box){
        LinearLayout line=new LinearLayout(app);line.setGravity(Gravity.CENTER_VERTICAL);
        box.addView(line,-1,-2);return line;
    }
    private Button key(LinearLayout line,String label,Runnable run){
        Button b=new Button(app);b.setAllCaps(false);b.setText(label);b.setTextSize(13);
        b.setMinimumWidth(0);b.setMinWidth(0);b.setPadding(dp(5),0,dp(5),0);
        b.setOnClickListener(v->run.run());line.addView(b,new LinearLayout.LayoutParams(0,dp(48),1));return b;
    }
    private EditText input(LinearLayout row,String title,String value,boolean length){
        LinearLayout cell=app.panel();cell.setPadding(dp(3),0,dp(3),0);
        row.addView(cell,new LinearLayout.LayoutParams(0,-2,1));
        TextView label=app.label(cell,title);label.setTextSize(12);
        EditText text=new EditText(app);text.setContentDescription(title);text.setSingleLine();
        text.setInputType(InputType.TYPE_CLASS_NUMBER|(length?InputType.TYPE_NUMBER_FLAG_DECIMAL:0));
        text.setText(value);text.setSelectAllOnFocus(true);
        text.setFilters(new InputFilter[]{new InputFilter.LengthFilter(26)});cell.addView(text,-1,dp(46));
        text.addTextChangedListener(new TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void onTextChanged(CharSequence s,int start,int before,int count){}
            public void afterTextChanged(Editable s){
                if(changing||confirm==null)return;
                if(length)preset=0;
                refresh();
            }
        });return text;
    }
    private void options(String title,String[] list,int selected,Studio.Value pick){
        new AlertDialog.Builder(app).setTitle(title).setSingleChoiceItems(list,selected,(d,i)->{
            d.dismiss();pick.set(i);
        }).setNegativeButton(L10n.t("取消"),null).show();
    }
    void show(){
        LinearLayout box=app.panel(),line=row(box);
        presets=key(line,"",()->options(L10n.t("預設"),names,preset,this::applyPreset));
        presets.setLayoutParams(new LinearLayout.LayoutParams(0,dp(48),2));
        units=key(line,"px",()->options(L10n.t("單位"),UNITS,unit,this::convert));
        line=row(box);
        w=input(line,L10n.t("寬度"),"2048",true);
        Button swap=key(line,"⇄",()->{
            changing=true;String x=read(w);w.setText(read(h));h.setText(x);
            preset=0;changing=false;refresh();
        });
        swap.setContentDescription(L10n.t("交換寬高"));swap.setLayoutParams(new LinearLayout.LayoutParams(dp(42),dp(48)));
        h=input(line,L10n.t("高度"),"2048",true);
        line=row(box);
        dpi=input(line,L10n.t("解析度 (dpi)"),"300",false);
        Button list=key(line,"▾",()->options(L10n.t("解析度"),DPI,-1,i->dpi.setText(DPI[i])));
        list.setLayoutParams(new LinearLayout.LayoutParams(dp(28),dp(48)));list.setContentDescription(L10n.t("解析度"));
        pages=input(line,L10n.t("頁數"),"1",false);layers=input(line,L10n.t("圖層數"),"1",false);
        line=row(box);
        color=input(line,L10n.t("紙色"),"",false);
        color.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS|InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        color.setFilters(new InputFilter[]{new InputFilter.LengthFilter(7)});color.setText("#FFFFFF");
        int active=app.doc==0?0x25272b:Bridge.color(app.doc,1);
        for(int rgb:new int[]{0xffffff,0xf6eddb,0x888888,active}){
            String value=String.format(Locale.ROOT,"#%06X",rgb);
            Button b=key(line,"",()->color.setText(value));b.setContentDescription(value);
            LinearLayout.LayoutParams layout=new LinearLayout.LayoutParams(dp(30),dp(36));
            layout.leftMargin=dp(4);b.setLayoutParams(layout);Studio.swatch(b,rgb);
        }
        preview=new Paper();box.addView(preview,-1,dp(82));
        message=app.label(box,"");message.setGravity(Gravity.CENTER);
        AlertDialog dialog=app.dialog(L10n.t("新增畫布"),box)
            .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("建立"),null).show();
        confirm=dialog.getButton(-1);
        confirm.setOnClickListener(v->{
            Settings current=refresh();
            if(current.error==0 && submit.accept(current))dialog.dismiss();
        });
        refresh();
    }
    private static String read(EditText view){return view.getText().toString().trim().replace(',','.');}
    private static int number(EditText view){try{return Integer.parseInt(read(view));}catch(NumberFormatException bad){return 0;}}
    private static String format(double v){
        return BigDecimal.valueOf(v).setScale(9,RoundingMode.HALF_UP).stripTrailingZeros().toPlainString();
    }
    private void convert(int target){
        if(unit==target)return;
        double x=Workspace.canvasConvert(read(w),unit,target,number(dpi));
        double y=Workspace.canvasConvert(read(h),unit,target,number(dpi));
        if(!(x>0&&y>0&&Double.isFinite(x)&&Double.isFinite(y))){
            app.notice(L10n.t("請確認尺寸及設定"));return;
        }
        changing=true;unit=target;w.setText(format(x));h.setText(format(y));changing=false;refresh();
    }
    private void applyPreset(int i){
        preset=i;
        if(i!=0){
            changing=true;unit=Workspace.canvasPreset(i,2);
            w.setText(Integer.toString(Workspace.canvasPreset(i,0)));h.setText(Integer.toString(Workspace.canvasPreset(i,1)));
            int resolution=Workspace.canvasPreset(i,3);
            if(resolution!=0)dpi.setText(Integer.toString(resolution));
            changing=false;
        }
        refresh();
    }
    private Settings refresh(){
        String hex=read(color);
        if(hex.startsWith("#"))hex=hex.substring(1);
        int rgb=hex.matches("[a-fA-F0-9]{6}")?Integer.parseInt(hex,16):-1;
        Settings s=new Settings(read(w),read(h),unit,number(dpi),number(pages),rgb,number(layers));
        presets.setText(names[preset]+" ▾");units.setText(UNITS[unit]+" ▾");
        confirm.setEnabled(s.error==0);message.setTextColor(s.error==0?DeskStyle.ACTIVE:0xffffaa88);
        if(s.error==0)message.setText(s.width+" × "+s.height+" px   ·   "+s.dpi+" dpi");
        else if(s.error==7)message.setText(L10n.t("目前裝置無法建立此尺寸")+"\n"+
                L10n.t("每邊上限")+" "+MemoryBudget.side()+" px   ·   "+MemoryBudget.pixels()+" px²\n"+
                L10n.t("圖層數")+" ≤ "+MemoryBudget.layers()+"   ·   "+L10n.t("頁數")+" ≤ "+MemoryBudget.pages());
        else message.setText(s.error==8?L10n.t("紙色")+"   #RRGGBB":s.error==3?L10n.t("解析度")+" 1–9600 dpi":
                s.error==4?L10n.t("頁數")+" 1–"+MemoryBudget.pages():L10n.t("請確認尺寸及設定"));
        preview.settings=s;preview.invalidate();return s;
    }
    private final class Paper extends View {
        Settings settings;
        final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
        Paper(){super(app);setBackgroundColor(DeskStyle.FIELD);}
        protected void onDraw(Canvas c){
            Settings s=settings;if(s==null||s.error!=0)return;
            float scale=Math.min(getWidth()*.88f/s.width,getHeight()*.85f/s.height);
            float x=getWidth()/2f,y=getHeight()/2f,w=Math.max(.5f,s.width*scale/2),h=Math.max(.5f,s.height*scale/2);
            paint.setColor(0xff000000|s.color);c.drawRect(x-w,y-h,x+w,y+h,paint);
        }
    }
}
