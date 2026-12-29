// Compile against the same declarations used by the Swift bridging header.
#include "../core/include/studio.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
// Check a desktop-created document across the host ABI using generated
// fixtures only. These routines do not access the normal workspace.
static int pen_card(int check_return) {
 void *source = gw_open("target/pen-check/pen-card.irsp", false);
 assert(source && gw_info(source,0)==1800 && gw_info(source,1)==1200);
 assert(gw_info(source,2)==4 && gw_info(source,3)==3);
 const size_t count = 1800U*1200U*4U;
 if (check_return) {
  void *copy=gw_open("target/pen-check/from-bridge.irsp", false);
  void *received=gw_open("target/pen-check/return.irsp", false);
  assert(copy && received && gw_info(received,2)==5 && gw_info(received,3)==4);
  const uint8_t *pixels=gw_pixels(received);
  size_t p=(1010*1800+1600)*4;
  assert(pixels[p]==125 && pixels[p+1]==93 && pixels[p+2]==205);
  assert(gw_action(received,5,0));
  assert(memcmp(gw_pixels(received),gw_pixels(copy),count)==0);
  assert(gw_action(received,4,3) && gw_action(received,5,0));
  assert(memcmp(gw_pixels(received),gw_pixels(source),count)==0);
  gw_drop(copy);
  gw_drop(received);
  puts("C ABI received the final revision and toggled the two new layers. Original pixels match.");
 } else {
  assert(gw_begin(source,180,940,0.1f,0,38,0x3484DD,190));
  for(int n=1;n<=180;n++) gw_move(source,(float)(180+n*8),940,0.1f+0.9f*n/180.0f);
  assert(gw_action(source,0,0));
  void *snap=gw_snapshot(source);
  assert(snap && gw_write_and_release(snap,"target/pen-check/from-bridge.irsp",false));
  puts("C ABI edited desktop artwork on the blank layer and saved a copy.");
 }
 gw_drop(source);
 return 0;
}
int main(int argc, char **argv){
 if (argc==2 && !strcmp(argv[1],"--pen-card")) return pen_card(0);
 if (argc==2 && !strcmp(argv[1],"--pen-return")) return pen_card(1);
 void *s=gw_create(2048,2048,30);
 assert(s && gw_info(s,0)==2048 && gw_info(s,2)==30);
 assert(gw_action(s,4,7));
 assert(gw_begin(s,110,80,.15f,0,30,0x10684c,255));
 assert(!gw_snapshot(s));
 gw_move(s,200,80,1);
 assert(gw_action(s,0,0));
 const uint8_t *pixels=gw_pixels(s);
 size_t offset=(80*2048+197)*4;
 assert(pixels[offset]==0x10 && pixels[offset+1]==0x68 && pixels[offset+2]==0x4c);
 void *copy=gw_snapshot(s);
 assert(gw_action(s,2,0));
 assert(gw_write_and_release(copy,"target/smoke/bridge.irsp",false));
 void *loaded=gw_open("target/smoke/bridge.irsp",false);
 assert(loaded && gw_info(loaded,3)==7);
 assert(gw_action(s,3,0));
 assert(memcmp(gw_pixels(s),gw_pixels(loaded),2048*2048*4)==0);
 gw_drop(loaded);gw_drop(s);
 puts("C ABI roundtrip OK");
 return 0;
}
