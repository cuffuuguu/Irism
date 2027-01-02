#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
// Caller owns 128 zero-initialized words, separate for each device profile.
// Query with action -1, clear with 0. Speed is signed percent, query with 0.
int32_t iw_pen_bind(uint32_t *state,uint32_t kind,uint32_t code,uint32_t mods,int32_t action);
int32_t iw_pen_speed(uint32_t *state,uint32_t action,int32_t signedPercent);
int32_t iw_pen_event(const uint32_t *state,uint32_t kind,uint32_t code,uint32_t mods,uint32_t flags,float delta,float *amount);
size_t iw_pen_encode(const uint32_t *state,uint8_t *out,size_t capacity);
bool iw_pen_decode(uint32_t *state,const uint8_t *data,size_t len);
#ifdef __cplusplus
}
#endif
