package studio.irism.experimental;

import android.app.*;
import android.content.*;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.os.*;
import android.util.SparseBooleanArray;
import android.view.*;
import android.widget.*;

// The live Rust session and all command dispatch belong to the UI thread.
public final class Studio extends Activity {
    static final int MINT=DeskStyle.ACTIVE, TEXT=DeskStyle.INK, BAR=DeskStyle.FIELD, DIM=DeskStyle.DIM;
    private final String[] CURVES={L10n.t("線性"),L10n.t("輕柔"),L10n.t("用力"),L10n.t("固定")};
    private final String[] INKS={L10n.t("墨筆"),L10n.t("鉛筆"),L10n.t("G 筆"),L10n.t("圓筆"),L10n.t("粗糙沾水筆"),L10n.t("2B 鉛筆"),L10n.t("自動鉛筆"),
            L10n.t("代針筆"),L10n.t("柔邊噴槍"),L10n.t("濕潤水彩"),L10n.t("乾筆不透明水彩"),L10n.t("厚塗平筆"),L10n.t("圓頭筆"),L10n.t("榛形筆"),L10n.t("鬃毛筆"),
            L10n.t("透明水彩"),L10n.t("暈染水彩"),L10n.t("顆粒水彩")};
    private final String[] SELECT={L10n.t("矩形"),L10n.t("橢圓"),L10n.t("套索"),L10n.t("魔術棒")};
    private final String[] COMBINE={L10n.t("重選"),L10n.t("加選"),L10n.t("減選"),L10n.t("交集")};
    long doc;
    boolean loading=true,penOnly;
    int tip,tool,curve,size=12,opacity=255;
    private int ink,inkSize=12,eraserSize=28;
    private StudioFiles files;
    private StudioKeys keys;
    private StudioPens library;
    private EditorActions editorActions;
    private SharedPreferences prefs;
    PenGuide guide;
    Artist artist;
    private boolean firstRun;
    DraftDesk drafting;
    private LinearLayout brushDock;
    private View cleanupStrip;
    private Button cleanBrush,cleanWidth,cleanStrength,cleanInk;
    Board board;
    private Button pen,glaze,paletteGlaze,eraser,undo,redo,layer,eye,color,select,move,fill,pick,hand;
    private Button advanced, layoutMenu,activeBrush,blendButton;
    private String[] blends;
    private LinearLayout layerStack;
    private TextView activeLayer;
    private SeekBar layerOpacity;
    private boolean rail, focusMode, compact,desktop;
    private Palette ring;
    private android.graphics.drawable.BitmapDrawable checker;
    Palette.Inks inks(){return files.inks();}
    private NavigatorView navigator;
    private LinearLayout paintControls,contextControls;
    private ScrollView propertyScroll;
    private ScrollView paintScroll;
    private int inspected=-100;
    private Button[] chips,roles,choices;
    private SeekBar opacityBar,flowBar,smoothBar;
    private int layoutMode;
    private String extraLabel="";
    private final SparseBooleanArray held=new SparseBooleanArray();
    boolean space,alt,shift,twist;
    int barrel,barrel2;
    private final String[] LAYOUTS={L10n.t("自動"),L10n.t("下方"),L10n.t("左側"),L10n.t("右側")};
    final String[] BARRELS={L10n.t("跟隨驅動"),L10n.t("滴管"),L10n.t("平移"),L10n.t("橡皮擦")};
    private static final int[] QUICK_PENS={13,10,11,17};
    private TextView status,pressure;
    private SeekBar width;
    private int zoom,level;

