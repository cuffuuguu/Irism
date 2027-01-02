#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
size_t gw_ink_name(const void *session, uint32_t index, uint8_t *out, size_t cap);
size_t gw_ink_dump(const void *session,uint8_t *out,size_t cap);
bool gw_ink_load(void *session,const uint8_t *data,size_t len);
#ifdef __cplusplus
}
#endif
