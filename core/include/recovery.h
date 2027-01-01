#pragma once
#include <stdbool.h>
#include <stdint.h>

// One timeline per document and private slot. Main thread only, except for
// iw_recovery_write which consumes exactly one gw_snapshot on a serial queue.
// Discard the old handle before replacing a document. Never call back into a
// dropped handle. A ticket can be completed only once on its original handle.
void *iw_recovery_new(const void *session, bool already_saved);
void iw_recovery_drop(void *recovery);
// 1 dirty, 2 pending, 4 failed, 8 disk full, 16 editing, 32 wrong document.
// Zero means it is safe to detach the current recovery slot.
uint32_t iw_recovery_state(const void *recovery, const void *session);
// Milliseconds. 0: ready, UINT32_MAX: wait for another edit or completion.
uint32_t iw_recovery_delay(void *recovery, const void *session);
// 0 means do not take a snapshot. Force bypasses timing on suspend or exit,
// but never creates a duplicate of the latest already queued view.
uint64_t iw_recovery_begin(void *recovery, const void *session, bool force);
// Private slots only. 0 error, 1 saved, 2 disk full. Failure to create a
// snapshot must also be reported to iw_recovery_finish with result zero.
uint32_t iw_recovery_write(void *snapshot, const char *path);
bool iw_recovery_finish(void *recovery, uint64_t ticket, uint32_t result);
// Count newest automatic entries first, starting at zero. A pinned manual
// version or a version being written must never be evicted by rotation.
uint32_t iw_recovery_keep(void);
bool iw_recovery_archive(uint32_t rank, bool pinned, bool writing);
