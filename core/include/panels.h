#pragma once
#include <stdbool.h>
#include <stdint.h>
// Inspector slots are from iw_schema. Session access is serialized on the UI thread.
// State at slot zero: 32 draft, 64 confirmation required to leave, 128 ready.
// State at a row: 1 visible, 2 continuous, 4 preview enabled, 8 show foreground,
// 16 launcher, 256 closes, 512 applies, 1024 disabled.
uint32_t iw_panel_state(const void *session, uint32_t slot);
// Result: 0 rejected, 1 accepted, 2 refresh selected colour, 4 activate bucket,
// 256 close. UTF-8 text is NUL-terminated or NULL.
uint32_t iw_panel_dispatch(void *session, uint32_t slot, int32_t value, const char *text);
// Unconfirmed leave never discards a protected draft.
bool iw_panel_leave(void *session, bool confirmed);
