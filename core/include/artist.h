#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
// Native clients of experimental-workspace. Everything below lives outside document undo
// unless it actually edits the manuscript. Strings UTF-8, indices zero-based.
// iw_action / iw_command as usual (text defaults to ""). iw_info ops noted below.
// 2100 add glaze above current, optional layer name. 2101 bake, 2102 set source (row),
// 2103 set parameters text="hue saturation warmth opacity" signed -180..180,-100..100,-100..100,0..100
// 2104 reset tuning. info 2100 selected is glaze, 2101 source row+1 (0 missing),
// 2102..2105 hue/saturation/warmth (signed bit pattern) & opacity %.
// 2110..2113 action set four grid anchors display RGB (TL,TR,BL,BR), info same.
// 2114 axes 0 HV / 1 HS / 2 SV; 2115 range 0..2 small normal large.
// info 2200..2280 intermediate, 2300..2380 approximate display RGB row-major 9x9.
// 2120 clear mixing pad, 2121 undo, 2122 redo, 2123 mode (0 paint/1 blend/2 pick)
// 2124 diameter 4..128. info 2123/2124 same. iw_gesture tool 31 using x,y in 0..383
// phase 0/1/2/3. Pick updates gw_wheel_value. Pad only, no edits to document.
bool iw_mix_rgba(const void *session,uint8_t *out,size_t len); // 384*384*4
// 2130 save current page visibility as layer comp (text=name), 2131 apply, 2132 delete
// 2133 rename (arg=index, text=new name). 2131/2132 also arg=index. Info 2130 count.
// 2140 begin recording, 2141 end (text=name), 2142 cancel, 2143 play(index), 2144 delete(index).
// Records repeatable iw_action/iw_command menu edits. info 2140 recording?, 2141 #steps,
// 2142 #actions, 2145 #unsupported commands skipped. No strokes or file system commands.
// 2150 action memory MiB 512..32768 (desktop), info 2150 budget, 2151 used MiB est.
// 2152 trim caches. Android keep device budget. UI reapply desktop preference at startup.
// 2160 iw_command text=folder containing atlas catalog, arg=0 load/1 unload ; info 2160 loaded.
// kind=0 layer comp names JSON array of strings, 1 macro names JSON array of strings,
// 2 action library + mixing options persistence JSON.
// kind=4 reference status text (UTF8). Returns length without NUL; null/0 query.
size_t iw_artist_data(const void *s,uint32_t kind,uint8_t *out,size_t cap);
bool iw_artist_restore(void *s,const uint8_t *data,size_t len); // kind=2
// Export a NEW ZIP (transparent PNGs). Consumes detached gw_snapshot even on failure.
// indices: comma-separated zero-based current-page comp indices. Empty string=all.
// May run on background thread. Android use private staging, then SAF copy.
bool iw_artist_export(void *snapshot,const char *zip_path,const char *indices);
