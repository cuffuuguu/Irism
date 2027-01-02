#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
// platform 1 Mac arm64, 2 Mac x86_64, 3 Linux x86_64. Zero on error.
size_t iw_release_check(const uint8_t *json,size_t len,uint32_t platform,const char *current,uint8_t *out,size_t cap);
#ifdef __cplusplus
}
#endif
