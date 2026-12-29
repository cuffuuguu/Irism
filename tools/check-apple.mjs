import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
const header=readFileSync('core/include/studio.h','utf8');
const symbols=Array.from(header.matchAll(/\b(gw_\w+)\(/g),m=>m[1]);
const swift=readFileSync('ipad/Studio/StudioApp.swift','utf8');
assert.deepEqual(new Set([...swift.matchAll(/\b(gw_\w+)\(/g)].map(v=>v[1])),new Set(symbols));
const project=readFileSync('ipad/Studio.xcodeproj/project.pbxproj','utf8');
for (const ref of project.match(/\b[A-F0-9]{24}\b/g))assert(project.includes(ref+' = {isa'));
for(const [target,platform] of [['aarch64-apple-ios',2],['aarch64-apple-ios-sim',7]]){
 const ar=readFileSync('target/'+target+'/release/libirism_core.a');
 assert.equal(ar.toString('ascii',0,8),'!<arch>\n');
 const seen=new Set();let obj=0;
 for(let p=8;p+60<=ar.length;){
   const len=Number(ar.toString('ascii',p+48,p+58).trim());assert(len>0);
   const end=p+60+len;assert(end<=ar.length);
   const name=ar.toString('ascii',p,p+16).trim();
   const skip=name.startsWith('#1/')?Number(name.slice(3)):0;
   const b=ar.subarray(p+60+skip,end);
   if(b.length>32&&b.readUInt32LE(0)==0xfeedfacf){
     assert.equal(b.readUInt32LE(4),0x100000c);
     for(let n=0,q=32;n<b.readUInt32LE(16);n++){
       const kind=b.readUInt32LE(q),size=b.readUInt32LE(q+4);
       if(kind===0x32){assert.equal(b.readUInt32LE(q+8),platform);obj++}
       // LC_VERSION_MIN_IPHONEOS is used by the older ARM64 device deployment target.
       if(kind===0x25){assert.equal(platform,2);obj++}
       if(kind===2){
         const off=b.readUInt32LE(q+8),count=b.readUInt32LE(q+12),str=b.readUInt32LE(q+16);
         for(let j=0;j<count;j++){
           const i=off+j*16;
           if((b[i+4]&15)!==15)continue;
           const k=str+b.readUInt32LE(i);
           if(b[k]===95)seen.add(b.toString('ascii',k+1,b.indexOf(0,k)));
         }
       }
       q+=size;
     }
   }
   p=end+end%2
 }
 for(const sym of symbols)assert(seen.has(sym),sym);
 assert(obj>0);console.log(target,obj,'platform-checked objects,',symbols.length,'bridge exports OK')
}
