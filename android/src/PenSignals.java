package studio.irism.experimental;

import android.app.AlertDialog;
import android.content.SharedPreferences;
import android.util.Base64;
import android.view.*;
import android.widget.*;

/** Learn only explicit device signals sent to the armed target. Never register
 * a global listener, store sample coordinates, or consume a text field. */
final class PenSignals {
    private static final String KEY="pen.signals.v1";
    private final Studio app;
    private final SharedPreferences prefs;
    private final int[] state=new int[128];
    private final float[] amount=new float[1];
    PenSignals(Studio host,SharedPreferences preferences){
        app=host;prefs=preferences;
        String old=prefs.getString(KEY,"");
        if(!old.isEmpty()&&old.length()<=12000)try{
            Workspace.penDecode(state,Base64.decode(old,Base64.NO_WRAP));
        }catch(IllegalArgumentException invalid){java.util.Arrays.fill(state,0);}
    }
    private static int mods(int flags){
        return ((flags&(KeyEvent.META_CTRL_ON|KeyEvent.META_META_ON))!=0?1:0)
            |((flags&KeyEvent.META_SHIFT_ON)!=0?2:0)|((flags&KeyEvent.META_ALT_ON)!=0?4:0);
    }
    private static boolean allowed(int k){
        return k>0 && k<=65535 && !KeyEvent.isModifierKey(k) && k!=KeyEvent.KEYCODE_BACK
            && k!=KeyEvent.KEYCODE_HOME && k!=KeyEvent.KEYCODE_POWER && k!=KeyEvent.KEYCODE_VOLUME_UP
            && k!=KeyEvent.KEYCODE_VOLUME_DOWN && k!=KeyEvent.KEYCODE_ESCAPE;
    }
    private static int buttonCode(MotionEvent e){
        int mask=e.getButtonState()&(MotionEvent.BUTTON_STYLUS_PRIMARY|MotionEvent.BUTTON_STYLUS_SECONDARY|
            MotionEvent.BUTTON_SECONDARY|MotionEvent.BUTTON_TERTIARY|MotionEvent.BUTTON_BACK|MotionEvent.BUTTON_FORWARD);
        return Integer.lowestOneBit(mask);
    }
    private static boolean pen(int type){return type==MotionEvent.TOOL_TYPE_STYLUS||type==MotionEvent.TOOL_TYPE_ERASER;}
    private boolean invoke(int action,float value){
        if(!app.ready() || app.drafting.active())return false;
        switch(action){
            case 1:app.chooseWorkspaceTool(Board.PICK,"");break;
            case 2:app.handTool();break;
            case 3:app.eraserTool();break;
            case 4:app.command(2,0);break;
            case 5:app.command(3,0);break;
            case 6:break;
            case 7:app.workspacePanel();break;
            case 8:app.board.changeView((float)Math.exp(.15f*value),0,false);break;
            case 9:app.board.changeView(1,5*value,false);break;
            case 10:app.board.translate(app.dp(24)*value,0);break;
            case 11:app.board.translate(0,app.dp(24)*value);break;
            default:return false;
        }
        return true;
    }
    int button(MotionEvent e,int type){
        int code=buttonCode(e);
        if(code==0||type==MotionEvent.TOOL_TYPE_ERASER)return 0;
        int action=Workspace.penEvent(state,pen(type)?1:2,code,mods(e.getMetaState()),0,1,amount);
        if(action<=3)return Math.max(0,action);
        return invoke(action,amount[0])?4:0;
    }
    boolean scroll(MotionEvent e,CanvasTransform view){
        if(e.getActionMasked()!=MotionEvent.ACTION_SCROLL||!e.isFromSource(InputDevice.SOURCE_CLASS_POINTER))return false;
        float x=e.getAxisValue(MotionEvent.AXIS_HSCROLL),y=e.getAxisValue(MotionEvent.AXIS_VSCROLL);
        if(!Float.isFinite(x)||!Float.isFinite(y)||(x==0&&y==0))return false;
        boolean horizontal=x!=0;
        int flags=(horizontal&&y!=0?1:0)|(e.isFromSource(InputDevice.SOURCE_TOUCHPAD)?2:0);
        int action=Workspace.penEvent(state,horizontal?5:4,0,mods(e.getMetaState()),flags,horizontal?x:y,amount);
        if(action==8){
            view.scroll(e.getX(),e.getY(),0,amount[0]);return true;
        }
        return invoke(action,amount[0]);
    }
    boolean key(KeyEvent e){
        if(e.getAction()!=KeyEvent.ACTION_DOWN||!allowed(e.getKeyCode()))return false;
        int action=Workspace.penEvent(state,3,e.getKeyCode(),mods(e.getMetaState()),e.getRepeatCount()==0?0:4,1,amount);
        return invoke(action,amount[0]);
    }
    void show(){
        if(!app.ready())return;
        LinearLayout box=app.panel();Learn page=new Learn();page.attach(box);
        AlertDialog dialog=app.dialog(L10n.t("特殊鍵與觸控圈"),box)
            .setOnKeyListener((d,k,e)->page.key(e))
            .setPositiveButton(L10n.t("套用"),null).setNegativeButton(L10n.t("取消"),null).show();
        dialog.getButton(-1).setOnClickListener(v->{
            if(page.save())dialog.dismiss();else app.notice(L10n.t("無法儲存設定"));
        });
    }
    final class Learn {
        private final int[] trial=state.clone();
        private int kind,code,mask,action;
        private boolean armed;
        private final String[] inputs={"",L10n.t("手寫筆"),L10n.t("滑鼠"),L10n.t("鍵盤"),L10n.t("垂直滾輪"),L10n.t("水平滾輪")};
        private final String[] labels={L10n.t("跟隨驅動"),L10n.t("滴管"),L10n.t("平移"),L10n.t("橡皮擦"),L10n.t("復原"),L10n.t("重做"),
            L10n.t("忽略"),L10n.t("指令面板"),L10n.t("縮放"),L10n.t("旋轉"),L10n.t("水平平移"),L10n.t("垂直平移")};
        private Button pad,choose;
        private TextView read,speed;
        private SeekBar rate;
        private CheckBox reverse;
        boolean save(){
            byte[] encoded=Workspace.penEncode(trial);
            if(encoded==null)return false;
            prefs.edit().putString(KEY,Base64.encodeToString(encoded,Base64.NO_WRAP)).apply();
            System.arraycopy(trial,0,state,0,state.length);return true;
        }
        boolean key(KeyEvent e){
            if(!armed || e.getAction()!=KeyEvent.ACTION_DOWN || e.getRepeatCount()!=0 || !allowed(e.getKeyCode()))return false;
            capture(3,e.getKeyCode(),mods(e.getMetaState()));return true;
        }
        boolean motion(MotionEvent e){
            if(!armed)return false;
            int m=mods(e.getMetaState());
            if(e.getActionMasked()==MotionEvent.ACTION_SCROLL){
                float x=e.getAxisValue(MotionEvent.AXIS_HSCROLL),y=e.getAxisValue(MotionEvent.AXIS_VSCROLL);
                if((x==0)==(y==0))return false;
                capture(x!=0?5:4,0,m);return true;
            }
            int code=buttonCode(e);
            if(code==0)return false;
            capture(pen(e.getToolType(e.getActionIndex()))?1:2,code,m);return true;
        }
        void capture(int k,int c,int m){
            kind=k;code=c;mask=m;armed=false;
            String combo=((m&1)!=0?"Ctrl + ":"")+((m&2)!=0?"Shift + ":"")+((m&4)!=0?"Alt + ":"");
            String label=kind==3?KeyEvent.keyCodeToString(c).replace("KEYCODE_",""):kind<3?"0x"+Integer.toHexString(c).toUpperCase(java.util.Locale.ROOT):"";
            read.setText(inputs[k]+"   "+combo+label);
            pad.setText(L10n.t("點此後按鍵或轉動觸控圈"));
            action=Math.max(0,Workspace.penBind(trial,k,c,m,-1));refresh();
        }
        void refresh(){
            choose.setEnabled(kind!=0&&!armed);
            choose.setText(labels[action]+" ▾");
            boolean adjust=action>=8;
            for(View v:new View[]{speed,rate,reverse})v.setVisibility(adjust?View.VISIBLE:View.GONE);
            if(!adjust)return;
            int n=Workspace.penSpeed(trial,action,0);
            reverse.setChecked(n<0);rate.setProgress(Math.abs(n)-10);
            speed.setText(L10n.t("速度")+"   "+Math.abs(n)+"%");
        }
        void setRate(){
            if(action<8)return;
            int n=10+rate.getProgress();
            Workspace.penSpeed(trial,action,reverse.isChecked()?-n:n);
            speed.setText(L10n.t("速度")+"   "+n+"%");
        }
        void attach(LinearLayout box){
            pad=app.button(box,L10n.t("點此後按鍵或轉動觸控圈"),()->{
                armed=!armed;pad.setText(armed?L10n.t("偵測中")+"…":L10n.t("點此後按鍵或轉動觸控圈"));
                refresh();
            });
            pad.setLayoutParams(new LinearLayout.LayoutParams(-1,app.dp(84)));
            pad.setMaxLines(2);pad.setBackgroundColor(DeskStyle.SELECT);
            pad.setOnTouchListener((v,e)->motion(e));pad.setOnGenericMotionListener((v,e)->motion(e));
            LinearLayout manual=app.bar(box);
            for(int i=4;i<=5;i++){int k=i;app.button(manual,inputs[k],()->capture(k,0,0));}
            read=app.label(box,"");
            choose=app.button(box,"",()->new AlertDialog.Builder(app).setItems(labels,(d,i)->{
                if(Workspace.penBind(trial,kind,code,mask,i)<0){app.notice(L10n.t("無法儲存設定"));return;}
                action=i;refresh();
            }).show());
            speed=app.label(box,"");rate=new SeekBar(app);rate.setMax(390);
            rate.setContentDescription(L10n.t("速度"));
            rate.setOnSeekBarChangeListener(new Studio.Slider(){
                public void onProgressChanged(SeekBar bar,int n,boolean user){if(user)setRate();}
            });
            box.addView(rate,-1,app.dp(46));
            reverse=new CheckBox(app);reverse.setText(L10n.t("轉向相反"));reverse.setOnClickListener(v->setRate());
            box.addView(reverse);refresh();
        }
    }
}
