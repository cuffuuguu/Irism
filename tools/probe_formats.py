"""Read selected local public fixtures. No artwork is extracted to disk."""
from pathlib import Path
import sqlite3
import zipfile
import plistlib
from collections import Counter

root = Path(__file__).resolve().parents[1]/"target"/"fixtures"
def short(x):
    if isinstance(x,bytes):
        return (len(x),x[:24].hex())
    return repr(x)[:80]

for name in ("sample.sut", "layers.clip", "test_export_all_features.clip"):
    data=(root/name).read_bytes()
    at=data.find(b"SQLite format 3")
    if at<0:
        print(name,"no database")
        continue
    db=sqlite3.connect(":memory:")
    db.deserialize(data[at:])
    db.execute("PRAGMA query_only=1")
    print(name, at)
    for (n,) in db.execute("SELECT name FROM sqlite_master WHERE type='table'"):
        if not n.isidentifier(): continue
        if name.endswith(".clip") and n not in ["Canvas","Layer","Offscreen","Mipmap","MipmapInfo","CanvasPreview"]: continue
        cur=db.execute(f'SELECT * FROM "{n}" LIMIT 1')
        row=cur.fetchone()
        if not row: continue
        fields=[i[0] for i in cur.description]
        print(n,len(fields),db.execute(f'SELECT COUNT(*) FROM "{n}"').fetchone()[0])
        if name.endswith("sut"):
            for key,val in zip(fields,row):
                if val is not None and (isinstance(val,bytes) or any(word in key.lower() for word in ["size","density","brush","gap","name","tool","hard","angle","pattern","opacity","material","distance"])):
                    print(" ",key,short(val))
        if n=="Layer":
            q=[f for f in fields if f in ["MainId","LayerName","LayerType","LayerOpacity","LayerComposite","LayerVisibility","LayerNextIndex","LayerFirstChildIndex","LayerOffscreen","LayerRenderMipmap","LayerMaskMipmap","LayerOffsetX","LayerClip"]]
            for vals in db.execute(f'SELECT {",".join(q)} FROM Layer LIMIT 12'):
                print(" ",dict(zip(q,vals)))
    db.close()
for path in sorted(root.glob("*.procreate")):
    with zipfile.ZipFile(path) as z:
        print(path.name,Counter(i.filename.split(".")[-1] for i in z.infolist()).most_common(5))
        n="Document.archive"
        if n not in z.namelist(): print(z.namelist()[:5]);continue
        b=plistlib.loads(z.read(n))
        objects=b["$objects"]
        def deref(x):
            return objects[x.data] if isinstance(x,plistlib.UID) else x
        doc=deref(b["$top"]["root"])
        print("doc",{k:short(deref(v)) for k,v in doc.items() if k in ["size","orientation","flippedHorizontally","flippedVertically","tileSize","name","layers","colorProfile","composite","unwrappedLayers","backgroundHidden"]})
        if path.name in ["rgb.procreate","parse-reference.procreate"]:
            print("doc keys",list(doc))
            seen=set()
            for o in objects:
                if not isinstance(o,dict) or "$class" not in o:continue
                cls=deref(o["$class"])["$classname"]
                if cls not in seen and ("Layer" in cls or "Group" in cls or "Color" in cls):
                    print(cls,{k:short(deref(v)) for k,v in o.items()})
                    seen.add(cls)
            print(z.namelist()[:10])
for fname in ("layers.clip","test_export_all_features.clip","sample.sut","blank-page.clip","blank-parts.clip","../interchange/Irism-swatch.clip"):
    raw=(root/fname).read_bytes()
    print(fname,raw[:16])
    db=sqlite3.connect(":memory:")
    db.deserialize(raw[raw.find(b'SQLite format 3'):])
    db.execute("PRAGMA query_only=1")
    if fname.endswith('clip'):
        print('canvas fields', [(c,d) for c,d in []], db.execute("select CanvasWidth,CanvasHeight,CanvasResolution,CanvasUnit from Canvas").fetchall())
        fields=[a[1] for a in db.execute("pragma table_info(Layer)") if any(k in a[1] for k in ["Offset","Mask","Color","LayerId","Opacity","Lock","Paper"])]
        print("fields",fields)
        for data in db.execute("select LayerName,LayerType,"+",".join(fields)+" from Layer limit 5"):
            print("clip", data[:2], [(k,short(v)) for k,v in zip(fields,data[2:]) if v and v!=0][:15])
    else:
        for table in ("Material","Variant","Node"):
            c=db.execute("select * from "+table) if db.execute("select count(*) from sqlite_master where name=?",(table,)).fetchone()[0] else []
            for row in c:
                data={n[0]:short(x) for n,x in zip(c.description,row) if isinstance(x,bytes) and len(x)>200 or n[0] in ["BrushInterval","BrushSize","BrushThickness","InkOpacity","BrushShape","BrushHardness","BrushRotation","MaterialName"]}
                print('sut',table,data)
                for k,v in zip(c.description,row):
                    if isinstance(v,bytes) and len(v)>32000:print("data magic",v[:72].hex(),v.find(b"PNG"),v.find(b"SQLite"),v.find(b"\x78\x9c"))
for file in ["rgb.procreate","parse-reference.procreate"]:
    with zipfile.ZipFile(root/file) as z:
        doc=plistlib.loads(z.read("Document.archive"))
        objs=doc["$objects"]
        resolve=lambda obj: objs[obj.data] if isinstance(obj,plistlib.UID) else obj
        d=resolve(doc["$top"]["root"])
        print("drawing",file,"profile",{k:short(resolve(v)) for k,v in resolve(d["colorProfile"]).items()})
        print("bg",short(resolve(d.get("backgroundColor"))),"dpi",d.get("SilicaDocumentArchiveDPIKey"))
        for ref in resolve(d["layers"])["NS.objects"]:
            layer=resolve(ref);name=resolve(layer['UUID'])
            tiles=[key for key in z.namelist() if key.startswith(name+"/")]
            print("artlayer",resolve(layer["name"]),layer.get("opacity"),layer.get("blend"),layer.get("extendedBlend2"),len(tiles),tiles[0] if tiles else "-", z.read(tiles[0])[:28].hex() if tiles else "empty")
