#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
// One worker owns the handle until close. The directory must be an absolute,
// dedicated private cache. Its parent exists. Concurrent writers are refused.
void *iw_atlas_open(const char *directory);
typedef bool (*IwAtlasSha256)(void *context, const uint8_t *bytes, size_t len, uint8_t *digest32);
// Install before next. The callback is synchronous on this worker, handles
// up to 16 MiB at once and writes exactly 32 raw bytes. Its lifetime spans close.
bool iw_atlas_set_sha256(void *job, IwAtlasSha256 callback, void *context);
// -1 error, 0 fully verified, 1 fetch exactly this range, 2 local verification
// advanced (check cancellation, call again). out = volume 1..5, offset inside
// volume, byte count, total verified bytes. The last three sizes are 64-bit.
int32_t iw_atlas_next(void *job, uint64_t *out4);
bool iw_atlas_write(void *job, const uint8_t *bytes, size_t len);
// Close on the owning worker on success, cancellation or failure. Unverified
// cross-volume segments are discarded. Reopen to recheck and resume.
void iw_atlas_close(void *job);
#ifdef __cplusplus
}
#endif
