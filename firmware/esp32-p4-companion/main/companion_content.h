#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
#include "lvgl.h"

bool companion_content_receive(uint8_t type, const uint8_t *data, size_t size);
void companion_content_disconnect(void);
void companion_content_name(lv_obj_t *target);
void companion_content_tick(lv_obj_t *pet, lv_obj_t *settings_pet, lv_obj_t *status, unsigned mood, bool reduced);
