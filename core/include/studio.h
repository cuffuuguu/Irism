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
// OR 0x100 into the original tip for transparent ink. Keep size, opacity
// and tablet pressure unchanged; pen inversion is a separate input signal.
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

// Shared palettes. All colours packed as 0xRRGGBB. Only working RGB goes to gw_begin.
// 0 working, 1 sRGB, 2 L (0..1000), 3 lock, 4 harmony, 5 show samples, 6 supported,
// 7 sample count, 10..14 glaze chips, 20..36 lightness gradient.
uint32_t gw_wheel_value(const void *session,uint32_t field);
// 0 sRGB input, 1 lock, 2 harmony (0..5), 3 show samples, 4 pick glaze (0..4).
bool gw_wheel_set(void *session,uint32_t field,uint32_t value);
// 0 disc down, 1 move, 2 commit, 3 cancel, 4 L down. Top-left normalized x,y.
bool gw_wheel_event(void *session,uint32_t event,uint32_t side,float x,float y);
// Top-down BGRA8, side * side pixels. Copy before next mutation or drop.
const uint8_t *gw_wheel_bgra(void *session,uint32_t side);
// Start or poll a bounded worker. False while a stroke or a sample job is pending.
bool gw_wheel_poll(void *session);
// Normalized stylus pressure: 0 linear, 1 light touch, 2 firm touch, 3 fixed.
float gw_pressure(float raw,uint32_t mode);
// Attach tool angles to the next begin or move only. Tilt in degrees,
// clockwise roll in [0,360) or -1 if unavailable. Time in milliseconds.
void gw_pen_axes(void *session,float tilt_x,float tilt_y,float roll,uint32_t ms);
// Optional context for the next begin or move only. 0 mouse, 1 AppKit tablet,
// 2 Apple Pencil, 3 Android stylus, 4 Linux stylus. Absent pressure remains absent.
void gw_pen_context(void *session,uint32_t source,bool eraser,uint32_t buttons,bool reported);

#include "canvas.h"
#include "pen_bindings.h"
#include "ink.h"
#include "release.h"
#include "liquid.h"
