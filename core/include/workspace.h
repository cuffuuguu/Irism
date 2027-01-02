#pragma once
#include "studio.h"
#include "navigation.h"
#include "recovery.h"
#include "panels.h"
#include "typography.h"
#ifndef __ANDROID__
// A revision belongs to one regular .irsp file. Use {0,0} for a new file.
typedef struct { uint64_t length; uint32_t checksum; } IrismFileRevision;
void *iw_open_checked(const char *path, IrismFileRevision *stamp);
// Consumes the snapshot on every path. Reserve strlen(path)+64 bytes.
// 1 saved, 2 saved a conflict sibling, 3 disk full, 0 failure.
// On success 'written' and 'stamp' describe the actual file, including conflicts.
uint32_t iw_save_checked(void *snapshot,const char *path,IrismFileRevision *stamp,
                         uint8_t *written,size_t capacity);
#endif
// Exact UTF-8 length. A null destination queries the length only.
size_t iw_workflow(uint32_t lang,uint8_t *out,size_t capacity);
size_t iw_brush_schema(uint32_t lang,uint8_t *out,size_t capacity);
size_t iw_filter_schema(uint32_t lang,uint8_t *out,size_t capacity);
size_t iw_pose_schema(uint32_t lang,uint8_t *out,size_t capacity);
// Experimental workspace, compiled only with experimental-workspace.
// One serialized session per document. Icons and labels are host-owned.
// gw_begin accepts 0 ink, 1 pencil, 2 eraser, 3 glaze, 4 smudge, 5 blur, 10..19 Irism Essentials.
// 10 add layer, 11 duplicate, 12 delete, 13 raise, 14 lower, 15 opacity 0..255,
// 16 alpha lock, 17 edit lock, 18 reference, 19 clip (all toggles).
// 20 deselect, 21 select all, 22 invert, 23 expand/shrink (signed px), 24 feather,
// 25 fill selection, 26/27 flip H/V, 28 degrees, 29 scale percent,
// 30 blend (0..27 Blend::ALL, 28 group pass-through).
// 40 combine (replace/add/subtract/intersect), 41 tolerance 0..255,
// 42 sample (active/visible/reference/selected/folder), 43 stabilizer, 44 flow (-1 default, 0..100).
// 50 key light, 51 ambient (both display 0xRRGGBB), 52..54 light levels 0..100,
// 55 take a colour from the active palette (0 base, 1 lit, 2 bounce, 3 shade).
bool iw_action(void *session, uint32_t op, int32_t arg);
// 10 layer opacity, 11 alpha lock, 12 edit lock, 13 reference, 14 clip,
// 15 blend (0..27 or 28 group pass-through), 16 selection, 17 imported brush count,
// 18 row count of a duplicate, 40..44 settings (101 means default),
// 50..54 light settings, 60..63 palette sRGB, 100..109 default brush sizes.
uint32_t iw_info(const void *session, uint32_t field);
// Tools 1 rectangle, 2 ellipse, 3 lasso, 4 wand, 5 bucket, 6 move, 7 pick.
// Phase 0 begin, 1 extend, 2 commit, 3 cancel. Document coordinates.
bool iw_gesture(void *session, uint32_t tool, uint32_t phase, float x, float y);
// w*h bytes of selection coverage; false when no selection or insufficient space.
bool iw_selection(const void *session, uint8_t *alpha, size_t length);
// full on first frame, after buffer changes or gw_pixels; otherwise dirty RGBA only.
bool iw_render(void *session, uint8_t *out, size_t length, size_t stride, bool full);
// Returns UTF-8 byte count, not including final zero. Layers indexed from bottom.
size_t iw_layer_name(const void *session, uint32_t index, uint8_t *utf8, size_t capacity);
// Move the private clipboard between sessions owned by this application.
bool iw_transfer_clipboard(void *from,void *to);
// Visible 1, locked 2, alpha locked 4, reference 8, clipped 16,
// folder 32, vector 64, selected 128, opacity bits 8..15, tag 16..19,
// mask 20, location lock 21, appearance 22 and draft 23.
bool iw_select_rows(void *s,const uint32_t *indices,size_t count);
uint32_t iw_layer_state(const void *session, uint32_t index);
// Android import of a staged PNG, JPEG, WebP, TIFF or a page- and tile-budgeted IRSP.
void *iw_open_mobile(const char *file);
// Append to the current shelf only after decoding and validating the limits.
// Imported tip IDs start at 20. Field 17 is their count. Field 490+tip is size.
bool iw_load_brushes(void *session, const char *file);
size_t iw_brush_name(const void *session, uint32_t tip, uint8_t *utf8, size_t capacity);
// Workspace tools, 200..489. Text is standard NUL-terminated UTF-8.
// Inputs and previews are packed RGBA8, straight alpha.
bool iw_command(void *s,uint32_t op,int32_t arg,const char *text);
bool iw_thumbnail(const void *s,uint32_t index,uint8_t *out,size_t length,uint32_t side);
// Composition studies. 443/444 thresholds, 445 auto, 446/447 undo/redo,
// 448 clear, 449 copy marks to a card, info 450..453 dark/mid/light bytes.
// Pairs are normalized image coordinates. Tools 0 brush, 1 lasso, 2 fill,
// 3 restore. One completed stroke is a single edit to the active study.
bool iw_value_mark(void *s,uint32_t tool,uint32_t tone,float diameter,const float *xy,size_t count);
bool iw_preview(const void *s,uint32_t index,uint8_t *rgba,size_t length,uint32_t width,uint32_t height);
bool iw_place_rgba(void *s,const uint8_t *rgba,size_t length,uint32_t width,uint32_t height,int32_t x,int32_t y,const char *text);
size_t iw_text_content(const void *s,uint8_t *out,size_t capacity);
// 1 PSD, 2 PSB, 3 CLIP, 4 RGBA PNG, 5 JPEG, 6 WebP, 7 TIFF, 8 IRSP copy, 9 CMYK TIFF, 10 CMYK JPEG.
// Exports only to new paths and consumes a detached snapshot, even on failure.
void *iw_import(const char *path,bool mobile,uint32_t *status);
bool iw_export(void *snapshot,const char *path,uint32_t format);
bool iw_can_write(const void *s,uint32_t format);
bool iw_place(void *s,const char *path);

