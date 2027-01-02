package studio.irism.experimental;

// Locale-sensitive labels and joint bounds come from the shared figure editor.
final class PoseRunner {
    private PoseRunner(){}

    private static final class Catalog {
        static int locale=-1;
        static org.json.JSONObject cache;
        static synchronized org.json.JSONObject data(){
            int requested=Workspace.locale.getAsInt();
            if(cache==null||locale!=requested){cache=load();locale=requested;}
            return cache;
        }
        static org.json.JSONObject load(){
            try{return new org.json.JSONObject(Workspace.poseSchema());}
            catch(Exception e){return new org.json.JSONObject();}
        }
        static org.json.JSONArray list(String key,int op){
            org.json.JSONObject values=data().optJSONObject(key);
            return values==null?null:values.optJSONArray(String.valueOf(op));
        }
    }
    static String[] choices(int op){
        org.json.JSONArray list=Catalog.list("options",op);
        if(list==null)return new String[0];
        String[] values=new String[list.length()];
        for(int i=0;i<values.length;i++)values[i]=list.optString(i,"");
        return values;
    }
    static int[] range(int op){
        org.json.JSONArray r=Catalog.list("ranges",op);
        if(r==null||r.length()!=2)return null;
        return new int[]{r.optInt(0),r.optInt(1)};
    }
    static int[] values(String key){
        org.json.JSONArray a=Catalog.data().optJSONArray(key);
        if(a==null)return new int[0];
        int[] out=new int[a.length()];
        for(int i=0;i<out.length;i++)out[i]=a.optInt(i);
        return out;
    }
}
