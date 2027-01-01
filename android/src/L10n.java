package studio.irism.experimental;

import android.app.Application;
import android.app.AlertDialog;
import java.io.*;
import java.util.*;
import java.nio.charset.StandardCharsets;

public final class L10n extends Application {
    static final String[] NAMES={"繁體中文","日本語","English","简体中文","한국어"};
    private static final Map<String,String[]> TABLE=new HashMap<>();
    private static int column;
    public void onCreate(){
        super.onCreate();
        Workspace.locale=L10n::current;
        Workspace.menuLabels=WorkspacePanel::labels;
        try(BufferedReader r=new BufferedReader(new InputStreamReader(getAssets().open("lab-ui.tsv"),StandardCharsets.UTF_8))){
            for(String s;(s=r.readLine())!=null;){
                String[] row=s.split("\t",-1);
                if(row.length==5)TABLE.put(row[0],row);
            }
        }catch(IOException e){android.util.Log.e("Irism","Missing UI dictionary");}
        Locale l=getResources().getConfiguration().getLocales().get(0);
        String lang=l.getLanguage();
        int system="ja".equals(lang)?1:"ko".equals(lang)?4:"zh".equals(lang)?
            ("Hans".equals(l.getScript())||"CN".equals(l.getCountry())||"SG".equals(l.getCountry())?3:0):2;
        column=getSharedPreferences("hand",0).getInt("uiLanguage",system);
        if(column<0||column>=5)column=system;
    }
    static String lookup(int n,String key){
        if(n<=0||n>=5)return key;
        int l=0,h=key.length();
        while(l<h && Character.isWhitespace(key.charAt(l)))l++;
        while(l<h && Character.isWhitespace(key.charAt(h-1)))h--;
        String term=key.substring(l,h);
        String[] row=TABLE.get(term);
        if(row==null||row[n].isEmpty())return key;
        return key.substring(0,l)+row[n]+key.substring(h);
    }
    static String t(String key){return lookup(column,key);}
    static int current(){return column;}
    static String compactLayout(){return new String[]{"工作區","配置","Layout","工作区","배치"}[column];}
    static void choose(Studio app){
        new AlertDialog.Builder(app).setTitle("Language · 言語").setSingleChoiceItems(NAMES,column,(d,n)->{
            d.dismiss(); if(n!=column)app.changeLanguage(()->{
                app.getSharedPreferences("hand",0).edit().putInt("uiLanguage",n).apply();
                column=n;app.recreate();
            });
        }).setNegativeButton(android.R.string.cancel,null).show();
    }
}
