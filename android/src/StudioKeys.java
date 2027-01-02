package studio.irism.experimental;

import android.app.AlertDialog;
import android.content.SharedPreferences;
import android.view.Gravity;
import android.view.KeyEvent;
import android.widget.*;
import java.util.LinkedHashMap;
import java.util.Map;

// One list drives dispatch and editing. Bindings use stable language-neutral ids.
final class StudioKeys {
    static final int CTRL=1<<16, SHIFT=1<<17, ALT=1<<18;
    private final Studio app;
    private final SharedPreferences prefs;
    private final Map<String,Binding> entries=new LinkedHashMap<>();

    private static final class Binding {
        final String id,title;
        final int original;
        final boolean repeat;
        final Runnable run;
        int choice;
        Binding(String id,String title,int original,boolean repeat,Runnable run){
            this.id=id;this.title=title;this.original=original;this.repeat=repeat;this.run=run;
        }
        String pref(){return "hotkey."+id;}
    }
    StudioKeys(Studio app,SharedPreferences prefs){this.app=app;this.prefs=prefs;}
    void add(String id,String title,int key,Runnable run){add(id,title,key,false,run);}
    void add(String id,String title,int key,boolean repeat,Runnable run){
        Binding b=new Binding(id,title,key,repeat,run);
        b.choice=prefs.getInt(b.pref(),key);
        // An upgrade may introduce a new default on a chord the artist
        // already assigned. Honour that saved binding regardless of order.
        Binding other=lookup(b.choice);
        if(other!=null){
            if(prefs.contains(b.pref()) && !prefs.contains(other.pref()))other.choice=0;
            else b.choice=0;
        }
        if(entries.put(id,b)!=null)throw new IllegalStateException(id);
    }
    private static int chord(KeyEvent e){
        int k=e.getKeyCode();
        if(k==KeyEvent.KEYCODE_PLUS || k==KeyEvent.KEYCODE_NUMPAD_ADD)k=KeyEvent.KEYCODE_EQUALS;
        if(k==KeyEvent.KEYCODE_NUMPAD_SUBTRACT)k=KeyEvent.KEYCODE_MINUS;
        if(k!=KeyEvent.KEYCODE_EQUALS && e.isShiftPressed())k|=SHIFT;
        if(e.isCtrlPressed() || e.isMetaPressed())k|=CTRL;
        if(e.isAltPressed())k|=ALT;
        return k;
    }
    private static String text(int combination){
        if(combination==0)return L10n.t("未設定");
        int key=combination&65535;
        String name=KeyEvent.keyCodeToString(key).replace("KEYCODE_","");
        if(key==KeyEvent.KEYCODE_EQUALS)name="+";
        if(key==KeyEvent.KEYCODE_MINUS)name="−";
        if(key==KeyEvent.KEYCODE_LEFT_BRACKET)name="[";
        if(key==KeyEvent.KEYCODE_RIGHT_BRACKET)name="]";
        return ((combination&CTRL)!=0?"Ctrl + ":"")+((combination&SHIFT)!=0?"Shift + ":"")
                +((combination&ALT)!=0?"Alt + ":"")+name;
    }
    private Binding lookup(int value){
        if(value!=0)for(Binding b:entries.values())if(b.choice==value)return b;
        return null;
    }
    boolean dispatch(KeyEvent event){
        Binding b=lookup(chord(event));
        if(b==null)return false;
        if(event.getRepeatCount()==0 || b.repeat)b.run.run();
        return true;
    }