// Full paper and handles, RGBA8. Use document-normalized coordinates for drag.
// 1660 new, 1661 edit existing, 1662 apply and return to drawing, 703 cancel.
// 727 edits the current pose only. 439 starts fresh, 431/433 commit the chosen proposal.
bool iw_figure_canvas(const void *s,uint8_t *rgba,size_t len,uint32_t w,uint32_t h);
bool iw_figure_preview(const void *s, uint8_t *rgba, size_t len, uint32_t w,uint32_t h);
bool iw_figure_drag(void *s,uint32_t phase,float x,float y);
// Coverage mask for the preset list. 224 x 48, one unsigned byte per pixel.
bool iw_brush_mark(const void *s,uint32_t kind,float size,uint8_t *out,size_t len);
bool iw_brush_preview(const void *s,uint32_t kind,float size,uint8_t opacity,uint8_t *rgba,size_t len);
// Thread-independent. Transfer the result exactly once, even on cancellation (s = NULL).
void *iw_infer(const char *directory,const char *prompt,uint64_t seed);
bool iw_take_pose(void *s,void *result);

size_t iw_schema(uint32_t language,uint8_t *out,size_t capacity);
bool iw_panel_preview(const void *session,uint32_t panel,uint8_t *out,size_t len,uint32_t w,uint32_t h);
bool iw_panel_drag(void *session,uint32_t panel,uint32_t phase,float x,float y);
bool iw_photo_set(void *session,const float *points,uint32_t count,uint32_t w,uint32_t h);
uint32_t iw_photo_decode(const char *file,uint8_t *out,size_t len);
bool iw_photo_detect(const char *dir,const uint8_t *rgba,size_t len,uint32_t w,uint32_t h,float *points);
void *iw_restore(const char *file,bool mobile);
uint32_t iw_mobile_budget(uint32_t mib);
uint32_t iw_mobile_limit(uint32_t field);
bool iw_mobile_fits(uint32_t w,uint32_t h,uint32_t layers);
void iw_mobile_trim(void *session,uint32_t level);
