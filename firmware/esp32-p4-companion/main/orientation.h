#pragma once

#include <stdbool.h>
#include "esp_err.h"

typedef enum {
    SCREEN_ORIENTATION_PORTRAIT = 0,
    SCREEN_ORIENTATION_LANDSCAPE = 1,
} screen_orientation_t;

/* Initialize the default NVS partition without erasing it. */
esp_err_t screen_orientation_init(void);

/* Read the saved orientation. Missing, unreadable, or invalid values fall back to portrait. */
screen_orientation_t screen_orientation_load(void);

/* Persist the orientation. Returns true only after a successful NVS commit. */
bool screen_orientation_save(screen_orientation_t orientation);
