#pragma once
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include "lvgl.h"

void companion_tasks_open(lv_obj_t *home, bool landscape);
void companion_tasks_close(void);
bool companion_tasks_message(uint8_t type, const uint8_t *data, size_t size);
