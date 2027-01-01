#pragma once
#include <stdint.h>
#include <stddef.h>

// UTF-16 input is at most 8192 units. Each tab expands to four spaces,
// and each output run has three header words plus at least one text unit.
#define IW_TYPE_WORDS 131075
// Return total width in pixels, negative on failure. If advances is non-null,
// write cumulative widths for each UTF-16 unit. Synchronous and non-retaining.
typedef int32_t (*iw_type_measure)(void*, const uint16_t*, uint32_t, int32_t*);
// spec[7]: size, leading %, wrap px (0=none), alignment, ascent, height, stroke.
// out: width, height, run count, then for each run x, baseline, count, UTF-16.
// Return output word count or zero on failure.
size_t iw_type_plan(const uint16_t* src, size_t length, const int32_t* spec,
                    void* context, iw_type_measure measure, int32_t* out, size_t capacity);
size_t iw_type_family(const void* session, uint16_t* out, size_t capacity);
