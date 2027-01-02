#pragma once
#include <stdbool.h>
// During iw_gesture tools 16..19, redraw with iw_render (or gw_pixels)
// on each display tick with pending input. Preview does not increment
// the document revision. Redraw after commit, cancellation or failure too.
bool iw_liquid_active(const void *session);
