#include "board.h"
#include "bootloader_random.h"
#include "ble_server.h"
#include "esp_log.h"
#include "orientation.h"
#include "touch_self_test.h"

static const char *TAG = "islet_companion";

void app_main(void)
{
    screen_orientation_t orientation = SCREEN_ORIENTATION_PORTRAIT;
    if (screen_orientation_init() == ESP_OK) {
        orientation = screen_orientation_load();
    }
    ESP_LOGI(TAG, "Screen orientation: %s",
             orientation == SCREEN_ORIENTATION_LANDSCAPE ? "landscape" : "portrait");

    const esp_err_t display = board_display_start(orientation);
    if (display != ESP_OK) {
        ESP_LOGE(TAG, "Display initialization failed: %s", esp_err_to_name(display));
        return;
    }

    if (!board_display_lock()) {
        ESP_LOGE(TAG, "Could not acquire LVGL lock");
        return;
    }
    const bool enabled = islet_ble_enabled();
    islet_ui_create(enabled, orientation);
    board_display_unlock();

    if (!enabled) {
        ESP_LOGI(TAG, "Bluetooth disabled in settings");
        return;
    }
    bootloader_random_enable();
    const esp_err_t ble = islet_ble_server_start();
    if (ble != ESP_OK) {
        ESP_LOGE(TAG, "BLE task could not start: %s", esp_err_to_name(ble));
    }
}
