//! Independent decoder. Deliberately not linked to the app or its CLIP writer.
use clipfile::*;
fn main()->Result<()>{
 let path=std::env::args_os().nth(1).expect("path to the test clip");
 let mut f=ClipFile::open(std::io::BufReader::new(std::fs::File::open(path).expect("test file")))?;
 let db=f.open_database()?;db.quick_check()?;
 let d=Document::load(&db,Limits::default())?;
 let canvas=&d.canvases()[0];
 let preview=db.canvas_preview(canvas.id(),Limits::default())?.expect("missing preview");assert!(preview.is_png());
 let mut layers=0;let mut masks=0;let mut folders=0;
 for l in d.layers(){
  if l.kind().is_root_folder(){continue}
  if l.is_folder(){folders+=1}
  if let Some(s)=db.layer_raster_source(l.id())?{
   let img=f.decode_raster(&db,&s)?;
   println!("{} {}x{} opacity={} rgba-crc={:08x}",l.name().unwrap_or(""),img.width(),img.height(),l.opacity(),crc32fast::hash(img.pixels()));
   if !l.is_folder(){layers+=1}
  }
  if let Some(s)=db.layer_mask_raster_source(l.id())?{
   let m=f.decode_raster(&db,&s)?;assert!(m.pixels().contains(&0)&&m.pixels().contains(&255));masks+=1
  }
 }
 println!("CLIP {}x{} dpi={} folders={folders} paint={layers} masks={masks} OK",canvas.width(),canvas.height(),canvas.resolution());
 assert_eq!((canvas.width(),canvas.height(),canvas.resolution()),(384.,256.,350.));
 assert_eq!(folders,1);assert_eq!(layers,4);assert_eq!(masks,1);
 assert!(d.layers().iter().any(|l|l.name()==Some("高光")&&l.is_clipped()));
 assert!(d.layers().iter().any(|l|l.name()==Some("眼睛")&&l.blend_mode().raw()==2));
 assert!(!d.layers().iter().any(|l|l.name()==Some("GUIDE")));
 assert!(d.layers().iter().any(|l|l.name()==Some("HIDDEN")&&!l.is_visible()));
 Ok(())
}
