#pragma once
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
// Opaque session. Main thread only. Release with gw_drop.
void *gw_create(uint32_t w,uint32_t h,uint32_t layers);
void *gw_open(const char *path, bool allow_backup);
void gw_drop(void *session);
// width, height, layers, active, revision, visible, limit, canUndo, canRedo
size_t gw_info(const void *session,uint32_t property);
bool gw_begin(void *session,float x,float y,float pressure,uint32_t tip,float diameter,uint32_t rgb,uint8_t opacity);
void gw_move(void *session,float x,float y,float pressure);
// end, cancel, undo, redo, select (0-based), toggle, clear
bool gw_action(void *session,uint32_t action,size_t argument);
// RGBA8 on white, tightly packed. Copy before next mutation or drop.
const uint8_t *gw_pixels(void *session);
// Between strokes only. Pass the returned snapshot to gw_write_and_release exactly once.
// Saving snapshots may run off the main thread. Serialize writes to the same destination.
void *gw_snapshot(const void *session);
bool gw_write_and_release(void *snapshot,const char *path,bool png);
