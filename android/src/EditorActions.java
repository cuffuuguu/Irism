package studio.irism.experimental;

import android.app.AlertDialog;
import android.graphics.Typeface;
import android.text.*;
import android.util.TypedValue;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import android.widget.*;
import java.util.*;
import org.json.*;

/** Native, searchable access to the shared editor catalog. Only stable action IDs are persisted. */
final class EditorActions {
    static final class Entry {
        final JSONObject row;
        final String group,key,label,kind,groupId,match;
        final int op;
        Entry(JSONObject group,JSONObject spec) throws JSONException{
            this.group=group.getString("title");groupId=group.getString("id");
            row=spec;op=row.getInt("op");label=row.getString("title");kind=row.getString("kind");
            key=row.getString("key");match=(this.group+" "+label).toLowerCase(Locale.ROOT);
        }
    }
    final List<Entry> actions;
    final Studio app;
    EditorActions(Studio studio) {
        app=studio;
        ArrayList<Entry> all=new ArrayList<>();
        try{
            JSONArray groups=new JSONObject(Workspace.workflow()).getJSONArray("actions");
            for(int i=0;i<groups.length();i++){
                JSONObject g=groups.getJSONObject(i);
                JSONArray rows=g.getJSONArray("items");
                for(int j=0;j<rows.length();j++)all.add(new Entry(g,rows.getJSONObject(j)));
            }
        }catch(JSONException|IllegalStateException ex){all.clear();}
        actions=Collections.unmodifiableList(all);
    }
    void shortcuts(StudioKeys bindings){
        for(Entry item:actions){
            // Existing bindings keep their stable names and take precedence.
            boolean gesture="tool".equals(item.kind);
            if(gesture && item.op<8 || !gesture && (item.op<23||item.op==230||item.op==232||item.op==233))continue;
            String title=item.group+"  /  "+item.label;
            bindings.add("edit."+item.key,title,0,()->run(item));
        }
    }
    private boolean active(long session){return app.ready() && app.doc==session;}
    private boolean apply(long session,Entry e,int value,String text){
        if(!active(session))return false;
        int op=e.op;
        if("tool".equals(e.kind)){
            if((op>=12&&op<=15&&Workspace.info(session,260)==0)
                    ||(op==27||op==28)&&Workspace.info(session,380)==0
                    ||op==29&&Workspace.info(session,472)==0){
                app.notice(L10n.t("目前無法執行此操作"));return false;
            }
            app.chooseWorkspaceTool(op,e.label);return true;
        }
        if(e.row.optBoolean("negative"))value=-value;
        if("ink".equals(e.kind))value=Bridge.color(session,1);
        boolean ok=Workspace.command(session,op,value,text);
        if(!ok){app.notice(L10n.t("目前無法執行此操作"));return false;}
        if(op==260)app.chooseWorkspaceTool(0,L10n.t("畫筆"));
        if(op==380)app.chooseWorkspaceTool(5,L10n.t("填色"));
        app.refreshWorkspace();return true;
    }
    private LinearLayout form(){LinearLayout panel=app.panel();panel.setPadding(app.dp(18),app.dp(10),app.dp(18),app.dp(10));return panel;}
    private EditText entry(String text,boolean numeric){
        EditText v=new EditText(app);
        v.setSingleLine();v.setSelectAllOnFocus(true);
        if(numeric)v.setInputType(InputType.TYPE_CLASS_NUMBER|InputType.TYPE_NUMBER_FLAG_SIGNED);
        v.setFilters(new InputFilter[]{new InputFilter.LengthFilter(numeric?8:160)});
        v.setText(text);return v;
    }
    void run(Entry e) {
        if(!app.ready())return;
        long session=app.doc;
        int op=e.op,current=Workspace.info(session,op);
        if((op==241||op==242||op==247) && Workspace.info(session,241)>=MemoryBudget.pages()){
            app.notice(L10n.t("頁數已達目前裝置的上限"));return;
        }
        AlertDialog.Builder panel=new AlertDialog.Builder(app).setTitle(e.label).setNegativeButton(L10n.t("取消"),null);
        switch(e.kind){
            case "profile":app.pickProfile(op==1655);return;
            case "confirm":
                panel.setMessage(Workspace.layerName(session,Bridge.info(session,3)))
                     .setPositiveButton(e.label,(d,n)->apply(session,e,0,"")).show();return;
            case "text":{
                EditText name=entry(op==200?Workspace.layerName(session,Bridge.info(session,3)):
                        op==201?L10n.t("資料夾"):"",false);
                LinearLayout form=form();form.addView(name,-1,-2);
                AlertDialog dialog=panel.setView(form).setPositiveButton(L10n.t("套用"),null).show();
                dialog.getButton(-1).setOnClickListener(v->{
                    String text=name.getText().toString().trim();
                    if(text.isEmpty()){name.setError(e.label);return;}
                    if(apply(session,e,0,text))dialog.dismiss();
                });
                return;
            }
            case "page":
            case "target":
            case "choice":{
                boolean page=e.kind.equals("page"),layer=e.kind.equals("target");
                JSONArray items=e.row.optJSONArray("options");
                int n=page?Workspace.info(session,241):layer?Bridge.info(session,2):items==null?0:items.length();
                if(n<=0)return;
                String[] names=new String[n];
                for(int i=0;i<n;i++){
                    names[i]=page?L10n.t("頁面")+" "+(i+1):layer?(i+1)+"  "+Workspace.layerName(session,i):items.optString(i);
                }
                int selected=page?Workspace.info(session,240):layer?-1:op==264?-1:current;
                panel.setSingleChoiceItems(names,selected,(d,i)->{
                    if(page&&i==selected || apply(session,e,i,""))d.dismiss();
                }).show();return;
            }
            case "range":{
                int lo=e.row.optInt("min"),hi=e.row.optInt("max"),initial=Math.max(lo,Math.min(hi,e.row.optInt("initial",current)));
                LinearLayout layout=form();
                EditText number=entry(String.valueOf(initial),true);
                SeekBar bar=new SeekBar(app);bar.setMax(hi-lo);bar.setProgress(initial-lo);
                bar.setContentDescription(e.label);
                bar.setOnSeekBarChangeListener(new Studio.Slider(){
                    public void onProgressChanged(SeekBar view,int n,boolean user){if(user)number.setText(String.valueOf(n+lo));}
                });
                number.addTextChangedListener(new TextWatcher(){
                    public void afterTextChanged(Editable value){
                        try{int v=Integer.parseInt(value.toString());if(v>=lo&&v<=hi)bar.setProgress(v-lo);}
                        catch(NumberFormatException ignored){}
                    }
                    public void beforeTextChanged(CharSequence t,int start,int before,int count){}
                    public void onTextChanged(CharSequence t,int start,int before,int count){}
                });
                layout.addView(number,-1,-2);layout.addView(bar,-1,app.dp(44));
                AlertDialog dialog=panel.setView(layout).setPositiveButton(L10n.t("套用"),null).show();
                dialog.getButton(-1).setOnClickListener(v->{
                    try{
                        int n=Integer.parseInt(number.getText().toString().trim());
                        if(n>=lo&&n<=hi){if(apply(session,e,n,""))dialog.dismiss();return;}
                    }catch(NumberFormatException ignored){}
                    number.setError(lo+" – "+hi);
                });return;
            }
            case "color":{
                LinearLayout view=form();
                EditText color=entry(String.format(Locale.ROOT,"#%06X",current&0xffffff),false);
                view.addView(color,-1,-2);
                AlertDialog dialog=panel.setView(view).setPositiveButton(L10n.t("套用"),null).show();
                dialog.getButton(-1).setOnClickListener(v->{
                    String value=color.getText().toString().trim();
                    if(!value.matches("#?[0-9a-fA-F]{6}")){color.setError("#RRGGBB");return;}
                    if(apply(session,e,Integer.parseInt(value.replace("#",""),16),""))dialog.dismiss();
                });return;
            }
            default:apply(session,e,0,"");
        }
    }
    void open(String groupId) {
        if(!app.ready()||actions.isEmpty())return;
        long session=app.doc;
        List<Entry> shown=new ArrayList<>();
        LinkedHashMap<String,String> groups=new LinkedHashMap<>();
        groups.put("",L10n.t("全部"));
        for(Entry row:actions)groups.put(row.groupId,row.group);
        List<String> keys=new ArrayList<>(groups.keySet());
        LinearLayout panel=app.panel();
        panel.setBackgroundColor(DeskStyle.PANEL);
        LinearLayout header=new LinearLayout(app);
        header.setGravity(Gravity.CENTER_VERTICAL);panel.addView(header,-1,-2);
        EditText query=entry("",false);query.setHint(L10n.t("搜尋指令"));
        query.setImeOptions(EditorInfo.IME_ACTION_SEARCH);query.setTextSize(15);
        header.addView(query,new LinearLayout.LayoutParams(0,app.dp(50),1));
        Spinner list=new Spinner(app);
        list.setAdapter(new ArrayAdapter<String>(app,android.R.layout.simple_spinner_dropdown_item,new ArrayList<>(groups.values())));
        header.addView(list,app.dp(144),app.dp(48));list.setSelection(Math.max(0,keys.indexOf(groupId)));
        ListView items=new ListView(app);
        ArrayAdapter<Entry> adapter=new ArrayAdapter<Entry>(app,android.R.layout.simple_list_item_1,shown){
            @Override public View getView(int i,View recycled,ViewGroup parent){
                TextView line=(TextView)super.getView(i,recycled,parent);
                Entry entry=getItem(i);
                line.setText(entry.group+"   /   "+entry.label);
                line.setTextSize(TypedValue.COMPLEX_UNIT_SP,15);line.setTextColor(DeskStyle.INK);
                line.setTypeface(Typeface.DEFAULT);line.setMinHeight(app.dp(48));
                line.setSingleLine(true);line.setEllipsize(TextUtils.TruncateAt.END);
                line.setBackgroundColor(i%2==0?DeskStyle.PANEL:DeskStyle.TOOLBAR);
                return line;
            }
        };
        items.setAdapter(adapter);
        panel.addView(items,new LinearLayout.LayoutParams(-1,0,1));
        Runnable refresh=()->{
            String text=query.getText().toString().trim().toLowerCase(Locale.ROOT);
            String group=keys.get(Math.max(0,list.getSelectedItemPosition()));
            shown.clear();for(Entry e:actions)if((group.isEmpty() || e.groupId.equals(group)) && e.match.contains(text))shown.add(e);
            adapter.notifyDataSetChanged();items.setSelection(0);
        };
        query.addTextChangedListener(new TextWatcher(){
            public void beforeTextChanged(CharSequence t,int i,int a,int b){}
            public void onTextChanged(CharSequence t,int i,int a,int b){}
            public void afterTextChanged(Editable s){refresh.run();}
        });
        list.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener(){
            public void onNothingSelected(AdapterView<?> parent){}
            public void onItemSelected(AdapterView<?> parent,View v,int i,long id){refresh.run();}
        });
        refresh.run();
        AlertDialog dialog=new AlertDialog.Builder(app).setView(panel).setNegativeButton(L10n.t("取消"),null).show();
        Window win=dialog.getWindow();
        if(win!=null){
            win.clearFlags(WindowManager.LayoutParams.FLAG_ALT_FOCUSABLE_IM);
            win.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE|WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
            win.setLayout(Math.min(app.dp(625),(int)(app.getResources().getDisplayMetrics().widthPixels*.98)),
                    Math.min(app.dp(650),(int)(app.getResources().getDisplayMetrics().heightPixels*.92)));
        }
        items.setOnItemClickListener((parent,view,i,id)->{
            if(!active(session)||i>=shown.size())return;Entry e=shown.get(i);
            dialog.dismiss();run(e);
        });
        query.setOnEditorActionListener((v,a,e)->{
            if(!shown.isEmpty() && active(session)){dialog.dismiss();run(shown.get(0));}
            return true;
        });
    }
}
