#pragma once
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Unit codes: 0 px, 1 mm, 2 cm, 3 in. Dimensions are NUL-terminated
   decimal strings, with '.' or ',' as the decimal point. Pixels must be
   whole numbers. DPI is 1..9600. Pages are 1..256, subject to device limits. */

/* Presets 1..13, in display order: 2048 square, HD, portrait HD,
   A3, A4, A5, A6, JIS B4, B5, B6, A5 square, B5 square, postcard.
   Fields 0 width, 1 height, 2 unit, 3 dpi (zero = keep current dpi).
   Returns zero for Custom (index 0), unknown indices and unknown fields. */
uint32_t gw_canvas_preset(uint32_t index, uint32_t field);

/* Convert one dimension for display. Returns zero for invalid input.
   Format physical lengths as decimals (up to 9 fractional digits), no exponent. */
double gw_canvas_convert(const char *value, uint32_t from, uint32_t to, uint32_t dpi);

/* Returns 0 on success. Errors: 1 width, 2 height, 3 dpi, 4 pages,
   5 area/grid limit, 6 unit, 7 mobile budget. Output pointers are optional.
   They are only written on success. */
uint32_t gw_canvas_check(const char *w, const char *h, uint32_t unit, uint32_t dpi,
                         uint32_t pages, uint32_t *px_w, uint32_t *px_h);

/* Opaque new session or NULL. Paper is 0xRRGGBB. The layers variant sets
   the initial layer count of the first page. Further pages have one layer.
   Keep the old session until setup of the new one succeeds. Release with gw_drop. */
void *gw_canvas_create(const char *w, const char *h, uint32_t unit, uint32_t dpi,
                       uint32_t pages, uint32_t rgb);
void *gw_canvas_create_layers(const char *w, const char *h, uint32_t unit, uint32_t dpi,
                              uint32_t pages, uint32_t rgb, uint32_t layers);

#ifdef __cplusplus
}
#endif
