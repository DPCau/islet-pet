#pragma once
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include "lvgl.h"

#define COMPANION_HOST_COUNT 8u
#define COMPANION_ALL_HOSTS 255u
void companion_tasks_open(lv_obj_t *home, bool landscape, bool enhanced, uint8_t filter);
void companion_hosts_open(lv_obj_t *settings, bool landscape);
void companion_tasks_close(void);
bool companion_tasks_message(uint8_t type, const uint8_t *data, size_t size);