    int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    boolean alive(){return !isDestroyed() && !isFinishing();}
    void changeLanguage(Runnable change){ if(ready())files.afterSave(change); }
    void notice(String s){if(alive())Toast.makeText(this,s,Toast.LENGTH_SHORT).show();}
    boolean ready(){return alive() && !loading && doc!=0 && board!=null && !board.busy();}
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        MemoryBudget.initialize(this);
        prefs=getSharedPreferences("hand",MODE_PRIVATE);
        firstRun=prefs.getAll().isEmpty()&&!getSharedPreferences("drawing",MODE_PRIVATE).contains("latest");
        guide=new PenGuide(this,prefs);
        panels=new PanelLayout();
        drafting=new DraftDesk(this,prefs);
        layoutMode=setting("layout",LAYOUTS.length);
        barrel=setting("barrel",BARRELS.length);barrel2=setting("barrel2",BARRELS.length);
        twist=prefs.getBoolean("twist",false);
        penOnly=prefs.getBoolean("penOnly",false);
        curve=prefs.getInt("curve",0);if(curve<0||curve>=CURVES.length)curve=0;
        TextView splash=new TextView(this);
        splash.setText("Irism   /   Android Lab");
        splash.setBackgroundColor(BAR);splash.setTextColor(MINT);
        splash.setGravity(Gravity.CENTER);setContentView(splash);
        files=new StudioFiles(this);
        artist=new Artist(this,files);
        library=new StudioPens(this);
        editorActions=new EditorActions(this);
        configureKeys();
        files.start();
    }
    private final class PanelLayout {
        final String[] panels={"tools","commands","tabs","Brush","Properties","Sizes",
            "Navigator","Swatches","Wheel","Layers"};
        final String[] titles={L10n.t("工具列"),L10n.t("命令列"),L10n.t("文件分頁"),
            L10n.t("輔助工具"),L10n.t("工具屬性"),L10n.t("筆刷尺寸"),
            L10n.t("導航器"),L10n.t("色板"),L10n.t("色環"),L10n.t("圖層")};
        final boolean[] defaults=new boolean[panels.length],shown=new boolean[panels.length];
        final int[] columns={174,178,215,210};
        PanelLayout(){
            java.util.Arrays.fill(defaults,true);
            try{
                org.json.JSONObject data=new org.json.JSONObject(Workspace.workflow());
                if(data.getInt("version")!=1)throw new org.json.JSONException("version");
                for(int i=0;i<3;i++)defaults[i]=data.optBoolean(panels[i],true);
                org.json.JSONArray defs=data.getJSONArray("panes");
                for(int p=0;p<defs.length();p++){
                    org.json.JSONObject pane=defs.getJSONObject(p);
                    for(int j=3;j<panels.length;j++)if(panels[j].equals(pane.getString("key"))){
                        defaults[j]=pane.optBoolean("visible",true);
                        titles[j]=pane.optString("title",titles[j]);
                    }
                }
                org.json.JSONArray widths=data.optJSONArray("columns");
                if(widths!=null)for(int i=0;i<columns.length;i++)
                    columns[i]=Math.min(256,Math.max(126,widths.optInt(i,columns[i])));
            }catch(org.json.JSONException|IllegalArgumentException|IllegalStateException e){
                java.util.Arrays.fill(defaults,true);
            }
            for(int i=0;i<shown.length;i++)shown[i]=prefs.getBoolean("pane."+panels[i],defaults[i]);
        }
        boolean visible(String key){
            for(int i=0;i<panels.length;i++)if(panels[i].equals(key))return shown[i];
            return false;
        }
        void save(boolean[] enabled){
            SharedPreferences.Editor editor=prefs.edit().putInt("layout",layoutMode);
            for(int i=0;i<shown.length;i++){
                shown[i]=enabled[i];
                editor.putBoolean("pane."+panels[i],shown[i]);
            }
            editor.apply();
        }
    }
    private PanelLayout panels;
    void resumeInk(){draw(ink);}
    void eraserTool(){draw(2);}
    void handTool(){mode(Board.PAN);}
    void openFigure(){if(ready())drafting.begin(Workspace.info(doc,1661)!=0);}
    private void applyWorkspace(int layout,boolean[] visible){
        if(!ready())return;
        layoutMode=layout;
        panels.save(visible);
        workspace();
    }
    // A view snapshot records document coordinates at the centre, not device
    // pixels. Restoring after layout also works across density and orientation.
    float[] saveView(){
        if(board==null || board.getWidth()==0 || board.getHeight()==0)return null;
        CanvasTransform v=board.workspaceView();
        float x=board.getWidth()/2f,y=board.getHeight()/2f;
        float fit=.96f*Math.min(board.getWidth()/(float)v.width,board.getHeight()/(float)v.height);
        return new float[]{v.toX(x,y),v.toY(x,y),v.scale/fit,v.angle,v.flipped?1:0};
    }
    void restoreView(float[] saved){
        if(board==null || saved==null || saved.length!=5 || saved[2]<=0)return;
        for(float value:saved)if(!Float.isFinite(value))return;
        Board target=board;
        Runnable restore=()->{
            if(!alive() || target!=board || board.busy() || board.getWidth()==0 || board.getHeight()==0)return;
            CanvasTransform v=board.workspaceView();
            v.center();
            v.change(saved[2],saved[3],saved[4]!=0);
            NavigatorView.focus(board,saved[0],saved[1]);
        };
        if(target.isLaidOut()){restore.run();return;}
        target.addOnLayoutChangeListener(new View.OnLayoutChangeListener(){
            public void onLayoutChange(View v,int l,int t,int r,int b,int ol,int ot,int or,int ob){
                if(r<=l || b<=t)return;
                v.removeOnLayoutChangeListener(this);restore.run();
            }
        });
    }

    private Button documentTitle,previousDocument,nextDocument;
    private LinearLayout docBar;
    private HorizontalScrollView tabScroll;
    private LinearLayout documentTabs;
    private int lastActive=-1;
    private void renderTabs(int count){
        if(documentTabs==null)return;
        int current=files.currentIndex();
        if(documentTabs.getChildCount()!=count){
            documentTabs.removeAllViews();lastActive=-1;
            for(int i=0;i<count;i++){
                final int index=i;
                Button tab=stripButton(documentTabs,"",desktop?30:36,()->{
                    if(index==files.currentIndex())files.documents();
                    else files.selectDocument(index);
                });
                tab.setOnLongClickListener(v->{if(ready())files.documents();return true;});
                tab.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
                tab.setLayoutParams(new LinearLayout.LayoutParams(dp(desktop?148:124),-1));
                tab.setPadding(dp(8),0,dp(6),0);
            }
        }
        for(int i=0;i<count;i++){
            Button tab=(Button)documentTabs.getChildAt(i);
            String name=files.title(i);
            if(name==null || name.isEmpty())name=L10n.t("未命名");
            String text=(files.dirty(i)?"●  ":"")+name;
            if(!text.contentEquals(tab.getText()))tab.setText(text);
            tab.setSelected(i==current);
            tab.setTextColor(i==current?TEXT:DIM);
            tab.setBackgroundColor(i==current?DeskStyle.SELECT:0xff26282c);
            tab.setContentDescription(L10n.t("切換文件")+" "+(i+1)+"　"+text);
        }
        if(current==lastActive || current<0 || current>=count)return;
        lastActive=current;
        Button tab=(Button)documentTabs.getChildAt(current);
        tab.post(()->{
            if(tabScroll==null || tab.getParent()!=documentTabs || current!=lastActive)return;
            if(tab.getLeft()<tabScroll.getScrollX() || tab.getRight()>tabScroll.getScrollX()+tabScroll.getWidth())
                tabScroll.scrollTo(Math.max(0,tab.getLeft()-(tabScroll.getWidth()-tab.getWidth())/2),0);
        });
    }
    void refreshDocumentBar(){
        if(doc==0 || docBar==null || !alive())return;
        int count=files.documentCount();
        if(documentTabs!=null){
            tabScroll.setVisibility(count>1?View.VISIBLE:View.GONE);
            documentTitle.setVisibility(count>1?View.GONE:View.VISIBLE);
            if(count>1)renderTabs(count);
        }
        String current=files.title();
        if(current==null || current.isEmpty())current=L10n.t("未命名");
        String name=(files.dirty()?"●  ":"")+current;
        documentTitle.setText(name+"  ▾");
        documentTitle.setContentDescription(L10n.t("切換文件")+"  "+name);
        int show=count>1 && compact?View.VISIBLE:View.GONE;
        previousDocument.setVisibility(show);
        nextDocument.setVisibility(show);
    }
    private Button stripButton(LinearLayout row,String text,int height,Runnable action){
        Button b=dockButton(row,text,action,height);
        b.setSingleLine(true);
        b.setHorizontallyScrolling(false);
        b.setEllipsize(android.text.TextUtils.TruncateAt.END);
        b.setAutoSizeTextTypeUniformWithConfiguration(10,12,1,android.util.TypedValue.COMPLEX_UNIT_SP);
        return b;
    }
    private void documentBar(LinearLayout parent){
        if(!panels.visible("tabs") || focusMode)return;
        int height=desktop?30:36;
        docBar=strip(parent,height);
        docBar.setBackgroundColor(0xff26282c);
        previousDocument=stripButton(docBar,"‹",height,()->files.cycle(-1));
        previousDocument.setLayoutParams(new LinearLayout.LayoutParams(dp(36),-1));
        previousDocument.setContentDescription(L10n.t("上一份文件"));
        documentTitle=stripButton(docBar,"",height,files::documents);
        documentTitle.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
        documentTitle.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
        documentTitle.setBackgroundColor(0xff39454b);
        documentTitle.setTextColor(0xffd8f1f4);
        if(!compact){
            tabScroll=new HorizontalScrollView(this);tabScroll.setHorizontalScrollBarEnabled(false);
            documentTabs=new LinearLayout(this);
            tabScroll.addView(documentTabs,-2,-1);
            docBar.addView(tabScroll,new LinearLayout.LayoutParams(0,-1,1));
        }
        nextDocument=stripButton(docBar,"›",height,()->files.cycle(1));
        nextDocument.setLayoutParams(new LinearLayout.LayoutParams(dp(36),-1));
        nextDocument.setContentDescription(L10n.t("下一份文件"));
        refreshDocumentBar();
    }
    private int setting(String key,int count){
        int value=prefs.getInt(key,0);
        return value<0||value>=count?0:value;
    }
    void chooseWorkspaceTool(int id,String label){
        if(!ready())return;
        if(id==0){draw(ink);return;}
        if(id>=1 && id<=7){mode(id);return;}
        if(id<8 || id==26 || id>30)return;
        if(id==Board.CLEAN){
            if(Workspace.info(doc,393)==0){
                notice(L10n.t("請選擇可編輯的線稿圖層"));return;
            }
            label=L10n.t("智慧清稿");
        }
        extraLabel=label==null || label.isEmpty()?L10n.t("進階工具"):label;
        mode(id);
    }
    void openExtraFile(int format){if(ready())files.extra(format);}
    void chooseModel(boolean replace,Runnable refresh){files.chooseModel(replace,refresh);}
    void refreshWorkspace(){workspaceUpdated();}
    void workspaceUpdated(){
        if(doc==0 || board==null || !alive())return;
        if(ink>=20 && ink<148 && ink>=20+Workspace.info(doc,17)){ink=0;inkSize=12;tip=0;size=12;}
        // Undo/redo, canvas and resolution commands can all change dimensions.
        // Never present a new frame into the previous bitmap or selection mask.
        if(!board.matches(Bridge.info(doc,0),Bridge.info(doc,1))){
            board.cancel();board.release();board=null;
            workspace();
        }else{
            board.updateSelection();board.changed();refresh();syncLayers();
        }
        files.schedule();
    }
    @Override public void onTrimMemory(int level){
        super.onTrimMemory(level);
        if(board!=null)board.trimScratch();
        if(doc!=0)MemoryBudget.trim(doc,level);
        if(files!=null)files.trim(level);
    }
    void install(long next){install(next,false,false);}
    void install(long next,boolean keepCurrent){install(next,keepCurrent,false);}
    void install(long next,boolean keepCurrent,boolean resumed){
        drafting.reset();
        if(doc!=0){rememberBrush();library.flush();}
        if(board!=null){board.cancel();board.release();board=null;}
        if(doc!=0 && next!=doc)Workspace.transferClipboard(doc,next);
        if(doc!=0 && !keepCurrent && next!=doc)Bridge.drop(doc);
        if(ink>=20 && ink<148){ink=0;inkSize=12;}
        doc=next;tool=Board.DRAW;tip=ink;size=inkSize;
        blends=Workspace.labels(doc,30);
        library.load(resumed);
        loadBrush();
        loading=false;
        workspace();
        if(firstRun){
            firstRun=false;
            board.post(()->{if(ready()&&!prefs.getBoolean("pen.setup.done",false))guide.show();});
        }
    }
    void unavailable(){
        if(doc!=0)return;
        LinearLayout box=panel();
        box.setGravity(Gravity.CENTER);box.setBackgroundColor(BAR);
        label(box,L10n.t("上次的草稿無法開啟，已保留原檔。"));
        Button b=new Button(this);b.setText(L10n.t("查看草稿"));b.setOnClickListener(v->{if(!loading)files.browse();});box.addView(b);
        Button recovery=new Button(this);recovery.setText(L10n.t("歷史版本"));
        recovery.setOnClickListener(v->{if(!loading)files.history();});box.addView(recovery);
        Button n=new Button(this);n.setText(L10n.t("新增畫布"));n.setOnClickListener(v->{if(!loading)files.create();});box.addView(n);
        setContentView(box);
    }

    LinearLayout panel(){
        LinearLayout layout=new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(dp(10),dp(6),dp(10),dp(6));
        return layout;
    }
    LinearLayout bar(LinearLayout root){
        HorizontalScrollView scroll=new HorizontalScrollView(this);
        scroll.setFillViewport(true);scroll.setBackgroundColor(BAR);
        scroll.setHorizontalFadingEdgeEnabled(true);scroll.setFadingEdgeLength(dp(12));
        LinearLayout row=new LinearLayout(this);row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(4),0,dp(4),0);scroll.addView(row);
        root.addView(scroll,-1,dp(50));return row;
    }
    TextView label(LinearLayout root,String text){
        TextView v=new TextView(this);v.setText(text);v.setTextColor(DIM);v.setTextSize(14);
        v.setPadding(dp(6),dp(7),dp(3),dp(5));root.addView(v);return v;
    }
    Button button(LinearLayout row,String text,Runnable action){
        Button b=new Button(this);b.setAllCaps(false);b.setText(text);b.setTextColor(TEXT);
        b.setBackgroundColor(BAR);b.setMinimumWidth(dp(48));b.setMinWidth(dp(48));
        b.setTextSize(14);b.setPadding(dp(9),0,dp(9),0);
        b.setMinHeight(dp(48));b.setMaxLines(1);
        b.setOnClickListener(v->{if(ready())action.run();});
        row.addView(b,-2,dp(48));return b;
    }
    static void highlight(Button b,boolean on){
        if(b instanceof DockIcon){((DockIcon)b).select(on);return;}
        b.setBackgroundColor(on?MINT:BAR);b.setTextColor(on?BAR:TEXT);
    }
    static void swatch(Button b,int rgb){
        rgb|=0xff000000;b.setBackgroundColor(rgb);
        b.setTextColor(Color.luminance(rgb)>0.35?Color.BLACK:Color.WHITE);
    }
    private static void enabled(Button b,boolean on){
        b.setEnabled(on);b.setAlpha(on?1f:0.38f);
    }
    static void keepSystemBarsClear(View root){
        root.setOnApplyWindowInsetsListener((v,i)->{
            if(Build.VERSION.SDK_INT>=30){
                android.graphics.Insets in=i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                v.setPadding(in.left,in.top,in.right,in.bottom);
            }else v.setPadding(i.getSystemWindowInsetLeft(),i.getSystemWindowInsetTop(),
                    i.getSystemWindowInsetRight(),i.getSystemWindowInsetBottom());
            return i;
        });
    }
    private void workspace(){
        docBar=null;tabScroll=null;documentTabs=null;lastActive=-1;
        brushDock=null;
        LinearLayout root=new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);root.setBackgroundColor(BAR);
        keepSystemBarsClear(root);
        if(board==null){board=new Board(this,Bridge.info(doc,0),Bridge.info(doc,1));files.imageDrop(board);}
        else {
            board.cancel();
            if(board.getParent()!=null)((ViewGroup)board.getParent()).removeView(board);
        }
        Configuration screen=getResources().getConfiguration();
        rail=layoutMode==0?screen.screenWidthDp>=600:layoutMode>=2;
        boolean inspector=!focusMode && screen.screenWidthDp>=840 && screen.screenHeightDp>=460;
        desktop=inspector && rail;
        compact=screen.screenWidthDp<540;
        activeBrush=null;layerStack=null;activeLayer=null;layerOpacity=null;blendButton=null;
        glaze=paletteGlaze=null;ring=null;chips=roles=choices=null;opacityBar=flowBar=smoothBar=null;
        navigator=null;inspected=-100;paintControls=contextControls=null;propertyScroll=null;
        drafting.beforeLayout();
        if(desktop){desktop(root,screen.screenWidthDp);return;}
        board.setBackgroundColor(0xff141619);
        LinearLayout header=new LinearLayout(this);
        header.setGravity(Gravity.CENTER_VERTICAL);
        header.setPadding(dp(4),0,dp(4),0);
        root.addView(header,-1,dp(52));
        button(header,L10n.t("檔案"),files::menu);
        compact=screen.screenWidthDp<540;
        LinearLayout top=compact?header:bar(header);
        if(!compact)((View)top.getParent()).setLayoutParams(new LinearLayout.LayoutParams(0,dp(50),1));
        undo=button(top,L10n.t("復原"),()->command(2,0));redo=button(top,L10n.t("重做"),()->command(3,0));
        color=button(top,L10n.t("調色"),()->new Palette(this).show());
        layer=button(top,L10n.t("圖層"),this::layers);
        eye=null;
        if(!compact){
            eye=button(top,L10n.t("隱藏"),()->command(5,0));
            button(top,L10n.t("筆壓"),this::pressureSettings);
            button(top,L10n.t("置中"),()->board.center());
            button(top,L10n.t("快捷鍵"),this::shortcuts);
        }
        layoutMenu=button(header,focusMode?L10n.t("顯示面板"):L10n.t("工作區")+" ▾",
                ()->{if(focusMode)focus(false);else layoutSettings();});
        layoutMenu.setContentDescription(L10n.t("工作區"));
        advanced=button(header,L10n.t("工作室 ▾"),()->StudioTools.show(this));
        advanced.setContentDescription(L10n.t("工作室 · 進階工具"));
        advanced.setSingleLine(true);
        advanced.setMaxWidth(dp(screen.screenWidthDp<520?100:145));
        advanced.setEllipsize(android.text.TextUtils.TruncateAt.END);
        if(compact){
            layoutMenu.setText(focusMode?L10n.t("面板"):L10n.compactLayout());
            for(int i=0;i<header.getChildCount();i++){
                Button button=(Button)header.getChildAt(i);
                button.setMinWidth(0);button.setMinimumWidth(0);button.setMaxWidth(Integer.MAX_VALUE);
                button.setPadding(0,0,0,0);
                button.setTextSize(13);
                button.setSingleLine(true);button.setHorizontallyScrolling(false);
                float weight=(button==layoutMenu || button==advanced)?1.25f:1f;
                button.setLayoutParams(new LinearLayout.LayoutParams(0,dp(48),weight));
                button.setAutoSizeTextTypeUniformWithConfiguration(10,13,1,android.util.TypedValue.COMPLEX_UNIT_SP);
            }
        }
        if(!panels.visible("commands")){undo.setVisibility(View.GONE);redo.setVisibility(View.GONE);}
        documentBar(root);
        drafting.header(root,!focusMode);
        cleanupHeader(root);
        LinearLayout body=new LinearLayout(this);
        root.addView(body,new LinearLayout.LayoutParams(-1,0,1));
        LinearLayout tools;
        if(rail){
            ScrollView scroller=new ScrollView(this);
            scroller.setVerticalFadingEdgeEnabled(true);
            tools=new LinearLayout(this);
            tools.setOrientation(LinearLayout.VERTICAL);
            tools.setPadding(dp(4),dp(6),dp(4),dp(6));
            scroller.addView(tools,-1,-2);
            body.addView(scroller,dp(108),-1);
        }else tools=bar(root);
        ((View)tools.getParent()).setVisibility(focusMode || !panels.visible("tools")?View.GONE:View.VISIBLE);
        pen=button(tools,L10n.t("墨筆"),this::brushes);
        glaze=button(tools,L10n.t("藏色筆"),this::glazeBrush);
        glaze.setContentDescription(L10n.t("藏色筆"));
        drafting.brushButton(glaze);
        eraser=button(tools,L10n.t("橡皮擦"),()->draw(2));
        pick=button(tools,L10n.t("滴管"),()->mode(Board.PICK));
        if(compact){
            button(tools,L10n.t("筆刷編輯器"),()->BrushEditor.show(this));
            button(tools,L10n.t("人偶"),this::openFigure);
        }
        fill=button(tools,L10n.t("填色"),()->sampling(Board.BUCKET));
        select=button(tools,L10n.t("選取"),this::selection);
        move=button(tools,L10n.t("變形"),this::transform);
        hand=button(tools,L10n.t("平移"),()->mode(Board.PAN));
        if(!compact){
            button(tools,L10n.t("筆刷編輯器"),()->BrushEditor.show(this));
            button(tools,L10n.t("人偶"),this::openFigure);
        }
        button(tools,L10n.t("常用筆刷"),this::favorites);
        button(tools,L10n.t("切換文件…"),files::documents);
        button(tools,L10n.t("搜尋筆刷"),this::brushSearch);
        button(tools,L10n.t("指令面板"),this::workspacePanel);
        button(tools,L10n.t("搜尋指令"),()->editorActions.open(""));
        button(tools,L10n.t("色彩管理"),()->editorActions.open("profile"));
        button(tools,L10n.t("頁面"),()->editorActions.open("pages"));
        button(tools,L10n.t("筆刷設定"),this::brushSettings);
        button(tools,L10n.t("導航器"),this::navigatorDialog);
        button(tools,L10n.t("語言"),()->L10n.choose(this));
        if(rail){
            button(tools,L10n.t("置中"),()->board.center());
            button(tools,L10n.t("輸入設定"),this::pressureSettings);
            for(int i=0;i<tools.getChildCount();i++){
                Button b=(Button)tools.getChildAt(i);
                b.getLayoutParams().width=-1;
                b.setSingleLine(true);b.setEllipsize(android.text.TextUtils.TruncateAt.END);
            }
        }
        body.addView(drafting.mount(board),rail && layoutMode==3?0:-1,new LinearLayout.LayoutParams(0,-1,1));
        layerStack=null;activeLayer=null;activeBrush=null;layerOpacity=null;
        if(inspector && panels.visible("Layers"))inspector(body);

        LinearLayout bottom=new LinearLayout(this);
        bottom.setGravity(Gravity.CENTER_VERTICAL);
        bottom.setPadding(dp(8),0,dp(8),0);
        status=label(bottom,""); status.setTextColor(MINT);
        status.setMinWidth(dp(62));
        status.setContentDescription(L10n.t("筆刷設定"));
        status.setOnClickListener(v->{
            if(!ready())return;
            if(tool==Board.CLEAN)correctionSettings();else brushSettings();
        });
        width=new SeekBar(this);width.setMax(511);width.setProgress(size-1);
        width.setContentDescription(L10n.t("筆刷尺寸"));
        width.setOnSeekBarChangeListener(new Slider(){
            public void onProgressChanged(SeekBar b,int n,boolean user){
                if(user && ready()){
                    if(tool==Board.CLEAN){
                        if(Workspace.action(doc,379,n+1)){
                            cleanWidth.setText(n+1+" px");board.invalidate();
                        }
                    }else{size=n+1;if(tip==2)eraserSize=size;else inkSize=size;}
                    status.setText(n+1+" px");
                }
            }
            public void onStopTrackingTouch(SeekBar b){
                if(tool==Board.CLEAN){refresh();return;}
                b.setProgress(size-1);rememberBrush();
            }
        });
        bottom.addView(width,new LinearLayout.LayoutParams(0,dp(44),1));
        pressure=label(bottom,"");pressure.setMinWidth(dp(96));pressure.setGravity(Gravity.END);
        pressure.setContentDescription(L10n.t("顯示比例與置中"));
        pressure.setOnClickListener(v->{if(ready())board.center();});
        bottom.setVisibility(focusMode || !panels.visible("Sizes")?View.GONE:View.VISIBLE);
        root.addView(bottom);setContentView(root);root.requestApplyInsets();
        zoom=level=-1;refresh();syncLayers();board.updateSelection();
    }

    private int nibSize(){return tool==Board.CLEAN?Workspace.info(doc,379):size;}
    private void cleanupHeader(LinearLayout root){
        int height=desktop?37:42;
        LinearLayout row=bar(root);
        cleanupStrip=(View)row.getParent();
        cleanupStrip.getLayoutParams().height=dp(height);
        cleanBrush=dockButton(row,L10n.t("智慧清稿"),()->chooseWorkspaceTool(Board.CLEAN,""),height);
        cleanWidth=dockButton(row,"",this::correctionSettings,height);
        cleanStrength=dockButton(row,"",this::correctionSettings,height);
        cleanInk=dockButton(row,L10n.t("返回畫筆"),this::resumeInk,height);
    }
    void syncCleanup(){
        if(cleanupStrip==null)return;
        boolean brush=tool==Board.CLEAN;
        boolean visible=!focusMode && !drafting.active() && brush;
        cleanupStrip.setVisibility(visible?View.VISIBLE:View.GONE);
        if(!visible)return;
        highlight(cleanBrush,brush);
        cleanWidth.setText(Workspace.info(doc,379)+" px");
        cleanWidth.setContentDescription(L10n.t("修稿筆徑")+" "+cleanWidth.getText());
        cleanStrength.setText(Workspace.info(doc,392)+"%");
        cleanStrength.setContentDescription(L10n.t("局部強度")+" "+cleanStrength.getText());
        cleanInk.setVisibility(brush?View.VISIBLE:View.GONE);
    }
    private void correctionSettings(){
        LinearLayout box=panel();
        range(box,L10n.t("修稿筆徑"),1,256,Workspace.info(doc,379)," px",n->correctionSetting(379,n));
        range(box,L10n.t("局部強度"),1,100,Workspace.info(doc,392),"%",n->correctionSetting(392,n));
        dialog(L10n.t("智慧清稿"),box).setPositiveButton(L10n.t("完成"),null).show();
    }
    private void correctionSetting(int op,int n){
        if(!ready()||!Workspace.action(doc,op,n))return;
        updateCorrection();
    }
    void updateCorrection(){inspected=-100;refresh();board.invalidate();}
    private DockIcon glyph(LinearLayout parent,int id,String name,Runnable action,int width,int height){
        DockIcon b=new DockIcon(this,id,name,action);
        parent.addView(b,dp(width),dp(height));return b;
    }
    private Button dockButton(LinearLayout parent,String title,Runnable action,int height){
        Button b=button(parent,title,action);b.setPadding(dp(6),0,dp(6),0);
        b.setTypeface(android.graphics.Typeface.DEFAULT);
        b.setMinimumWidth(0);b.setMinWidth(0);b.setMinimumHeight(0);b.setMinHeight(0);
        b.setTextSize(12);b.setSingleLine(true);b.getLayoutParams().height=dp(height);
        b.setBackgroundColor(DeskStyle.HEADER_BG);return b;
    }
    private TextView heading(LinearLayout parent,String label){
        TextView h=label(parent,label);
        h.setTextColor(TEXT);h.setTextSize(12);
        h.setMaxLines(1);h.setEllipsize(android.text.TextUtils.TruncateAt.END);
        h.setAutoSizeTextTypeUniformWithConfiguration(10,12,1,android.util.TypedValue.COMPLEX_UNIT_SP);
        h.setBackgroundColor(0xff27292d);
        h.setPadding(dp(7),0,dp(4),0);h.setGravity(Gravity.CENTER_VERTICAL);
        h.setLayoutParams(new LinearLayout.LayoutParams(-1,dp(25)));
        return h;
    }
    private LinearLayout strip(LinearLayout root,int height){
        LinearLayout row=new LinearLayout(this);row.setGravity(Gravity.CENTER_VERTICAL);
        row.setBackgroundColor(DeskStyle.HEADER_BG);root.addView(row,-1,dp(height));return row;
    }
    private LinearLayout dock(LinearLayout parent,int width){
        LinearLayout panel=new LinearLayout(this);panel.setOrientation(LinearLayout.VERTICAL);
        panel.setBackgroundColor(DeskStyle.PANEL);
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(dp(width),-1);
        lp.setMargins(dp(1),0,dp(1),0);parent.addView(panel,lp);return panel;
    }
    private void iconRail(LinearLayout body){
        ScrollView scroll=new ScrollView(this);
        if(!panels.visible("tools"))scroll.setVisibility(View.GONE);
        LinearLayout tools=new LinearLayout(this);tools.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(tools,-1,-2);body.addView(scroll,dp(38),-1);
        hand=glyph(tools,DockIcon.PAN,L10n.t("平移"),()->mode(Board.PAN),38,35);
        move=glyph(tools,DockIcon.MOVE,L10n.t("變形"),this::transform,38,35);
        select=glyph(tools,DockIcon.SELECT,L10n.t("選取"),this::selection,38,35);
        glyph(tools,DockIcon.WAND,L10n.t("魔術棒"),()->sampling(Board.WAND),38,35);
        pick=glyph(tools,DockIcon.PICK,L10n.t("滴管"),()->mode(Board.PICK),38,35);
        pen=glyph(tools,DockIcon.INK,L10n.t("筆刷"),this::brushes,38,35);
        drafting.brushButton(glyph(tools,DockIcon.PENCIL,L10n.t("鉛筆"),()->useInk(13),38,35));
        drafting.brushButton(glyph(tools,DockIcon.BRUSH,L10n.t("水彩"),()->useInk(17),38,35));
        glaze=glyph(tools,DockIcon.GLAZE,L10n.t("藏色筆"),this::glazeBrush,38,35);
        drafting.brushButton(glaze);
        eraser=glyph(tools,DockIcon.ERASE,L10n.t("橡皮擦"),()->draw(2),38,35);
        fill=glyph(tools,DockIcon.FILL,L10n.t("填色"),()->sampling(Board.BUCKET),38,35);
        glyph(tools,DockIcon.LINE,L10n.t("直線"),()->chooseWorkspaceTool(8,L10n.t("直線")),38,35);
        glyph(tools,DockIcon.RECT,L10n.t("矩形"),()->chooseWorkspaceTool(9,L10n.t("矩形")),38,35);
        glyph(tools,DockIcon.OVAL,L10n.t("橢圓"),()->chooseWorkspaceTool(10,L10n.t("橢圓")),38,35);
        glyph(tools,DockIcon.SETTINGS,L10n.t("筆刷設定"),this::brushSettings,38,35);
    }
    private SeekBar slider(LinearLayout parent,String name,int value,int min,int max,Value action){
        LinearLayout line=strip(parent,22);
        TextView caption=label(line,name);
        caption.setTextSize(11);caption.setPadding(dp(7),0,0,0);caption.setTextColor(TEXT);
        caption.setLayoutParams(new LinearLayout.LayoutParams(0,-2,1));
        TextView number=label(line,"");
        number.setPadding(dp(4),0,dp(5),0);number.setTextSize(11);number.setTextColor(MINT);
        SeekBar slider=new SeekBar(this);
        slider.setContentDescription(name);slider.setMax(max-min);
        slider.setPadding(dp(12),0,dp(12),0);
        slider.setOnSeekBarChangeListener(new Slider(){
            public void onProgressChanged(SeekBar b,int v,boolean user){
                number.setText(v+min==-1?L10n.t("預設"):Integer.toString(v+min));
            }
            public void onStopTrackingTouch(SeekBar b){
                if(ready())action.set(b.getProgress()+min);
            }
        });
        number.setText(value==-1?L10n.t("預設"):Integer.toString(value));
        slider.setProgress(value-min);
        parent.addView(slider,-1,dp(26));return slider;
    }
    private void navigatorButtons(LinearLayout panel){
        LinearLayout row=strip(panel,29);
        glyph(row,DockIcon.MINUS,L10n.t("縮小"),()->board.changeView(1/1.2f,0,false),29,29);
        glyph(row,DockIcon.PLUS,L10n.t("放大"),()->board.changeView(1.2f,0,false),29,29);
        glyph(row,DockIcon.FIT,L10n.t("置中"),board::center,29,29);
        dockButton(row,"1:1",()->board.changeView(0,0,false),29);
        glyph(row,DockIcon.MIRROR,L10n.t("鏡像"),()->board.changeView(1,0,true),29,29);
        glyph(row,DockIcon.TURN,L10n.t("旋轉"),()->board.changeView(1,15,false),29,29);
    }
    private void navigatorDialog(){
        LinearLayout box=panel();
        NavigatorView before=navigator;
        NavigatorView popup=new NavigatorView(this);
        navigator=popup;
        box.addView(popup,-1,dp(Math.min(260,getResources().getConfiguration().screenHeightDp/3)));
        navigatorButtons(box);
        dialog(L10n.t("導航器"),box).setPositiveButton(L10n.t("完成"),null).setOnDismissListener(d->{
            if(navigator==popup)navigator=before;
        }).show();
    }

    private void brushSearch(){
        LinearLayout box=panel();
        EditText search=new EditText(this);
        search.setSingleLine(true);search.setHint(L10n.t("搜尋筆刷"));
        search.setInputType(android.text.InputType.TYPE_CLASS_TEXT);
        box.addView(search,-1,dp(48));
        ListView list=new ListView(this);
        box.addView(list,-1,dp(Math.min(380,getResources().getConfiguration().screenHeightDp/3)));
        java.util.ArrayList<Integer> ids=new java.util.ArrayList<>();
        int total=brushCount();
        String[] names=new String[total];
        for(int i=0;i<total;i++)names[i]=brushName(tipId(i));
        Runnable filter=()->{
            String q=search.getText().toString().trim().toLowerCase(java.util.Locale.ROOT);
            java.util.ArrayList<String> matches=new java.util.ArrayList<>();
            ids.clear();
            for(int i=0;i<names.length;i++){
                if(names[i].toLowerCase(java.util.Locale.ROOT).contains(q)){
                    ids.add(tipId(i));matches.add(names[i]);
                }
            }
            list.setAdapter(new ArrayAdapter<String>(this,android.R.layout.simple_list_item_1,matches));
        };
        search.addTextChangedListener(new android.text.TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void onTextChanged(CharSequence s,int start,int before,int count){}
            public void afterTextChanged(android.text.Editable s){filter.run();}
        });
        filter.run();
        AlertDialog sheet=new AlertDialog.Builder(this).setView(box)
                .setNegativeButton(L10n.t("取消"),null)
                .setNeutralButton(L10n.t("載入…"),(d,i)->files.choose(StudioFiles.BRUSH)).create();
        list.setOnItemLongClickListener((p,v,i,id)->{
            if(!ready() || i>=ids.size())return false;
            useInk(ids.get(i));sheet.dismiss();brushCommands();return true;
        });
        list.setOnItemClickListener((p,v,i,id)->{
            if(ready() && i<ids.size()){useInk(ids.get(i));sheet.dismiss();}
        });
        search.setOnEditorActionListener((v,action,e)->{
            if(ids.size()!=1 || !ready())return false;
            useInk(ids.get(0));sheet.dismiss();return true;
        });
        sheet.show();
    }
    private String toolName(){
        switch(tool){
            case Board.DRAW:return brushName(tip);
            case Board.PAN:return L10n.t("平移");
            case Board.PICK:return L10n.t("滴管");
            case Board.BUCKET:return L10n.t("填色");
            case Board.MOVE:return L10n.t("移動");
            default:return tool<8?SELECT[tool-1]:extraLabel;
        }
    }
    private void property(String label,Runnable action){
        Button b=dockButton(contextControls,label,action,32);
        b.getLayoutParams().width=-1;b.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
        b.setEllipsize(android.text.TextUtils.TruncateAt.END);
    }
    private void propertySlider(String label,int op,int min,int max){
        slider(contextControls,label,Workspace.info(doc,op),min,max,n->{
            if(!Workspace.action(doc,op,n))notice(L10n.t("目前工具無法套用這項設定"));
            else if(op==379 || op==392){refresh();board.invalidate();}
        });
    }
    private void propertyChoice(String[] labels,int op){
        for(int i=0;i<labels.length;i+=2){
            LinearLayout row=strip(contextControls,32);
            for(int j=i;j<Math.min(labels.length,i+2);j++){
                int value=j;
                Button b=dockButton(row,labels[j],()->{
                    if(Workspace.action(doc,op,value)){inspected=-100;refresh();}
                },32);
                b.setPadding(dp(1),0,dp(1),0);b.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
                if(Workspace.info(doc,op)==j){b.setTextColor(MINT);b.setBackgroundColor(DeskStyle.SELECT);}
            }
        }
    }
    private void syncProperties(){
        int current=tool+100*Workspace.info(doc,16);
        if(inspected==current)return;
        inspected=current;
        paintScroll.setVisibility(tool==Board.DRAW && (panels.visible("Properties") ||
                panels.visible("Sizes"))?View.VISIBLE:View.GONE);
        propertyScroll.setVisibility(tool!=Board.DRAW && panels.visible("Properties")?View.VISIBLE:View.GONE);
        contextControls.removeAllViews();
        if(tool==Board.DRAW)return;
        propertyScroll.scrollTo(0,0);
        heading(contextControls,(L10n.t("工具屬性    ·") + "    ")+toolName());
        if(tool>=Board.RECT && tool<=Board.WAND){
            propertyChoice(COMBINE,40);
            property(L10n.t("選取範圍…"),this::selection);
            if(Workspace.info(doc,16)!=0){
                property(L10n.t("取消選取"),()->command(20,0));
                property(L10n.t("反轉選區"),()->command(22,0));
            }
        }
        if(tool==Board.BUCKET || tool==Board.WAND){
            heading(contextControls,L10n.t("取樣來源"));
            propertyChoice(Workspace.labels(doc,42),42);
            propertySlider(L10n.t("顏色容許值"),41,0,255);
            if(Workspace.info(doc,16)!=0)property(L10n.t("填滿選區"),()->command(25,0));
        }else if(tool==Board.MOVE){
            property(L10n.t("變形…"),this::transform);
            property(L10n.t("水平翻轉"),()->command(26,0));
            property(L10n.t("垂直翻轉"),()->command(27,0));
        }else if(tool==Board.PAN){
            property(L10n.t("置中"),board::center);
            property(L10n.t("原寸"),()->board.changeView(0,0,false));
            property(L10n.t("導航器"),this::navigatorDialog);
        }else if(tool==Board.PICK){
            property(L10n.t("調色"),()->new Palette(this).show());
            property(L10n.t("返回畫筆"),()->draw(ink));
        }else if(tool>=8 && tool<=11){
            if(tool==11){
                propertyChoice(new String[]{L10n.t("線性"),L10n.t("放射")},343);
                property(L10n.t("以現色設為末色"),()->Workspace.action(doc,342,Bridge.color(doc,1)&0xffffff));
            }else {
                propertySlider(L10n.t("線寬"),340,1,256);
                if(tool!=8)propertyChoice(new String[]{L10n.t("外框"),L10n.t("填滿")},341);
            }
            propertySlider(L10n.t("不透明度"),350,1,255);
            property(L10n.t("圖形…"),()->studioPage(4));
        }else if(tool>=12 && tool<=15){
            propertySlider(L10n.t("修正半徑"),262,1,256);
            if(tool==13)propertyChoice(new String[]{L10n.t("加粗"),L10n.t("變細"),L10n.t("平滑"),L10n.t("銳化"),L10n.t("擦除")},263);
            property(L10n.t("向量…"),()->studioPage(3));
        }else if(tool>=16 && tool<=19){
            propertySlider(L10n.t("液化筆徑"),335,6,1024);
            propertySlider(L10n.t("力道"),336,1,100);
            property(L10n.t("濾鏡…"),()->studioPage(10));
        }else if(tool>=20 && tool<=24){
            propertySlider(L10n.t("框線寬度"),340,1,256);
            if(tool==21)propertySlider(L10n.t("分格間距"),344,0,256);
            if(tool==22)propertyChoice(new String[]{L10n.t("橢圓"),L10n.t("圓角"),L10n.t("爆炸")},345);
            if(tool==24)propertySlider(L10n.t("線數"),348,2,512);
            property(L10n.t("漫畫…"),()->studioPage(5));
        }else if(tool==Board.CLEAN || tool==27 || tool==28){
            propertySlider(L10n.t("筆徑"),379,1,256);
            if(tool==Board.CLEAN){
                propertySlider(L10n.t("局部強度"),392,1,100);
                property(L10n.t("返回畫筆"),this::resumeInk);
            }else{
                propertySlider(L10n.t("封閉間隙"),382,0,12);
                propertySlider(L10n.t("修邊"),383,0,6);
            }
            if(tool!=Board.CLEAN)property(L10n.t("鋪色…"),()->studioPage(8));
        }else if(tool>=29)property(L10n.t("文字…"),()->studioPage(6));
    }
    void exportBrush(int kind){if(ready())files.exportBrush(kind);}
    private void leftDock(LinearLayout body,int extent){
        LinearLayout panel=dock(body,extent);
        brushDock=panel;
        LinearLayout header=strip(panel,28);
        activeBrush=dockButton(header,L10n.t("輔助工具"),this::brushes,28);
        activeBrush.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
        activeBrush.setEllipsize(android.text.TextUtils.TruncateAt.END);
        activeBrush.setGravity(Gravity.CENTER_VERTICAL);
        glyph(header,DockIcon.SETTINGS,L10n.t("筆刷編輯器"),()->BrushEditor.show(this),30,27);
        Button search=dockButton(panel,L10n.t("搜尋筆刷"),this::brushSearch,29);
        search.setTextColor(DIM);search.setGravity(Gravity.CENTER_VERTICAL);
        search.getLayoutParams().width=-1;search.setBackgroundColor(DeskStyle.FIELD);
        search.setCompoundDrawablesWithIntrinsicBounds(android.R.drawable.ic_menu_search,0,0,0);
        ScrollView scroll=new ScrollView(this);
        panel.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        LinearLayout pens=new LinearLayout(this);pens.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(pens,-1,-2);
        LinearLayout brushBar=brushButtons(panel,null);
        files.brushDrop(scroll,null);
        if(!panels.visible("Brush"))brushBar.setVisibility(View.GONE);
        if(!panels.visible("Brush")){
            header.setVisibility(View.GONE);search.setVisibility(View.GONE);scroll.setVisibility(View.GONE);
            if(!panels.visible("Properties") && !panels.visible("Sizes"))panel.setVisibility(View.GONE);
        }
        int[] order=new int[brushCount()];
        for(int i=0;i<order.length;i++)order[i]=tipId(i);
        for(int i=0;i<5;i++){
            int id=i==0?ink:QUICK_PENS[i-1];
            for(int k=i;k<order.length;k++)if(order[k]==id){order[k]=order[i];order[i]=id;break;}
        }
        choices=new Button[order.length];
        for(int i=0;i<order.length;i++){
            int id=order[i];
            Button b=dockButton(pens,brushName(id),()->useInk(id),34);
            b.setOnLongClickListener(v->{useInk(id);brushCommands();return true;});
            b.setGravity(Gravity.CENTER_VERTICAL);
            b.setEllipsize(android.text.TextUtils.TruncateAt.END);
            b.setTooltipText(brushName(id));b.setTextSize(11.5f);
            b.setCompoundDrawablesWithIntrinsicBounds(new BrushMark(this,dp(40),dp(19),id),null,null,null);
            b.setCompoundDrawablePadding(dp(7));b.getLayoutParams().width=-1;
            b.setTag(id);choices[i]=b;
        }
        paintControls=new LinearLayout(this);paintControls.setOrientation(LinearLayout.VERTICAL);
        int available=Math.max(150,getResources().getConfiguration().screenHeightDp-275);
        paintScroll=new ScrollView(this);paintScroll.addView(paintControls,-1,-2);
        int paintHeight=(panels.visible("Properties")?217:0)+(panels.visible("Sizes")?81:0);
        panel.addView(paintScroll,-1,dp(Math.min(paintHeight,available)));
        propertyScroll=new ScrollView(this);
        contextControls=new LinearLayout(this);contextControls.setOrientation(LinearLayout.VERTICAL);
        propertyScroll.addView(contextControls,-1,-2);
        panel.addView(propertyScroll,-1,dp(Math.min(260,available)));
        panel=paintControls;
        heading(panel,L10n.t("工具屬性     ·     筆刷設定").split("·")[0].trim()+"  ▾").setOnClickListener(v->{if(ready())brushSettings();});
        width=slider(panel,L10n.t("筆刷尺寸"),size,1,512,n->{
            size=n;if(tip==2)eraserSize=n;else inkSize=n;
            rememberBrush();refresh();
        });
        opacityBar=slider(panel,L10n.t("不透明度 %"),Math.round(opacity/2.55f),1,100,n->{opacity=Math.round(2.55f*n);refresh();});
        int flow=Workspace.info(doc,44),smooth=Workspace.info(doc,43);
        flowBar=slider(panel,L10n.t("流量 %"),flow>100?-1:flow,-1,100,n->command(44,n));
        smoothBar=slider(panel,L10n.t("手震修正"),smooth>100?-1:smooth,-1,100,n->command(43,n));
        if(!panels.visible("Properties"))
            for(int i=0;i<panel.getChildCount();i++)panel.getChildAt(i).setVisibility(View.GONE);
        if(!panels.visible("Sizes"))return;
        heading(panel,L10n.t("筆刷尺寸"));
        for(int[] steps:new int[][]{{1,3,5,8},{12,20,36,60}}){
            LinearLayout preset=strip(panel,28);
            for(int v:steps){
                Button b=dockButton(preset,String.valueOf(v),()->{
                    size=v;if(tip==2)eraserSize=v;else inkSize=v;rememberBrush();refresh();
                },28);
                b.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
            }
        }
    }
    private void colorDock(LinearLayout panel,int extent){
        LinearLayout head=strip(panel,28);
        Button title=dockButton(head,L10n.t("色環    OKLCH"),()->new Palette(this).show(),28);
        title.setTextColor(MINT);title.setTextSize(11);
        title.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
        title.setEllipsize(android.text.TextUtils.TruncateAt.END);
        color=dockButton(head,"",()->new Palette(this).show(),27);
        color.setContentDescription(L10n.t("調色"));
        color.setTooltipText(L10n.t("調色"));
        color.setLayoutParams(new LinearLayout.LayoutParams(dp(33),dp(26)));
        int side=Math.max(80,Math.min(extent-55,getResources().getConfiguration().screenHeightDp/4));
        ring=new Palette(this);
        panel.addView(ring.inlineDisc(dp(side),true),-1,dp(side));
        LinearLayout row=strip(panel,27);
        Button caption=dockButton(row,L10n.t("藏色筆"),this::glazeBrush,27);
        paletteGlaze=caption;
        caption.setTextSize(10.5f);caption.setTextColor(MINT);caption.setPadding(dp(4),0,dp(4),0);
        caption.setTooltipText(L10n.t("藏色筆"));
        chips=new Button[5];
        for(int i=0;i<5;i++){
            int k=i;
            Button b=dockButton(row,"",()->{if(Bridge.pick(doc,4,k))inks().transparent=false;refresh();},25);
            b.setLayoutParams(new LinearLayout.LayoutParams(0,dp(23),1));
            b.setContentDescription((L10n.t("藏色") + " ")+(k+1));chips[k]=b;
        }
        String[] names={L10n.t("固有"),L10n.t("受光"),L10n.t("反射"),L10n.t("陰影")};
        roles=new Button[4];row=strip(panel,30);
        for(int i=0;i<4;i++){
            int k=i;
            Button b=dockButton(row,names[i],()->{if(Workspace.action(doc,55,k))inks().transparent=false;refresh();},28);
            b.setLayoutParams(new LinearLayout.LayoutParams(0,dp(27),1));
            b.setPadding(0,0,0,0);b.setTextSize(11);roles[k]=b;
        }
    }
    private void rightDock(LinearLayout body,int extent,boolean separate){
        boolean wheel=!separate && panels.visible("Wheel");
        if(!wheel && !panels.visible("Layers"))return;
        LinearLayout panel=dock(body,extent);
        if(wheel)colorDock(panel,extent);
        if(!panels.visible("Layers"))return;
        activeLayer=heading(panel,L10n.t("圖層"));activeLayer.setTextColor(MINT);
        activeLayer.setOnClickListener(v->{if(ready())layers();});
        blendButton=blendSelector(panel,30);
        LinearLayout edits=strip(panel,32);
        glyph(edits,DockIcon.PLUS,L10n.t("新增圖層"),()->command(10,0),30,32);
        glyph(edits,DockIcon.COPY,L10n.t("複製圖層"),()->command(11,0),30,32);
        glyph(edits,DockIcon.UP,L10n.t("上移"),()->command(13,0),30,32);
        glyph(edits,DockIcon.DOWN,L10n.t("下移"),()->command(14,0),30,32);
        eye=glyph(edits,DockIcon.EYE,L10n.t("圖層顯示"),()->command(5,0),30,32);
        glyph(edits,DockIcon.SETTINGS,L10n.t("圖層屬性"),this::layers,30,32);
        layerOpacity=new SeekBar(this);layerOpacity.setMax(255);
        layerOpacity.setContentDescription(L10n.t("圖層不透明度"));
        layerOpacity.setOnSeekBarChangeListener(new Slider(){
            public void onProgressChanged(SeekBar b,int n,boolean user){
                if(user)activeLayer.setText((L10n.t("圖層不透明度") + "　")+Math.round(n/2.55f)+"%");
            }
            public void onStopTrackingTouch(SeekBar b){if(!command(15,b.getProgress()))syncLayers();}
        });
        panel.addView(layerOpacity,-1,dp(28));
        ScrollView scroll=new ScrollView(this);
        panel.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        layerStack=new LinearLayout(this);layerStack.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(layerStack,-1,-2);
    }
    private void studioPage(int page){
        prefs.edit().putInt("tools.category",page).apply();
        StudioTools.show(this);
    }
    void workspacePanel(){
        if(ready())WorkspacePanel.show(this);
    }
    private void clipboardCommand(int op){
        if(!Workspace.action(doc,op,0)){notice(L10n.t("目前無法使用這項剪貼操作"));return;}
        refreshWorkspace();
    }
    // Keep every visible title whole; move complete commands to overflow
    // when longer localized names or larger system fonts need extra space.
    private final class DesktopMenu extends LinearLayout {
        private Button more;
        DesktopMenu(){super(Studio.this);setGravity(Gravity.CENTER_VERTICAL);}
        void finishMenu(){
            more=buttonInHeader(this,"•••",()->{
                PopupMenu popup=new PopupMenu(Studio.this,more);
                for(int i=0;i<getChildCount()-1;i++){
                    Button command=(Button)getChildAt(i);
                    if(command.getVisibility()==GONE)
                        popup.getMenu().add(command.getText()).setOnMenuItemClickListener(item->command.performClick());
                }
                popup.show();
            });
            more.setContentDescription(L10n.t("其他命令"));
        }
        @Override protected void onMeasure(int widthSpec,int heightSpec){
            int room=MeasureSpec.getSize(widthSpec);
            if(room>0 && more!=null){
                int n=getChildCount(),used=0;
                int[] ends=new int[n];
                int natural=MeasureSpec.makeMeasureSpec(0,MeasureSpec.UNSPECIFIED);
                int h=MeasureSpec.makeMeasureSpec(dp(36),MeasureSpec.EXACTLY);
                for(int i=0;i<n;i++){
                    View item=getChildAt(i);
                    item.measure(natural,h);
                    used+=item.getMeasuredWidth();
                    ends[i]=used;
                }
                boolean overflow=ends[n-2]>room;
                if(overflow)room-=more.getMeasuredWidth();
                for(int i=0;i<n-1;i++)getChildAt(i).setVisibility(ends[i]<=room?VISIBLE:GONE);
                more.setVisibility(overflow?VISIBLE:GONE);
            }
            super.onMeasure(widthSpec,heightSpec);
        }
    }
    private void desktop(LinearLayout root,int screenWidth){
        LinearLayout top=strip(root,36);
        DesktopMenu commands=new DesktopMenu();
        top.addView(commands,new LinearLayout.LayoutParams(0,-1,1));
        LinearLayout header=commands;
        buttonInHeader(header,L10n.t("檔案"),files::menu);
        buttonInHeader(header,L10n.t("編輯"),()->editorActions.open("edit"));
        buttonInHeader(header,L10n.t("畫布"),this::workspacePanel);
        layer=buttonInHeader(header,L10n.t("圖層"),this::layers);
        buttonInHeader(header,L10n.t("選擇範圍"),this::selection);
        color=buttonInHeader(header,L10n.t("調色"),()->new Palette(this).show());
        buttonInHeader(header,L10n.t("色彩管理"),()->editorActions.open("profile"));
        buttonInHeader(header,L10n.t("濾鏡"),()->studioPage(10));
        buttonInHeader(header,L10n.t("頁面"),()->editorActions.open("pages"));
        buttonInHeader(header,L10n.t("搜尋指令"),()->editorActions.open(""));
        buttonInHeader(header,L10n.t("筆刷"),this::brushes);
        buttonInHeader(header,L10n.t("常用筆刷"),this::favorites);
        buttonInHeader(header,L10n.t("筆刷編輯器"),()->BrushEditor.show(this));
        buttonInHeader(header,L10n.t("人偶"),this::openFigure);
        buttonInHeader(header,L10n.t("變形"),this::transform);
        buttonInHeader(header,L10n.t("構圖"),()->studioPage(11));
        buttonInHeader(header,L10n.t("快速存取"),this::quickAccess);
        buttonInHeader(header,L10n.t("自動動作"),artist::macros);
        buttonInHeader(header,L10n.t("切換文件…"),files::documents);
        buttonInHeader(header,L10n.t("筆壓"),this::pressureSettings);
        buttonInHeader(header,L10n.t("快捷鍵"),this::shortcuts);
        buttonInHeader(header,L10n.t("語言"),()->L10n.choose(this));
        commands.finishMenu();
        header=top;
        layoutMenu=buttonInHeader(header,L10n.t("工作區")+" ▾",this::layoutSettings);
        layoutMenu.setContentDescription(L10n.t("工作區"));
        advanced=buttonInHeader(header,L10n.t("工作室 ▾"),()->StudioTools.show(this));
        advanced.setMaxWidth(dp(120));advanced.setEllipsize(android.text.TextUtils.TruncateAt.END);
        drafting.header(root,!focusMode);
        cleanupHeader(root);
        LinearLayout body=new LinearLayout(this);
        body.setBackgroundColor(DeskStyle.STROKE);
        root.addView(body,new LinearLayout.LayoutParams(-1,0,1));
        int left=Math.min(panels.columns[0],screenWidth<960?143:screenWidth<1200?160:178);
        int right=Math.max(180,Math.min(panels.columns[3],screenWidth<1000?180:screenWidth<1240?184:210));
        int screenHeight=getResources().getConfiguration().screenHeightDp;
        boolean separate=screenWidth>=1040 && screenHeight>=594;
        if(layoutMode!=3){iconRail(body);leftDock(body,left);}
        else rightDock(body,right,separate);
        LinearLayout middle=new LinearLayout(this);middle.setOrientation(LinearLayout.VERTICAL);
        body.addView(middle,new LinearLayout.LayoutParams(0,-1,1));
        HorizontalScrollView scroll=new HorizontalScrollView(this);
        scroll.setFillViewport(true);scroll.setHorizontalScrollBarEnabled(false);
        LinearLayout operations=new LinearLayout(this);operations.setBackgroundColor(DeskStyle.TOOLBAR);
        scroll.addView(operations);middle.addView(scroll,-1,dp(35));
        if(!panels.visible("commands"))scroll.setVisibility(View.GONE);
        glyph(operations,DockIcon.NEW,L10n.t("新增畫布"),files::create,34,35);
        glyph(operations,DockIcon.OPEN,L10n.t("開啟副本"),()->files.choose(StudioFiles.IMPORT),34,35);
        glyph(operations,DockIcon.SAVE,L10n.t("另存 IRSP"),()->files.choose(StudioFiles.IRSP),34,35);
        glyph(operations,DockIcon.EXPORT,L10n.t("匯出 PNG"),()->files.choose(StudioFiles.PNG),34,35);
        undo=glyph(operations,DockIcon.UNDO,L10n.t("復原"),()->command(2,0),34,35);
        redo=glyph(operations,DockIcon.REDO,L10n.t("重做"),()->command(3,0),34,35);
        glyph(operations,DockIcon.PERSON,L10n.t("人偶"),this::openFigure,34,35);
        glyph(operations,DockIcon.EDIT_PEN,L10n.t("筆刷編輯器"),()->BrushEditor.show(this),34,35);
        glyph(operations,DockIcon.CUT,L10n.t("剪下"),()->clipboardCommand(232),34,35);
        glyph(operations,DockIcon.COPY,L10n.t("複製"),()->clipboardCommand(230),34,35);
        glyph(operations,DockIcon.PASTE,L10n.t("貼上為新層"),()->clipboardCommand(233),34,35);
        glyph(operations,DockIcon.CLEAR,L10n.t("取消選取"),()->command(20,0),34,35);
        glyph(operations,DockIcon.NAVIGATE,L10n.t("導航器"),this::navigatorDialog,34,35);
        glyph(operations,DockIcon.MINUS,L10n.t("縮小"),()->board.changeView(1/1.2f,0,false),34,35);
        glyph(operations,DockIcon.PLUS,L10n.t("放大"),()->board.changeView(1.2f,0,false),34,35);
        glyph(operations,DockIcon.FIT,L10n.t("置中"),()->board.center(),34,35);
        glyph(operations,DockIcon.TURN,L10n.t("旋轉"),()->board.changeView(1,15,false),34,35);
        glyph(operations,DockIcon.MIRROR,L10n.t("鏡像"),()->board.changeView(1,0,true),34,35);
        glyph(operations,DockIcon.FULL,L10n.t("專注模式"),()->focus(true),34,35);
        documentBar(middle);
        board.setBackgroundColor(DeskStyle.DESK);
        FrameLayout canvasHost=drafting.mount(board);
        middle.addView(canvasHost,new LinearLayout.LayoutParams(-1,0,1));
        if(separate && (panels.visible("Wheel") || panels.visible("Navigator") || panels.visible("Swatches"))){
            LinearLayout palette=dock(body,Math.max(180,Math.min(right,panels.columns[2])));
            if(panels.visible("Navigator")){
            heading(palette,L10n.t("導航器"));
            navigator=new NavigatorView(this);
            palette.addView(navigator,new LinearLayout.LayoutParams(-1,0,1));
            navigatorButtons(palette);
            }
            if(panels.visible("Swatches")){
            heading(palette,L10n.t("色板   ·   標準色板"));
            for(int j=0;j<7;j++){
                LinearLayout tones=strip(palette,screenHeight<720?11:16);
                for(int i=0;i<12;i++){
                    int shade=j==0?Color.HSVToColor(new float[]{0,0,i/11f}):
                        Color.HSVToColor(new float[]{i*30f,Math.min(1,j*0.24f),Math.min(1,1.4f-j*0.16f)});
                    Button b=dockButton(tones,"",()->{if(Bridge.pick(doc,0,shade&0xffffff))inks().transparent=false;refresh();},26);
                    b.setMinimumWidth(0);b.setMinimumHeight(0);b.setBackgroundColor(shade);b.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
                    b.setContentDescription(String.format(java.util.Locale.ROOT,"#%06X",shade&0xffffff));
                }
            }
            palette.addView(new Space(this),-1,dp(3));
            }
            if(panels.visible("Wheel"))colorDock(palette,Math.min(right,Math.max(180,panels.columns[2])));
        }
        if(layoutMode==3){leftDock(body,left);iconRail(body);}
        else rightDock(body,right,separate);
        drafting.bindDock(brushDock);
        LinearLayout footer=strip(root,26);
        status=label(footer,"");status.setTextColor(MINT);
        status.setPadding(dp(10),0,dp(10),0);status.setTextSize(11);
        TextView document=label(footer,Bridge.info(doc,0)+" × "+Bridge.info(doc,1)+" px");
        document.setTextSize(11);document.setPadding(0,0,0,0);
        footer.addView(new Space(this),new LinearLayout.LayoutParams(0,0,1));
        pressure=label(footer,"");pressure.setPadding(dp(6),0,dp(10),0);pressure.setTextSize(11);
        pressure.setOnClickListener(v->{if(ready())board.center();});
        setContentView(root);root.requestApplyInsets();
        zoom=level=-1;refresh();syncLayers();board.updateSelection();
    }
    private Button buttonInHeader(LinearLayout header,String name,Runnable action){
        Button b=dockButton(header,name,action,36);
        b.setPadding(dp(9),0,dp(9),0);return b;
    }
    private String proofBadge(){int mode=Workspace.info(doc,1650);return mode==0?"":mode==1?"CMYK  ·  ":"Δ CMYK  ·  ";}
    private void syncDock(){
        if(!desktop)return;
        syncProperties();
        if(ring!=null)ring.sync();
        if(chips!=null)for(int i=0;i<5;i++)swatch(chips[i],Bridge.color(doc,10+i));
        if(roles!=null)for(int i=0;i<4;i++)swatch(roles[i],Workspace.info(doc,60+i));
        for(Button b:choices){
            boolean chosen=tool==Board.DRAW && tip==(Integer)b.getTag();
            b.setBackgroundColor(chosen?DeskStyle.SELECT:DeskStyle.PANEL);
            b.setTextColor(chosen?0xffddffff:TEXT);
        }
        opacityBar.setProgress(Math.round(opacity/2.55f)-1);
        int flow=Workspace.info(doc,44),smooth=Workspace.info(doc,43);
        flowBar.setProgress(flow>100?0:flow+1);smoothBar.setProgress(smooth>100?0:smooth+1);
        status.setText(proofBadge()+toolName()+"   ·   "+nibSize()+" px");
    }

    @Override public void onConfigurationChanged(Configuration configuration){
        super.onConfigurationChanged(configuration);
        if(doc!=0 && board!=null)workspace();
    }
    private void focus(boolean hide){
        if(!ready())return;
        focusMode=hide;
        workspace();
    }

    void meter(float scale,float force){
        drafting.painted();
        if(navigator!=null)navigator.postInvalidateOnAnimation();
        int z=Math.round(scale*100),p=Math.round(force*100);
        if(z==zoom && p==level)return;
        zoom=z;level=p;
        pressure.setText((p>0?(L10n.t("壓") + " ")+p+"%  ·  ":"")+z+"%");
    }
    void refresh(){
        if(board==null || doc==0)return;
        drafting.sync();
        if(!desktop){
            pen.setText(brushName(ink)+" ▾");
            pen.setSingleLine(true);pen.setMaxWidth(dp(rail?100:156));
            pen.setEllipsize(android.text.TextUtils.TruncateAt.END);
        }
        if(activeBrush!=null)activeBrush.setText(desktop?L10n.t("輔助工具   ▾"):brushName(tip)+"   ·   "+Math.round(opacity/2.55f)+"%");
        advanced.setText(compact?L10n.t("工作室"):tool>=8?(L10n.t("工作室 ·") + " ")+extraLabel:L10n.t("工作室 ▾"));
        advanced.setContentDescription(tool>=8?(L10n.t("工作室 ·") + " ")+extraLabel:L10n.t("工作室 · 進階工具"));
        highlight(advanced,tool>=8);
        if(tool<8)advanced.setTextColor(MINT);
        boolean glazing=tool==Board.DRAW && tip==3;
        if(glaze!=null){highlight(glaze,glazing);glaze.setSelected(glazing);}
        if(paletteGlaze!=null){
            paletteGlaze.setSelected(glazing);
            paletteGlaze.setTextColor(glazing?Color.WHITE:MINT);
            paletteGlaze.setBackgroundColor(glazing?DeskStyle.SELECT:DeskStyle.HEADER_BG);
        }
        highlight(pen,tool==Board.DRAW && tip!=2 && !glazing);
        highlight(eraser,tool==Board.DRAW && tip==2);
        highlight(move,tool==Board.MOVE);highlight(fill,tool==Board.BUCKET);
        highlight(pick,tool==Board.PICK);highlight(hand,tool==Board.PAN);
        boolean selecting=tool>=Board.RECT && tool<=Board.WAND;
        highlight(select,selecting);
        String selectionName=selecting?SELECT[tool-1]+" · "+COMBINE[Workspace.info(doc,40)]:
            Workspace.info(doc,16)!=0?L10n.t("選取 ✓"):L10n.t("選取");
        if(desktop)select.setContentDescription(selectionName);else select.setText(selectionName);
        enabled(undo,Bridge.info(doc,7)!=0);enabled(redo,Bridge.info(doc,8)!=0);
        String layerTitle=(mask()?(L10n.t("蒙版") + " "):(L10n.t("圖層") + " "))+(1+Bridge.info(doc,3));
        layer.setText(compact?(mask()?L10n.t("蒙版"):L10n.t("圖層")):layerTitle+" ▾");
        layer.setContentDescription(layerTitle);
        layer.setTextColor(mask()?0xffffcd7a:TEXT);
        if(eye!=null){
            String action=Bridge.info(doc,5)==0?L10n.t("顯示"):L10n.t("隱藏");
            if(desktop)eye.setContentDescription(action+L10n.t("圖層"));else eye.setText(action);
        }
        if(inks().transparent){
            if(checker==null)checker=Palette.checker(this);
            color.setBackground(checker);color.setTextColor(0xff111315);
            color.setContentDescription(L10n.t("調色")+" · "+L10n.t("透明色"));
        }else{
            swatch(color,Bridge.color(doc,1));
            color.setContentDescription(L10n.t("調色"));
        }
        if(!desktop){
            boolean correction=tool==Board.CLEAN;
            width.setMax(correction?255:511);
            width.setContentDescription(correction?L10n.t("修稿筆徑"):L10n.t("筆刷尺寸"));
            status.setContentDescription(correction?L10n.t("智慧清稿"):L10n.t("筆刷設定"));
        }
        width.setProgress(desktop?size-1:nibSize()-1);status.setText(proofBadge()+nibSize()+" px");syncDock();
    }
    void finishEdit(int gesture){
        if(gesture>=8){refreshWorkspace();return;}
        if(gesture==Board.PICK){
            inks().transparent=false;
            if(tool==Board.PICK)draw(ink);
        }
        if(gesture==Board.DRAW || gesture==Board.BUCKET || gesture==Board.MOVE)updatePreview();
        if(gesture>=Board.RECT && gesture<=Board.WAND || gesture==Board.MOVE)
            board.updateSelection();
        refresh();
        if(gesture!=Board.PICK && gesture!=Board.PAN)board.changed();
        else board.invalidate();
        files.schedule();
    }
    boolean command(int op,int arg){
        if(!ready())return false;
        if(op>=40 && op<=42)inspected=-100;
        boolean ok=op<10?Bridge.action(doc,op,arg):Workspace.action(doc,op,arg);
        if(ok){
            if(op<40)workspaceUpdated();
            else refresh();
        }else if(op<40)notice(L10n.t("目前的圖層或選取範圍無法執行此操作"));
        return ok;
    }
    private void mode(int next){tool=next;refresh();}
    private void draw(int selected){
        tip=selected;size=tip==2?eraserSize:inkSize;mode(Board.DRAW);
    }

    static class Slider implements SeekBar.OnSeekBarChangeListener {
        public void onStartTrackingTouch(SeekBar b){}
        public void onProgressChanged(SeekBar b,int n,boolean user){}
        public void onStopTrackingTouch(SeekBar b){}
    }
    interface Value {void set(int n);}
    void range(LinearLayout root,String title,int min,int max,int value,String unit,Value change){
        TextView caption=label(root,"");
        SeekBar slide=new SeekBar(this);
        slide.setMax(max-min);slide.setContentDescription(title);
        slide.setOnSeekBarChangeListener(new Slider(){
            public void onProgressChanged(SeekBar b,int n,boolean user){
                int current=n+min;
                caption.setText(title+"    "+(current==-1 && min==-1?L10n.t("預設"):current+unit));
            }
            public void onStopTrackingTouch(SeekBar b){if(ready())change.set(b.getProgress()+min);}
        });
        slide.setProgress(value-min);
        caption.setText(title+"    "+(value==-1 && min==-1?L10n.t("預設"):value+unit));
        root.addView(slide,-1,dp(43));
    }
    void options(LinearLayout root,String[] names,int selected,Value action){
        LinearLayout row=bar(root);Button[] all=new Button[names.length];
        for(int k=0;k<names.length;k++){
            final int i=k;
            all[k]=button(row,names[k],()->{
                action.set(i);
                for(int n=0;n<all.length;n++)highlight(all[n],n==i);
            });
            highlight(all[k],k==selected);
        }
    }
    AlertDialog.Builder dialog(String title,LinearLayout content){
        ScrollView scroll=new ScrollView(this);
        scroll.addView(content);
        return new AlertDialog.Builder(this).setTitle(title).setView(scroll);
    }
    private static final String[] ACTION_KEYS={"新增自訂筆刷…","複製筆刷…","匯入筆刷…","匯出筆刷…","筆刷編輯器…","刪除筆刷…"};
    private void brushCommands(){
        String[] labels=new String[ACTION_KEYS.length];
        for(int i=0;i<labels.length;i++)labels[i]=L10n.t(ACTION_KEYS[i]);
        new AlertDialog.Builder(this).setTitle(brushName(ink)).setItems(labels,(dlg,i)->brushCommand(i)).show();
    }
    private LinearLayout brushButtons(LinearLayout box,AlertDialog sheet){
        LinearLayout row=strip(box,sheet==null?34:46);
        int[] icons={DockIcon.PLUS,DockIcon.COPY,DockIcon.IMPORT,DockIcon.EXPORT,DockIcon.SETTINGS,DockIcon.DELETE};
        for(int i=0;i<icons.length;i++){
            int which=i;
            DockIcon button=glyph(row,icons[i],L10n.t(ACTION_KEYS[i]),()->{
                if(sheet!=null)sheet.dismiss();
                brushCommand(which);
            },32,32);
            button.setLayoutParams(new LinearLayout.LayoutParams(0,-1,1));
            button.setTooltipText(L10n.t(ACTION_KEYS[i]));
        }
        return row;
    }
    static String[] tipSources(){
        return new String[]{L10n.t("圓形"),L10n.t("扁頭"),L10n.t("榛形"),L10n.t("斜切"),
            L10n.t("從圖層建立筆尖")+" · "+L10n.t("自動"),L10n.t("透明度"),L10n.t("深色"),L10n.t("彩色")};
    }
    private void brushCommand(int op){
        if(!ready())return;
        int id=ink;
        long document=doc;
        if(op==2){files.choose(StudioFiles.BRUSH);return;}
        if(op==3){
            if(id<10 || (Workspace.info(doc,940+id)&4)==0)notice(L10n.t("這支筆刷無法匯出。"));
            else exportBrush(id);
            return;
        }
        if(op==4){if(tip!=ink)draw(ink);BrushEditor.show(this);return;}
        if(op==5){
            if(id<20 || id>=148){notice(L10n.t("內建筆刷請先複製再編輯副本。"));return;}
            new AlertDialog.Builder(this).setTitle(L10n.t("刪除筆刷…")).setMessage(brushName(id))
                .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("移除"),(d,i)->{
                    if(!ready() || doc!=document || !Workspace.action(doc,1307,id))return;
                    useInk(10);brushLibraryChanged();
                }).show();
            return;
        }
        LinearLayout fields=panel();
        EditText name=new EditText(this);name.setSingleLine(true);
        name.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(60)});
        name.setText(op==0?L10n.t("新筆刷"):brushName(id)+" "+L10n.t("副本"));
        name.setSelectAllOnFocus(true);fields.addView(name,-1,-2);
        Spinner choice=new Spinner(this);
        if(op==0){
            label(fields,L10n.t("筆尖形狀"));
            choice.setAdapter(new ArrayAdapter<String>(this,android.R.layout.simple_spinner_dropdown_item,tipSources()));
            fields.addView(choice,-1,dp(48));
        }
        AlertDialog form=new AlertDialog.Builder(this).setTitle(L10n.t(ACTION_KEYS[op])).setView(fields)
            .setNegativeButton(L10n.t("取消"),null).setPositiveButton(L10n.t("建立"),null).show();
        form.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!ready() || doc!=document)return;
            String text=name.getText().toString().trim();
            int arg=op==0?(choice.getSelectedItemPosition()+4)%8:id|(inkSize<<8)|(opacity<<20);
            if(text.isEmpty() || !Workspace.command(doc,op==0?944:949,arg,text)){
                notice(L10n.t(op==0 && arg<4?"請先選取有圖案的點陣圖層。":"無法加入筆刷，請確認檔案、名稱或可用空間。"));return;
            }
            form.dismiss();
            int next=19+Workspace.info(doc,17);
            applyEditedBrush(next,op==0?defaultSize(next):inkSize,op==0?255:opacity,curve);
            brushLibraryChanged();
            if(op==0)BrushEditor.show(this);
        });
    }
    void loadedBrushes(int previous){
        if(Workspace.info(doc,17)<=previous)return;
        useInk(20+previous);
        brushLibraryChanged();
    }
    private void brushes(){
        String[] names=new String[brushCount()];
        for(int i=0;i<names.length;i++)names[i]=brushName(tipId(i));
        LinearLayout box=panel();
        ListView list=new ListView(this);
        list.setChoiceMode(ListView.CHOICE_MODE_SINGLE);
        list.setAdapter(new ArrayAdapter<String>(this,android.R.layout.simple_list_item_single_choice,names));
        list.setItemChecked(brushIndex(ink),true);
        list.setSelection(brushIndex(ink));
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle(L10n.t("畫筆")).setView(box)
            .setNeutralButton(L10n.t("筆刷設定"),(d,n)->brushSettings())
            .setNegativeButton(L10n.t("取消"),null).create();
        brushButtons(box,dialog);
        box.addView(list,-1,Math.min(dp(350),getResources().getDisplayMetrics().heightPixels/2));
        list.setOnItemClickListener((p,v,i,id)->{useInk(tipId(i));dialog.dismiss();});
        list.setOnItemLongClickListener((p,v,i,id)->{useInk(tipId(i));dialog.dismiss();brushCommands();return true;});
        files.brushDrop(list,dialog);
        dialog.show();
    }
    void applyEditedBrush(int nextTip,int nextSize,int nextOpacity,int nextCurve){
        if(!ready())return;
        opacity=nextOpacity;curve=nextCurve;
        prefs.edit().putInt("curve",curve).apply();
        if(nextTip==2)eraserSize=nextSize;
        else{ink=nextTip;inkSize=nextSize;rememberBrush();}
        draw(nextTip);board.invalidate();rememberBrush();saveBrushLibrary();
    }
    void saveBrushLibrary(){if(library!=null && doc!=0)library.schedule();}
    void brushLibraryChanged(){
        if(doc==0 || board==null)return;
        if(ink>=20 && ink<148 && ink>=20+Workspace.info(doc,17)){ink=10;inkSize=defaultSize(ink);draw(ink);}
        saveBrushLibrary();workspace();
    }
    private int brushCount(){return INKS.length+3+Workspace.info(doc,17);}
    private int tipId(int index){return index<2?index:index<12?index+8:index<18?index+136:index<21?index-15:index-1;}
    private int brushIndex(int id){return id<2?id:id<6?id+15:id<20?id-8:id>=148?id-136:id+1;}
    private void favorites(){library.show();}
    void brushResets(){library.resets();}
    String brushName(int id){
        if(id==3)return L10n.t("藏色筆");
        if(id==4)return L10n.t("塗抹");
        if(id==5)return L10n.t("模糊");
        return id==2?L10n.t("橡皮擦"):id>=148&&id<=153?INKS[id-136]:id>=20?Workspace.brushName(doc,id):INKS[id>=10?id-8:id];
    }
    int defaultSize(int id){
        return id==2?28:id==3?48:id==4||id==5?36:id<10?12:Math.max(1,Math.min(512,Workspace.info(doc,490+id)));
    }
    private void rememberBrush(){
        if(doc==0)return;
        String key="global";
        SharedPreferences.Editor e=prefs.edit();
        e.putInt("pen."+key,ink).putInt("size."+key,inkSize)
            .putInt("eraser."+key,eraserSize).putInt("opacity."+key,opacity)
            .putInt("smooth."+key,Workspace.info(doc,43)).putInt("flow."+key,Workspace.info(doc,44));
        if(ink>=20 && ink<148)e.putString("import."+key,brushName(ink));
        else e.remove("import."+key);
        e.apply();
    }
    private void loadBrush(){
        // One brush preference. The numbered favourite shelves remain independent.
        String key="global";
        int base=13;
        int chosen=prefs.getInt("pen."+key,base);
        if(chosen<0 || chosen==2 || (chosen>5 && chosen<10) ||
            chosen>153 || chosen>=20 && chosen<148 && (chosen>=20+Workspace.info(doc,17)
                || !brushName(chosen).equals(prefs.getString("import."+key,""))))chosen=base;
        ink=chosen;
        inkSize=Math.max(1,Math.min(512,prefs.getInt("size."+key,defaultSize(ink))));
        eraserSize=Math.max(1,Math.min(512,prefs.getInt("eraser."+key,28)));
        opacity=Math.max(1,Math.min(255,prefs.getInt("opacity."+key,255)));
        int flow=prefs.getInt("flow."+key,101),smooth=prefs.getInt("smooth."+key,101);
        Workspace.action(doc,43,smooth>100?-1:smooth);
        Workspace.action(doc,44,flow>100?-1:flow);
        tip=ink;size=inkSize;
        tool=Board.DRAW;
    }
    void glazeBrush(){ if(ready())useInk(3); }
    private void useInk(int id){
        ink=id;inkSize=defaultSize(id);
        draw(id);rememberBrush();
    }
    void layoutSettings(){
        LinearLayout box=panel();
        AlertDialog[] layoutDialog=new AlertDialog[1];
        LinearLayout access=bar(box);
        button(access,L10n.t("快速存取"),()->{layoutDialog[0].dismiss();quickAccess();});
        button(access,L10n.t("自動動作"),()->{layoutDialog[0].dismiss();artist.macros();});
        button(access,L10n.t("切換文件…"),()->{layoutDialog[0].dismiss();files.documents();});
        button(access,L10n.t("常用筆刷"),()->{layoutDialog[0].dismiss();favorites();});
        button(access,L10n.t("指令面板"),()->{layoutDialog[0].dismiss();workspacePanel();});
        button(access,L10n.t("語言"),()->{layoutDialog[0].dismiss();L10n.choose(this);});
        button(access,L10n.t("導航器"),this::navigatorDialog);
        button(access,L10n.t("搜尋筆刷"),this::brushSearch);
        if(compact || !panels.visible("commands")){
            LinearLayout inputs=bar(box);
            button(inputs,L10n.t("筆壓"),this::pressureSettings);
            button(inputs,L10n.t("快捷鍵"),this::shortcuts);
            button(inputs,L10n.t("置中"),()->board.center());
        }
        label(box,L10n.t("工具盤位置"));
        int[] layout={layoutMode};
        options(box,LAYOUTS,layout[0],n->layout[0]=n);
        label(box,L10n.t("檢視畫布"));
        LinearLayout view=bar(box);
        button(view,L10n.t("鏡像"),()->board.changeView(1,0,true));
        button(view,L10n.t("左轉"),()->board.changeView(1,-15,false));
        button(view,L10n.t("右轉"),()->board.changeView(1,15,false));
        button(view,L10n.t("原寸"),()->board.changeView(0,0,false));
        button(view,L10n.t("置中"),()->board.center());
        boolean[] rotate={twist};
        options(box,new String[]{L10n.t("雙指平移縮放"),L10n.t("加上旋轉")},twist?1:0,n->rotate[0]=n==1);
        label(box,L10n.t("面板"));
        CheckBox[] panes=new CheckBox[panels.panels.length];
        LinearLayout pair=null;
        for(int i=0;i<panes.length;i++){
            if(i%2==0){pair=new LinearLayout(this);box.addView(pair,-1,-2);}
            CheckBox b=new CheckBox(this);b.setText(panels.titles[i]);b.setChecked(panels.shown[i]);
            b.setTextSize(13);b.setMinHeight(dp(46));
            pair.addView(b,new LinearLayout.LayoutParams(0,-2,1));panes[i]=b;
        }
        button(box,L10n.t("還原預設面板"),()->{
            for(int i=0;i<panes.length;i++)panes[i].setChecked(panels.defaults[i]);
        });
        presets(box,layoutDialog,layout,rotate,panes);
        layoutDialog[0]=dialog(L10n.t("工作區"),box).setPositiveButton(L10n.t("套用"),(d,n)->{
            if(!ready())return;
            boolean[] visible=new boolean[panes.length];
            for(int i=0;i<visible.length;i++)visible[i]=panes[i].isChecked();
            twist=rotate[0];prefs.edit().putBoolean("twist",twist).apply();
            applyWorkspace(layout[0],visible);
        }).setNeutralButton(L10n.t("專注模式"),(d,n)->focus(true)).setNegativeButton(L10n.t("取消"),null).show();
    }
    private void presets(LinearLayout box,AlertDialog[] dialog,int[] layout,boolean[] rotate,CheckBox[] panes){
        LinearLayout row=bar(box);
        button(row,L10n.t("儲存工作區…"),()->Artist.named(this,L10n.t("工作區名稱"),"",name->{
            String key="desktop."+name;
            int mask=0;
            for(int i=0;i<panes.length;i++)if(panes[i].isChecked())mask|=1<<i;
            String value=layout[0]+":"+mask+":"+(rotate[0]?1:0)+":"+keys.quickIds();
            Runnable save=()->prefs.edit().putString(key,value).apply();
            if(!prefs.contains(key))save.run();
            else new AlertDialog.Builder(this).setMessage(L10n.t("工作區已存在")+" · "+name)
                .setPositiveButton(L10n.t("覆寫"),(d,k)->save.run()).setNegativeButton(L10n.t("取消"),null).show();
            return true;
        }));
        button(row,L10n.t("管理工作區…"),()->{
            java.util.TreeSet<String> names=new java.util.TreeSet<>();
            for(String key:prefs.getAll().keySet())if(key.startsWith("desktop."))names.add(key.substring(8));
            if(names.isEmpty()){notice(L10n.t("請先儲存工作區"));return;}
            String[] all=names.toArray(new String[0]);
            new AlertDialog.Builder(this).setTitle(L10n.t("工作區")).setItems(all,(d,i)->{
                String key="desktop."+all[i];
                new AlertDialog.Builder(this).setTitle(all[i]).setPositiveButton(L10n.t("套用"),(q,k)->{
                    try{
                        String[] fields=prefs.getString(key,"").split(":",4);
                        if(fields.length!=4)return;
                        int position=Integer.parseInt(fields[0]),mask=Integer.parseInt(fields[1]);
                        if(position<0||position>=LAYOUTS.length||mask<0||!ready())return;
                        boolean[] shown=new boolean[panes.length];
                        for(int p=0;p<shown.length;p++)shown[p]=(mask&(1<<p))!=0;
                        twist=fields[2].equals("1");
                        prefs.edit().putBoolean("twist",twist).putString("quick.ids",fields[3]).apply();
                        dialog[0].dismiss();applyWorkspace(position,shown);
                    }catch(NumberFormatException invalid){notice(L10n.t("無法使用此設定"));}
                }).setNeutralButton(L10n.t("刪除"),(q,k)->prefs.edit().remove(key).apply())
                  .setNegativeButton(L10n.t("取消"),null).show();
            }).show();
        });
    }
    private void brushSettings(){
        LinearLayout box=panel();
        range(box,L10n.t("不透明度"),1,100,Math.max(1,Math.round(opacity/2.55f)),"%",
                n->opacity=Math.round(2.55f*n));
        int flow=Workspace.info(doc,44), smooth=Workspace.info(doc,43);
        range(box,L10n.t("流量"),-1,100,flow>100?-1:flow,"%",n->command(44,n));
        range(box,L10n.t("手震修正"),-1,100,smooth>100?-1:smooth,"%",n->command(43,n));
        dialog(L10n.t("筆刷設定"),box).setPositiveButton(L10n.t("完成"),(d,n)->refresh())
            .setNegativeButton(L10n.t("筆刷編輯器"),(d,n)->BrushEditor.show(this))
            .setNeutralButton(L10n.t("重設"),(d,i)->{command(43,-1);command(44,-1);opacity=255;}).show();
    }
    void findCommand(){editorActions.open("");}
    void pickProfile(boolean proof){files.profile(proof);}
    private void pressureSettings(){
        LinearLayout box=panel();
        button(box,L10n.t("開始學習…"),guide::show);
        button(box,L10n.t("特殊鍵與觸控圈"),guide.signals::show);
        options(box,new String[]{L10n.t("手寫筆＋手指"),L10n.t("僅手寫筆")},penOnly?1:0,n->{
            penOnly=n==1;prefs.edit().putBoolean("penOnly",penOnly).apply();
        });
        label(box,L10n.t("兩種模式都能用雙指平移、縮放。"));
        label(box,L10n.t("筆壓曲線"));
        options(box,CURVES,curve,n->{curve=n;prefs.edit().putInt("curve",n).apply();});
        label(box,L10n.t("手寫筆第一側鍵"));
        options(box,BARRELS,barrel,n->{barrel=n;prefs.edit().putInt("barrel",n).apply();});
        label(box,L10n.t("手寫筆第二側鍵"));
        options(box,BARRELS,barrel2,n->{barrel2=n;prefs.edit().putInt("barrel2",n).apply();});
        dialog(L10n.t("輸入"),box).setPositiveButton(L10n.t("完成"),null).show();
    }

    private static final int ICON=52;
    private final java.nio.ByteBuffer iconBytes=java.nio.ByteBuffer.allocateDirect(ICON*ICON*4);
    private void inspector(LinearLayout body){
        LinearLayout panel=panel();
        panel.setBackgroundColor(BAR);
        body.addView(panel,layoutMode==3?0:-1,new LinearLayout.LayoutParams(dp(222),-1));
        activeBrush=button(panel,L10n.t("筆刷設定"),this::brushSettings);
        activeBrush.getLayoutParams().width=-1;
        activeBrush.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
        activeBrush.setSingleLine(true);
        activeBrush.setEllipsize(android.text.TextUtils.TruncateAt.END);
        int index=0;
        LinearLayout quick=null;
        for(int id:QUICK_PENS){
            if(index++%2==0){
                quick=new LinearLayout(this);
                panel.addView(quick,-1,dp(44));
            }
            Button preset=button(quick,brushName(id),()->useInk(id));
            preset.setPadding(0,0,0,0);
            preset.setSingleLine(true);
            preset.setAutoSizeTextTypeUniformWithConfiguration(10,14,1,android.util.TypedValue.COMPLEX_UNIT_SP);
            preset.setLayoutParams(new LinearLayout.LayoutParams(0,dp(44),1));
        }
        activeLayer=label(panel,L10n.t("圖層"));activeLayer.setTextColor(MINT);
        activeLayer.setSingleLine(true);
        activeLayer.setOnClickListener(v->{if(ready())layers();});
        LinearLayout edits=bar(panel);
        button(edits,L10n.t("新增"),()->command(10,0));
        button(edits,L10n.t("複製"),()->command(11,0));
        button(edits,"↑",()->command(13,0)).setContentDescription(L10n.t("上移圖層"));
        button(edits,"↓",()->command(14,0)).setContentDescription(L10n.t("下移圖層"));
        button(edits,L10n.t("屬性"),this::layers);
        layerOpacity=new SeekBar(this);layerOpacity.setMax(255);
        layerOpacity.setContentDescription(L10n.t("圖層不透明度"));
        layerOpacity.setOnSeekBarChangeListener(new Slider(){
            public void onProgressChanged(SeekBar bar,int amount,boolean user){
                if(user)activeLayer.setText((L10n.t("不透明度") + "　")+Math.round(amount/2.55f)+"%");
            }
            public void onStopTrackingTouch(SeekBar bar){
                if(!command(15,bar.getProgress()))syncLayers();
            }
        });
        panel.addView(layerOpacity,-1,dp(44));
        ScrollView scroll=new ScrollView(this);
        panel.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        layerStack=new LinearLayout(this);
        layerStack.setOrientation(LinearLayout.VERTICAL);scroll.addView(layerStack,-1,-2);
    }
    private Bitmap thumbnail(int index){
        iconBytes.clear();
        if(!Workspace.thumbnail(doc,index,iconBytes,ICON))return null;
        Bitmap image=Bitmap.createBitmap(ICON,ICON,Bitmap.Config.ARGB_8888);
        iconBytes.rewind();image.copyPixelsFromBuffer(iconBytes);
        return image;
    }
    private void updatePreview(){
        if(layerStack==null)return;
        int index=Bridge.info(doc,3);
        View row=layerStack.getChildAt(layerStack.getChildCount()-1-index);
        if(row instanceof LinearLayout){
            ImageView thumb=(ImageView)((LinearLayout)row).getChildAt(0);
            thumb.setImageBitmap(thumbnail(index));
        }
    }
    private boolean mask(){return Workspace.info(doc,212)==1;}
    private String layerHeading(int index,int total){
        String target=mask()?L10n.t("蒙版"):Workspace.info(doc,260)==1?L10n.t("向量"):L10n.t("圖層");
        return target+" "+(index+1)+" / "+total;
    }
    private void syncLayers(){
        if(layerStack==null || doc==0)return;
        int total=Bridge.info(doc,2),current=Bridge.info(doc,3);
        int alpha=Workspace.info(doc,10);
        activeLayer.setText(layerHeading(current,total)+"　"+Math.round(alpha/2.55f)+"%");
        if(blendButton!=null)blendButton.setText(blendTitle());
        layerOpacity.setProgress(alpha);
        layerOpacity.setEnabled(Workspace.info(doc,12)==0);
        layerStack.removeAllViews();
        for(int i=total-1;i>=0;i--)layerRow(layerStack,i,current,null);
    }
    private static final int[] LAYER_TAGS={0,0xffe75c63,0xffef9344,0xffe8c746,0xff59b973,0xff40b8bf,
            0xff5890e8,0xffac77db,0xff999da5};
    private void toggleLayerSelection(int i,AlertDialog dialog){
        if(!ready()||!Workspace.action(doc,1601,i))return;
        refreshWorkspace();
        if(dialog!=null){dialog.dismiss();layers();}
    }
    private void layerRow(LinearLayout list,int i,int active,AlertDialog dialog){
        int state=Workspace.layerState(doc,i);
        String name=Workspace.layerName(doc,i);
        if(name==null || name.isEmpty())name=(L10n.t("圖層") + " ")+(i+1);
        LinearLayout row=new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        boolean selected=(state&128)!=0;
        row.setBackgroundColor(i==active?DeskStyle.SELECT:selected?0xff344750:BAR);
        row.setSelected(selected);
        row.setOnLongClickListener(v->{toggleLayerSelection(i,dialog);return true;});
        row.setPadding(dp(5),dp(3),dp(5),dp(3));
        String detail=(state&1)==0?(L10n.t("隱藏") + "　"):"";
        if((state&2)!=0)detail+=(L10n.t("鎖定") + "　");
        if((state&4)!=0)detail+=(L10n.t("鎖透明") + "　");
        if((state&8)!=0)detail+=(L10n.t("參照") + "　");
        if((state&16)!=0)detail+=(L10n.t("剪裁") + "　");
        if((state&32)!=0)detail+="▸ ";
        if((state&64)!=0)detail+="◇ ";
        if((state&(1<<20))!=0)detail+="◩ ";
        if((state&(1<<22))!=0)detail+="fx ";
        if(i==active && mask())detail+=(L10n.t("蒙版") + "　");
        ImageView thumb=new ImageView(this);
        thumb.setImageBitmap(thumbnail(i));
        thumb.setAlpha((state&1)==0?0.4f:1f);
        boolean dense=desktop && dialog==null;
        row.addView(thumb,dp(dense?32:42),dp(dense?32:42));
        LinearLayout text=new LinearLayout(this);text.setOrientation(LinearLayout.VERTICAL);
        text.setPadding(dp(9),0,0,0);
        TextView title=new TextView(this);title.setText((i+1)+"   "+name);title.setTextSize(dense?12:14);
        int label=state>>16&15;
        title.setTextColor(label>0&&label<LAYER_TAGS.length?LAYER_TAGS[label]:selected?MINT:TEXT);
        TextView meta=new TextView(this);meta.setText(detail+Math.round((state>>8&255)/2.55f)+"%");
        meta.setTextSize(dense?10:12);meta.setTextColor(DIM);
        for(TextView v:new TextView[]{title,meta}){
            v.setSingleLine(true);v.setEllipsize(android.text.TextUtils.TruncateAt.END);text.addView(v);
        }
        row.addView(text,new LinearLayout.LayoutParams(0,-2,1));
        if(!dense||Workspace.info(doc,1600)>1){
            CheckBox box=new CheckBox(this);box.setChecked(selected);
            box.setContentDescription(L10n.t("多選")+"  "+name);
            box.setOnClickListener(v->toggleLayerSelection(i,dialog));
            row.addView(box,dp(dense?36:46),dp(dense?40:46));
        }
        row.setMinimumHeight(dp(dense?40:54));row.setFocusable(true);
        row.setOnClickListener(v->{
            if(!ready())return;
            if(i==active&&Workspace.info(doc,1600)>1){
                Workspace.action(doc,1600,0);refreshWorkspace();if(dialog!=null)dialog.dismiss();return;
            }
            if(i==active && dialog==null && Workspace.info(doc,1662)==0){layers();return;}
            if(i!=active&&!command(4,i))return;
            if(dialog!=null)dialog.dismiss();
            if(Workspace.info(doc,1662)!=0)drafting.begin(true);
        });
        list.addView(row,-1,-2);
        if(dialog==null && i==active){
            row.addOnLayoutChangeListener(new View.OnLayoutChangeListener(){
                public void onLayoutChange(View v,int l,int t,int r,int b,int ol,int ot,int or,int ob){
                    if(b<=t)return;
                    v.removeOnLayoutChangeListener(this);
                    v.post(()->{
                        if(v.getParent()!=list || list!=layerStack || !(list.getParent() instanceof ScrollView))return;
                        ScrollView sc=(ScrollView)list.getParent();
                        int y=sc.getScrollY();
                        if(t<y || b>y+sc.getHeight())
                            sc.scrollTo(0,Math.max(0,(t+b-sc.getHeight())/2));
                    });
                }
            });
        }
    }
    private String blendTitle(){
        int pick=Workspace.info(doc,15);
        String name=blends!=null && pick>=0 && pick<blends.length ? blends[pick] : L10n.t("其他");
        return L10n.t("混合模式")+"　"+name+" ▾";
    }
    private Button blendSelector(LinearLayout parent,int height){
        Button b=dockButton(parent,blendTitle(),()->{},height);
        b.getLayoutParams().width=-1;
        b.setSingleLine(true);b.setEllipsize(android.text.TextUtils.TruncateAt.END);
        b.setBackgroundColor(DeskStyle.FIELD);
        b.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
        b.setOnClickListener(v->{
            if(!ready() || blends==null || blends.length==0)return;
            String[] choices=blends.length==29 && Workspace.info(doc,200)==0
                ? java.util.Arrays.copyOf(blends,28) : blends;
            int pick=Workspace.info(doc,15);
            new AlertDialog.Builder(this).setTitle(L10n.t("混合模式"))
                .setSingleChoiceItems(choices,pick>=0 && pick<choices.length?pick:-1,(dialog,index)->{
                    if(index!=pick)command(30,index);
                    b.setText(blendTitle());
                    dialog.dismiss();
                }).setNegativeButton(L10n.t("取消"),null).show();
        });
        return b;
    }
    private void layers(){
        int total=Bridge.info(doc,2), current=Bridge.info(doc,3);
        LinearLayout box=panel();
        LinearLayout actions=bar(box);
        AlertDialog d=dialog(layerHeading(current,total),box).setPositiveButton(L10n.t("完成"),null).create();
        LinearLayout group=bar(box);
        button(group,L10n.t("圖層多選")+"  "+Workspace.info(doc,1600),()->{d.dismiss();editorActions.open("multi");});
        button(group,L10n.t("批次編輯圖層"),()->{d.dismiss();editorActions.open("batch");});
        button(group,L10n.t("圖層效果"),()->{d.dismiss();editorActions.open("style");});
        button(actions,Bridge.info(doc,5)==0?L10n.t("顯示"):L10n.t("隱藏"),()->{if(command(5,0))d.dismiss();});
        String[] edits={L10n.t("新增"),L10n.t("複製"),L10n.t("上移"),L10n.t("下移"),L10n.t("刪除"),L10n.t("清除")};
        int[] ops={10,11,13,14,12,6};
        for(int k=0;k<edits.length;k++){
            final int op=ops[k]; String name=edits[k];
            Button b=button(actions,name,()->{
                if(op==12 || op==6){
                    new AlertDialog.Builder(this).setMessage(name+L10n.t("目前圖層？"))
                        .setNegativeButton(L10n.t("取消"),null)
                        .setPositiveButton(name,(q,n)->{if(command(op,0))d.dismiss();}).show();
                }else if(command(op,0)){d.dismiss();layers();}
            });
            if(op==12)enabled(b,total>1);
            if(op==10 || op==11)enabled(b,total+(op==11?Workspace.info(doc,18):1)<=MemoryBudget.layers());
        }
        range(box,L10n.t("圖層不透明度"),0,100,Math.round(Workspace.info(doc,10)/2.55f),"%",
                p->command(15,Math.round(2.55f*p)));
        blendSelector(box,46);
        LinearLayout flags=bar(box);
        String[] captions={L10n.t("鎖透明"),L10n.t("鎖定"),L10n.t("參照"),L10n.t("剪裁")};
        for(int k=0;k<captions.length;k++){
            final int i=k;
            Button b=button(flags,captions[k],()->{if(command(16+i,0)){d.dismiss();layers();}});
            highlight(b,Workspace.info(doc,11+k)!=0);
        }
        if(Workspace.info(doc,210)==1){
            Button target=button(flags,mask()?L10n.t("編輯圖層"):L10n.t("編輯蒙版"),()->{
                if(Workspace.action(doc,212,0)){d.dismiss();refreshWorkspace();}
            });
            highlight(target,mask());
        }
        for(int i=total-1;i>=0;i--)layerRow(box,i,current,d);
        d.show();
    }
    private void referenceOptions(LinearLayout box){
        label(box,L10n.t("取樣來源"));
        options(box,Workspace.labels(doc,42),Workspace.info(doc,42),n->command(42,n));
        range(box,L10n.t("顏色容許值"),0,255,Workspace.info(doc,41),"",n->command(41,n));
    }
    private void sampling(int operation){
        LinearLayout box=panel();
        referenceOptions(box);
        dialog(operation==Board.BUCKET?L10n.t("填色"):L10n.t("魔術棒"),box)
            .setPositiveButton(L10n.t("使用"),(d,n)->mode(operation)).show();
    }

    private void selection(){
        LinearLayout box=panel();
        AlertDialog d=dialog(L10n.t("選取"),box).setPositiveButton(L10n.t("完成"),null).create();
        options(box,COMBINE,Workspace.info(doc,40),n->command(40,n));
        label(box,L10n.t("選取工具"));
        options(box,SELECT,tool-1,n->{d.dismiss();if(n==3)sampling(Board.WAND);else mode(n+1);});
        LinearLayout commands=bar(box);
        boolean selected=Workspace.info(doc,16)!=0;
        String[] types={L10n.t("取消選取"),L10n.t("全選"),L10n.t("反轉"),L10n.t("填滿選區")};
        int[] ops={20,21,22,25};
        for(int i=0;i<ops.length;i++){
            final int op=ops[i];
            Button b=button(commands,types[i],()->{if(command(op,0))d.dismiss();});
            enabled(b,selected || op==21);
        }
        if(selected){
            LinearLayout edges=bar(box);
            button(edges,L10n.t("擴大／縮小"),()->{d.dismiss();adjust(L10n.t("選區擴縮"),23,-32,32,1," px");});
            button(edges,L10n.t("羽化"),()->{d.dismiss();adjust(L10n.t("羽化"),24,1,32,3," px");});
        }
        d.show();
    }
    private void adjust(String name,int op,int min,int max,int initial,String unit){
        LinearLayout box=panel();int[] value={initial};
        range(box,name,min,max,initial,unit,n->value[0]=n);
        dialog(name,box).setNegativeButton(L10n.t("取消"),null)
            .setPositiveButton(L10n.t("套用"),(d,n)->command(op,value[0])).show();
    }
    private void transform(){
        new AlertDialog.Builder(this).setTitle(Workspace.info(doc,16)==0?L10n.t("變形圖層"):L10n.t("變形選區"))
            .setItems(new String[]{L10n.t("拖曳移動"),L10n.t("水平翻轉"),L10n.t("垂直翻轉"),L10n.t("旋轉…"),L10n.t("縮放…")},(d,n)->{
                if(n==0)mode(Board.MOVE);
                if(n==1 || n==2)command(25+n,0);
                if(n==3)adjust(L10n.t("旋轉"),28,-180,180,0,"°");
                if(n==4)adjust(L10n.t("縮放"),29,10,300,100,"%");
            }).show();
    }
    void shortcuts(){keys.show();}
    void quickAccess(){keys.quick();}
    private void configureKeys(){
        keys=new StudioKeys(this,prefs);
        keys.add("documents",L10n.t("切換文件…"),0,files::documents);
        keys.add("nextDoc",L10n.t("下一份文件"),StudioKeys.CTRL|KeyEvent.KEYCODE_TAB,()->files.cycle(1));
        keys.add("prevDoc",L10n.t("上一份文件"),StudioKeys.CTRL|StudioKeys.SHIFT|KeyEvent.KEYCODE_TAB,()->files.cycle(-1));

        keys.add("undo",L10n.t("復原"),StudioKeys.CTRL|KeyEvent.KEYCODE_Z,()->command(2,0));
        keys.add("redo",L10n.t("重做"),StudioKeys.CTRL|KeyEvent.KEYCODE_Y,()->command(3,0));
        keys.add("redo2",L10n.t("重做"),StudioKeys.CTRL|StudioKeys.SHIFT|KeyEvent.KEYCODE_Z,()->command(3,0));
        keys.add("open",L10n.t("開啟副本"),StudioKeys.CTRL|KeyEvent.KEYCODE_O,()->files.choose(StudioFiles.IMPORT));
        keys.add("new",L10n.t("新增畫布"),StudioKeys.CTRL|KeyEvent.KEYCODE_N,()->files.create());
        keys.add("save",L10n.t("另存 IRSP"),StudioKeys.CTRL|KeyEvent.KEYCODE_S,()->files.choose(StudioFiles.IRSP));
        keys.add("png",L10n.t("匯出 PNG"),StudioKeys.CTRL|StudioKeys.SHIFT|KeyEvent.KEYCODE_S,()->files.choose(StudioFiles.PNG));
        keys.add("history",L10n.t("歷史版本"),StudioKeys.CTRL|StudioKeys.ALT|KeyEvent.KEYCODE_O,()->files.history());
        keys.add("checkpoint",L10n.t("儲存歷史版本"),StudioKeys.CTRL|StudioKeys.ALT|KeyEvent.KEYCODE_S,()->files.extra(13));
        keys.add("layer",L10n.t("新增圖層"),StudioKeys.CTRL|StudioKeys.SHIFT|KeyEvent.KEYCODE_N,()->command(10,0));
        keys.add("clone",L10n.t("複製圖層"),StudioKeys.CTRL|KeyEvent.KEYCODE_J,()->command(11,0));
        keys.add("all",L10n.t("全選"),StudioKeys.CTRL|KeyEvent.KEYCODE_A,()->command(21,0));
        keys.add("none",L10n.t("取消選取"),StudioKeys.CTRL|KeyEvent.KEYCODE_D,()->command(20,0));
        keys.add("invert",L10n.t("反轉選區"),StudioKeys.CTRL|StudioKeys.SHIFT|KeyEvent.KEYCODE_I,()->command(22,0));
        keys.add("cut",L10n.t("剪下"),StudioKeys.CTRL|KeyEvent.KEYCODE_X,()->clipboardCommand(232));
        keys.add("copy",L10n.t("複製"),StudioKeys.CTRL|KeyEvent.KEYCODE_C,()->clipboardCommand(230));
        keys.add("paste",L10n.t("貼上為新層"),StudioKeys.CTRL|KeyEvent.KEYCODE_V,()->clipboardCommand(233));
        keys.add("switchInk",L10n.t("前景色／背景色"),KeyEvent.KEYCODE_X,()->{
            inks().select(doc,1-inks().selected);refresh();
        });
        keys.add("clearInk",L10n.t("透明色"),KeyEvent.KEYCODE_C,()->{
            inks().select(doc,2);refresh();
        });
        keys.add("ink",L10n.t("G 筆"),KeyEvent.KEYCODE_P,()->useInk(10));
        keys.add("pencil",L10n.t("2B 鉛筆"),KeyEvent.KEYCODE_N,()->useInk(13));
        keys.add("water",L10n.t("濕潤水彩"),KeyEvent.KEYCODE_B,()->useInk(17));
        keys.add("eraser",L10n.t("橡皮擦"),KeyEvent.KEYCODE_E,()->draw(2));
        keys.add("bucket",L10n.t("填色"),KeyEvent.KEYCODE_G,()->mode(Board.BUCKET));
        keys.add("move",L10n.t("移動"),KeyEvent.KEYCODE_K,()->mode(Board.MOVE));
        keys.add("dropper",L10n.t("滴管"),KeyEvent.KEYCODE_I,()->mode(Board.PICK));
        keys.add("wand",L10n.t("魔術棒"),KeyEvent.KEYCODE_W,()->mode(Board.WAND));
        keys.add("rect",L10n.t("矩形"),KeyEvent.KEYCODE_M,()->mode(Board.RECT));
        keys.add("lasso",L10n.t("套索"),KeyEvent.KEYCODE_L,()->mode(Board.LASSO));
        keys.add("transform",L10n.t("變形"),StudioKeys.CTRL|KeyEvent.KEYCODE_T,()->transform());
        keys.add("focus",L10n.t("專注模式"),KeyEvent.KEYCODE_TAB,()->focus(!focusMode));
        keys.add("mirror",L10n.t("鏡像"),KeyEvent.KEYCODE_F,()->board.changeView(1,0,true));
        keys.add("fit",L10n.t("置中"),StudioKeys.CTRL|KeyEvent.KEYCODE_0,()->board.center());
        keys.add("actual",L10n.t("原寸"),StudioKeys.CTRL|KeyEvent.KEYCODE_1,()->board.changeView(0,0,false));
        keys.add("decrease",L10n.t("縮小筆徑"),KeyEvent.KEYCODE_LEFT_BRACKET,true,()->stepSize(-1));
        keys.add("increase",L10n.t("放大筆徑"),KeyEvent.KEYCODE_RIGHT_BRACKET,true,()->stepSize(1));
        keys.add("zoomIn",L10n.t("放大"),KeyEvent.KEYCODE_EQUALS,true,()->board.changeView(1.2f,0,false));
        keys.add("zoomOut",L10n.t("縮小"),KeyEvent.KEYCODE_MINUS,true,()->board.changeView(1/1.2f,0,false));
        keys.add("zoomPlus",L10n.t("放大")+"  2",StudioKeys.CTRL|KeyEvent.KEYCODE_EQUALS,true,
            ()->board.changeView((float)Math.exp(.15*guide.zoom/100),0,false));
        keys.add("zoomMinus",L10n.t("縮小")+"  2",StudioKeys.CTRL|KeyEvent.KEYCODE_MINUS,true,
            ()->board.changeView((float)Math.exp(-.15*guide.zoom/100),0,false));
        int left=KeyEvent.keyCodeFromString("KEYCODE_F14"),right=KeyEvent.keyCodeFromString("KEYCODE_F13");
        keys.add("turn-left",L10n.t("逆時針旋轉"),left>0?StudioKeys.ALT|left:0,true,
            ()->board.changeView(1,5f*(guide.invertTurn?1:-1)*guide.rotation/100,false));
        keys.add("turn-right",L10n.t("順時針旋轉"),right>0?StudioKeys.ALT|right:0,true,
            ()->board.changeView(1,5f*(guide.invertTurn?-1:1)*guide.rotation/100,false));
        keys.add("guide",L10n.t("開始學習…"),0,guide::show);
        keys.add("panel",L10n.t("指令面板"),StudioKeys.CTRL|StudioKeys.SHIFT|KeyEvent.KEYCODE_P,()->workspacePanel());
        keys.add("workspace",L10n.t("工作區"),KeyEvent.KEYCODE_F6,this::layoutSettings);
        keys.add("color",L10n.t("調色"),KeyEvent.KEYCODE_F7,()->new Palette(this).show());
        keys.add("tools",L10n.t("工作室"),KeyEvent.KEYCODE_F8,()->StudioTools.show(this));
        keys.add("layers",L10n.t("圖層"),KeyEvent.KEYCODE_F9,()->layers());
        keys.add("keys",L10n.t("快捷鍵"),StudioKeys.CTRL|KeyEvent.KEYCODE_K,()->shortcuts());
        keys.add("glaze",L10n.t("藏色筆"),0,()->useInk(3));
        keys.add("smudge",L10n.t("塗抹"),0,()->useInk(4));
        keys.add("blur",L10n.t("模糊"),0,()->useInk(5));
        keys.add("figure",L10n.t("人偶"),0,this::openFigure);
        keys.add("pens",L10n.t("筆刷編輯器"),0,()->BrushEditor.show(this));
        keys.add("favorites",L10n.t("常用筆刷"),0,()->favorites());
        keys.add("find",L10n.t("搜尋指令"),StudioKeys.CTRL|KeyEvent.KEYCODE_SLASH,()->editorActions.open(""));
        keys.add("pages",L10n.t("頁面"),0,()->editorActions.open("pages"));
        keys.add("budgets",L10n.t("參考庫與記憶體"),0,artist::resources);
        keys.add("glazeLayer",L10n.t("藏色圖層"),0,artist::glaze);
        keys.add("comps",L10n.t("圖層構圖"),0,artist::comps);
        keys.add("actions",L10n.t("自動動作"),0,artist::macros);
        keys.add("second",L10n.t("第二檢視"),0,drafting::secondView);
        keys.add("ref",L10n.t("參考圖片"),0,()->files.extra(14));
        keys.add("mid",L10n.t("中間色"),0,()->artist.grid(false,this::refresh));
        keys.add("near",L10n.t("近似色"),0,()->artist.grid(true,this::refresh));
        keys.add("mix",L10n.t("色彩混合"),0,()->artist.mix(this::refresh));
        editorActions.shortcuts(keys);
    }
    private void stepSize(int direction){
        if(tool==Board.CLEAN){
            int diameter=nibSize();
            correctionSetting(379,Math.max(1,Math.min(256,diameter+direction*Math.max(1,Math.round(diameter/10f)))));
            return;
        }
        size=Math.max(1,Math.min(512,size+direction*Math.max(1,Math.round(size/10f))));
        if(tip==2)eraserSize=size;else{inkSize=size;rememberBrush();}
        refresh();board.invalidate();
    }
    @Override public boolean dispatchTouchEvent(MotionEvent event){
        if(drafting!=null && drafting.active() && event.getActionMasked()==MotionEvent.ACTION_DOWN
                && !drafting.owns(event)){
            if(board.busy())return true;
            if(DraftDesk.hit(undo,event)||DraftDesk.hit(redo,event)){
                drafting.edit(DraftDesk.hit(undo,event)?704:705,0);return true;
            }
            if(DraftDesk.hit(pen,event)){drafting.accept();return true;}
            if(DraftDesk.hit(eraser,event)){
                if(drafting.accept())draw(2);
                return true;
            }
            if(choices!=null)for(Button b:choices)if(DraftDesk.hit(b,event)){
                if(drafting.accept())useInk((Integer)b.getTag());
                return true;
            }
            if(drafting.tryBrush(event))return true;
            notice(L10n.t("套用並回畫筆"));return true;
        }
        return super.dispatchTouchEvent(event);
    }
    @Override public void onBackPressed(){
        if(drafting!=null && drafting.active()){drafting.cancel();return;}
        super.onBackPressed();
    }
    @Override public boolean dispatchKeyEvent(KeyEvent e){
        if(board==null || doc==0)return super.dispatchKeyEvent(e);
        int key=e.getKeyCode();boolean down=e.getAction()==KeyEvent.ACTION_DOWN;
        if(e.getAction()==KeyEvent.ACTION_UP){
            if(key==KeyEvent.KEYCODE_SPACE)space=false;
            if(key==KeyEvent.KEYCODE_ALT_LEFT || key==KeyEvent.KEYCODE_ALT_RIGHT)alt=false;
            if(key==KeyEvent.KEYCODE_SHIFT_LEFT || key==KeyEvent.KEYCODE_SHIFT_RIGHT)shift=false;
            if(held.get(key)){held.delete(key);return true;}
        }
        if(!down || loading || getCurrentFocus() instanceof EditText)return super.dispatchKeyEvent(e);
        if(drafting.active() && key!=KeyEvent.KEYCODE_SPACE){
            if(drafting.key(e)){held.put(key,true);return true;}
            return super.dispatchKeyEvent(e);
        }
        if(key==KeyEvent.KEYCODE_ESCAPE){
            if(board.busy())board.cancel();
            else if(focusMode)focus(false);
            else if(tool!=Board.DRAW)draw(ink);
            else if(Workspace.info(doc,16)!=0)command(20,0);
            return true;
        }
        if(key==KeyEvent.KEYCODE_SPACE){space=true;held.put(key,true);return true;}
        if(key==KeyEvent.KEYCODE_ALT_LEFT || key==KeyEvent.KEYCODE_ALT_RIGHT)alt=true;
        if(key==KeyEvent.KEYCODE_SHIFT_LEFT || key==KeyEvent.KEYCODE_SHIFT_RIGHT)shift=true;
        if(ready() && (guide.signals.key(e)||keys.dispatch(e))){held.put(key,true);return true;}
        if(held.get(key))return true;
        return super.dispatchKeyEvent(e);
    }
    @Override protected void onActivityResult(int request,int result,Intent data){
        super.onActivityResult(request,result,data);
        if(files!=null)files.result(request,result,data);
    }
    @Override public void onWindowFocusChanged(boolean focus){
        super.onWindowFocusChanged(focus);
        if(!focus){
            held.clear();space=alt=shift=false;
            if(board!=null)board.cancel();
        }
    }
    @Override protected void onPause(){
        super.onPause();if(board!=null){board.cancel();rememberBrush();library.flush();files.flush();}
    }
    @Override protected void onDestroy(){
        if(drafting!=null)drafting.reset();
        if(files!=null)files.stop();
        if(board!=null){board.cancel();library.flush();board.release();}
        if(doc!=0){Bridge.drop(doc);doc=0;}
        super.onDestroy();
    }
}