    private static boolean allowed(int k){
        return k>=KeyEvent.KEYCODE_A && k<=KeyEvent.KEYCODE_Z ||
            k>=KeyEvent.KEYCODE_0 && k<=KeyEvent.KEYCODE_9 ||
            k>=KeyEvent.KEYCODE_F1 && k<=KeyEvent.KEYCODE_F12 ||
            k>=KeyEvent.KEYCODE_NUMPAD_0 && k<=KeyEvent.KEYCODE_NUMPAD_RIGHT_PAREN ||
            k>=KeyEvent.KEYCODE_GRAVE && k<=KeyEvent.KEYCODE_SLASH ||
            k==KeyEvent.KEYCODE_PLUS || k==KeyEvent.KEYCODE_TAB ||
            k==KeyEvent.KEYCODE_COMMA || k==KeyEvent.KEYCODE_PERIOD;
    }
    private void edit(Binding b,Runnable update){
        LinearLayout box=app.panel();
        app.label(box,L10n.t("請按下新快捷鍵"));
        TextView preview=app.label(box,text(b.choice));
        preview.setTextColor(Studio.MINT);
        int[] next={b.choice};
        AlertDialog d=new AlertDialog.Builder(app).setTitle(b.title).setView(box)
            .setPositiveButton(L10n.t("套用"),null)
            .setNegativeButton(L10n.t("取消"),null).setNeutralButton(L10n.t("清除"),null).create();
        d.setOnKeyListener((dialog,key,event)->{
            if(key==KeyEvent.KEYCODE_ESCAPE || key==KeyEvent.KEYCODE_BACK)return false;
            if(KeyEvent.isModifierKey(key))return true;
            if(!allowed(key))return false;
            if(event.getAction()==KeyEvent.ACTION_DOWN && event.getRepeatCount()==0){
                int value=chord(event);
                Binding conflict=lookup(value);
                boolean free=conflict==null || conflict==b;
                preview.setText(text(value)+(free?"":"\n"+L10n.t("已指派給")+" "+conflict.title));
                d.getButton(-1).setEnabled(free);next[0]=value;
            }
            return true;
        });
        d.show();
        d.getButton(-1).setOnClickListener(v->{
            b.choice=next[0];prefs.edit().putInt(b.pref(),b.choice).apply();update.run();d.dismiss();
        });
        d.getButton(-3).setOnClickListener(v->{next[0]=0;preview.setText(text(0));d.getButton(-1).setEnabled(true);});
    }

    String quickIds(){
        return prefs.getString("quick.ids","undo,redo,layer,comps,glazeLayer,actions,second,ref,mid,near,mix,mirror,fit");
    }
    void quick(){
        if(!app.ready())return;
        java.util.ArrayList<Binding> chosen=new java.util.ArrayList<>();
        for(String id:quickIds().split(",")){
            Binding b=entries.get(id);if(b!=null&&!chosen.contains(b))chosen.add(b);
        }
        String[] titles=new String[chosen.size()];
        for(int i=0;i<titles.length;i++)titles[i]=chosen.get(i).title;
        new AlertDialog.Builder(app).setTitle(L10n.t("快速存取")).setItems(titles,(d,k)->{
            if(app.ready())chosen.get(k).run.run();
        }).setNeutralButton(L10n.t("編輯快速存取…"),(d,n)->editQuick(chosen))
            .setNegativeButton(L10n.t("取消"),null).show();
    }
    private void editQuick(java.util.ArrayList<Binding> chosen){
        Binding[] list=entries.values().toArray(new Binding[0]);
        String[] titles=new String[list.length];boolean[] checks=new boolean[list.length];
        for(int i=0;i<list.length;i++){
            titles[i]=list[i].title;checks[i]=chosen.contains(list[i]);
        }
        new AlertDialog.Builder(app).setTitle(L10n.t("快速存取")).setMultiChoiceItems(titles,checks,(d,k,on)->{
            if(on)chosen.add(list[k]);else chosen.remove(list[k]);
        }).setPositiveButton(L10n.t("儲存"),(d,n)->{
            java.util.ArrayList<String> ids=new java.util.ArrayList<>();
            for(Binding b:chosen)ids.add(b.id);
            prefs.edit().putString("quick.ids",android.text.TextUtils.join(",",ids)).apply();quick();
        }).setNegativeButton(L10n.t("取消"),null).show();
    }
    void show(){
        LinearLayout box=app.panel();
        app.label(box,L10n.t("空白鍵拖曳平移　Alt 暫時滴管"));
        app.label(box,L10n.t("選取時按住 Shift 加選、Alt 減選、兩鍵交集"));
        for(Binding b:entries.values()){
            Button row=app.button(box,"",()->{});
            row.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
            row.getLayoutParams().width=-1;
            row.setAutoSizeTextTypeUniformWithConfiguration(10,14,1,android.util.TypedValue.COMPLEX_UNIT_SP);
            row.setEllipsize(android.text.TextUtils.TruncateAt.END);
            Runnable update=()->row.setText(b.title+"    ·    "+text(b.choice));
            update.run();row.setOnClickListener(v->edit(b,update));
        }
        app.dialog(L10n.t("快捷鍵"),box).setPositiveButton(L10n.t("完成"),null)
            .setNeutralButton(L10n.t("重設"),(d,n)->new AlertDialog.Builder(app)
            .setMessage(L10n.t("重設全部快捷鍵？")).setNegativeButton(L10n.t("取消"),null)
            .setPositiveButton(L10n.t("重設"),(q,k)->{
                SharedPreferences.Editor e=prefs.edit();
                for(Binding b:entries.values()){b.choice=b.original;e.remove(b.pref());}
                e.apply();show();
            }).show()).show();
    }
}
