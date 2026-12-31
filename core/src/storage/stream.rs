//! Bounded, order-preserving native IO. Never hold a second whole file when
//! saving a document, and never trust lengths from a project before checking.
use super::*;
use rayon::prelude::*;
use std::collections::HashMap;

pub(super) struct Writer<W>{
    dst:W,
    checksum:crc32fast::Hasher,
    len:u64,
    extended:bool,
}
impl<W: Write> Writer<W>{
    pub(super) fn new(dst:W,extended:bool)->Self{
        Self{dst,checksum:crc32fast::Hasher::new(),len:0,extended}
    }
    pub(super) fn bytes(&mut self,bytes:&[u8])->io::Result<()>{
        self.len+=bytes.len() as u64;
        if self.len+4 > (if self.extended{NATIVE_LIMIT}else{LIMIT}) as u64{
            return Err(io::ErrorKind::FileTooLarge.into())
        }
        self.dst.write_all(bytes)?;
        self.checksum.update(bytes);
        Ok(())
    }
    pub(super) fn block(&mut self,bytes:&[u8])->io::Result<()>{
        self.bytes(&u32::try_from(bytes.len()).map_err(|_|invalid())?.to_le_bytes())?;
        self.bytes(bytes)
    }
    pub(super) fn finish(mut self)->io::Result<Revision>{
        let digest=self.checksum.finalize();
        self.dst.write_all(&digest.to_le_bytes())?;
        self.dst.flush()?;
        Ok(Revision{len:self.len+4,digest})
    }
    pub(super) fn grid<const C:usize>(&mut self,grid:&Plane<C>)->io::Result<()>{
        self.bytes(&(grid.len() as u32).to_le_bytes())?;
        if grid.is_empty(){return Ok(())}
        // The key of an earlier identical tile is sufficient for a solid
        // colour or repeated texture. A checksum collision costs space only.
        let mut seen=HashMap::<u32,(u32,&Tile)>::new();
        let mut records=Vec::with_capacity(128);
        let mut tiles=grid.iter().peekable();
        while tiles.peek().is_some(){
            records.clear();
            for (&k,t) in tiles.by_ref().take(128) {
                if t.len()!=C*AREA{return Err(invalid())}
                let mut previous=None;
                if self.extended{
                    let fingerprint=hash(t);
                    if let Some(&(old,v))=seen.get(&fingerprint) && (Arc::ptr_eq(v,t)||v==t){
                        previous=Some(old);
                    }else{
                        seen.insert(fingerprint,(k,t));
                    }
                }
                records.push((k,t,previous));
            }
            let fast=self.extended;
            let encode=|&(_,t,old):&(u32,&Tile,Option<u32>)|->Vec<u8>{
                if old.is_some(){return Vec::new()}
                if fast {lz4_flex::block::compress(t)}
                else{compress_to_vec_zlib(t,1)}
            };
            let packed=if records.len()>=24 && let Some(pool)=crate::parallel::workers(){
                pool.install(||records.par_iter().map(encode).collect::<Vec<_>>())
            }else{
                records.iter().map(encode).collect::<Vec<_>>()
            };
            for (&(k,t,old),buf) in records.iter().zip(packed){
                self.bytes(&k.to_le_bytes())?;
                if let Some(key)=old{
                    self.bytes(&0u32.to_le_bytes())?;
                    self.bytes(&key.to_le_bytes())?;
                }else if buf.len()<t.len(){self.block(&buf)?}
                else{self.block(t)?}
            }
        }
        Ok(())
    }
}

pub(super) struct Reader<R>{
    src:R,
    checksum:crc32fast::Hasher,
    remaining:u64,
    extended:bool,
    structural_tiles:usize,
}
impl<R: Read> Reader<R>{
    pub(super) fn new(src:R,len:u64)->io::Result<(Self,[u8;8])>{
        if len < 57 {return Err(invalid())}
        let mut rd=Self{src,checksum:crc32fast::Hasher::new(),remaining:len-4,extended:false,structural_tiles:MAX_GRID_TILES};
        let magic=rd.fixed::<8>()?;
        if !signature(&magic) {return Err(newer::reject(&magic,rd.src,len));}
        rd.extended=&magic==WITH_LARGE;
        if rd.extended {rd.structural_tiles=MAX_TILES;}
        if len>NATIVE_LIMIT as u64 || !rd.extended&&len>LIMIT as u64{return Err(invalid())}
        Ok((rd,magic))
    }
    fn read_bytes(&mut self,v:&mut [u8])->io::Result<()>{
        self.remaining=self.remaining.checked_sub(v.len() as u64).ok_or_else(invalid)?;
        self.src.read_exact(v).map_err(|e|if e.kind()==ErrorKind::UnexpectedEof{invalid()}else{e})?;
        self.checksum.update(v);
        Ok(())
    }
    pub(super) fn fixed<const N:usize>(&mut self)->io::Result<[u8;N]>{
        let mut v=[0;N];
        self.read_bytes(&mut v)?;
        Ok(v)
    }
    pub(super) fn number(&mut self)->io::Result<usize>{
        Ok(u32::from_le_bytes(self.fixed()?) as usize)
    }
    pub(super) fn field(&mut self,limit:usize)->io::Result<Vec<u8>>{
        let n=self.number()?;
        if n>limit||n as u64>self.remaining{return Err(invalid())}
        let mut v=vec![0u8;n];
        self.read_bytes(&mut v)?;
        Ok(v)
    }
    pub(super) fn grid<const C:usize>(&mut self,span:usize,remaining:&mut usize)->io::Result<Plane<C>>{
        let n=self.number()?;
        if n>span||n>self.structural_tiles||n as u64*8>self.remaining{return Err(invalid())}
        if n>*remaining {
            return Err(io::Error::new(ErrorKind::OutOfMemory,
                "This drawing exceeds the current memory budget. Increase the memory allowance before reopening it."));
        }
        self.structural_tiles-=n;
        *remaining-=n;
        let mut grid=Plane::<C>::default();
        for _ in 0..n{
            let k=self.number()? as u32;
            if k as usize>=span || grid.contains_key(&k){return Err(invalid())}
            let data=self.field(C*AREA)?;
            let tile=if data.is_empty(){
                if !self.extended{return Err(invalid())}
                let key=self.number()? as u32;
                if key>=k{return Err(invalid())}
                grid.get(&key).ok_or_else(invalid)?.clone()
            }else{
                let raw=if data.len()==C*AREA{data}
                    else if self.extended{
                        let mut raw=vec![0u8;C*AREA];
                        if lz4_flex::block::decompress_into(&data,&mut raw).map_err(|_|invalid())?!=C*AREA{return Err(invalid())}
                        raw
                    }else{
                        decompress_to_vec_zlib_with_limit(&data,C*AREA).map_err(|_|invalid())?
                    };
                if raw.len()!=C*AREA{return Err(invalid())}
                Arc::new(raw)
            };
            grid.insert(k,tile);
        }
        Ok(grid)
    }
    pub(super) fn finish(mut self)->io::Result<()>{
        if self.remaining!=0{return Err(invalid())}
        let mut sum=[0;4];
        self.src.read_exact(&mut sum)?;
        if sum!=self.checksum.finalize().to_le_bytes()||self.src.read(&mut [0;1])?!=0{return Err(invalid())}
        Ok(())
    }
}
