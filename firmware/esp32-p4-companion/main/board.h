#pragma once

#include <stdbool.h>
#include <stdint.h>
#include "esp_err.h"
#include "orientation.h"

/* The board layer owns panel initialization, touch input, and radio availability. */
esp_err_t board_display_start(screen_orientation_t orientation);
bool board_display_lock(void);
void board_display_unlock(void);
/* Read the latest GT911 state and logical display coordinates. Call only while the LVGL lock is held. */
bool board_touch_read(int32_t *x, int32_t *y, bool *pressed);
esp_err_t board_ble_start(void);
