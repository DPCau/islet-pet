#pragma once

#include "esp_err.h"

/* Start the real BLE link in the background. The display must already exist;
 * all radio, pairing and GATT work happens away from the LVGL task. */
esp_err_t islet_ble_server_start(void);

#include <stdbool.h>
bool islet_ble_enabled(void);
bool islet_ble_save_enabled(bool enabled);
void islet_ble_disconnect(bool pause);
void islet_ble_pairing(bool allow);
bool islet_ble_pairing_active(void);
