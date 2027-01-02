#pragma once
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>
#ifdef __cplusplus
extern "C" {
#endif
// 20 doubles, zero initialized except width[0], height[1], desktop[15].
// 0 resize, 1 fit, 2 capture anchor, 3 drag, 4 change at centre, 5 unproject,
// 6 zoom at cursor, 7 translate, 8 centre on unit point, 9 restore view,
// 10 wheel, 11 precise pad, 12 command+pad, 13 command+wheel.
// Output 4 scale, 5/6 centre, 7 clockwise degrees, 8 mirror, 9 fit,
// 16/17 document position, 18/19 unrotated top left.
bool iw_nav_step(double *data,size_t count,uint32_t op,double a,double b,double c,double d);
// 0 additional down, 1 move, 2 up, 3 cancel, 4 initial down.
// Source/owner: 0 none, 1 finger, 2 stylus, 3 mouse, 4 touch pair.
// Flags: two fingers 1, pen only 2, pan 4, navigated 8, owner lifted 16,
// cancelled up 32, missing owner 64. Result: rollback 1, start 2, move 4,
// finish 8, start pair 16, end pair 32.
uint32_t iw_nav_route(uint32_t phase,uint32_t owner,uint32_t source,uint32_t flags);
// Side: native, sample, pan or erase. Flags: space 1, right 2, middle 4,
// selecting 8, shift 16, option 32. Result 0..3 like side; 4 ignore,
// 5 add, 6 subtract, 7 intersect.
uint32_t iw_nav_button(uint32_t side,uint32_t flags);
// Fitting writes 6 floats (three x/y pairs). Other counts are point counts.
// Up to sixteen monotonic interior control points, endpoints are implicit.
bool iw_pressure_fit(const float *samples,size_t count,float *out,size_t capacity);
bool iw_pressure_valid(const float *xy,size_t count);
float iw_pressure_value(float raw,const float *xy,size_t count);
#ifdef __cplusplus
}
#endif
