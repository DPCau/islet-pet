#include "board.h"

#include "bsp/esp-bsp.h"
#include "bsp/display.h"
#include "esp_check.h"
#include "lvgl.h"

static const char *TAG = "waveshare_p4_43";
static lv_indev_t *s_touch_indev;
static lv_indev_read_cb_t s_panel_touch_read;
static int32_t s_logical_width = BSP_LCD_H_RES;
static int32_t s_logical_height = BSP_LCD_V_RES;

_Static_assert(BSP_LCD_H_RES == 480 && BSP_LCD_V_RES == 800, "Wrong display profile");
_Static_assert(BSP_LCD_MIPI_DSI_LANE_NUM == 2, "Expected a two-lane MIPI-DSI panel");
_Static_assert(BSP_LCD_RST == GPIO_NUM_27 && BSP_LCD_BACKLIGHT == GPIO_NUM_26,
               "Unexpected display wiring");
_Static_assert(BSP_I2C_SDA == GPIO_NUM_7 && BSP_I2C_SCL == GPIO_NUM_8,
               "Unexpected GT911 I2C wiring");
_Static_assert(BSP_LCD_TOUCH_RST == GPIO_NUM_NC && BSP_LCD_TOUCH_INT == GPIO_NUM_NC,
               "The GT911 BSP should poll with no reset or IRQ pin configured");

static int32_t clamp_coordinate(int32_t value, int32_t size)
{
    if (value < 0) {
        return 0;
    }
    return value < size ? value : size - 1;
}

static void read_landscape_touch(lv_indev_t *indev, lv_indev_data_t *data)
{
    s_panel_touch_read(indev, data);
    const int32_t panel_x = clamp_coordinate(data->point.x, BSP_LCD_H_RES);
    const int32_t panel_y = clamp_coordinate(data->point.y, BSP_LCD_V_RES);
    /* Inverse of the adapter's pixel rotation: panel=(479-y,x).
     * Apply before LVGL hit-testing so buttons and the readout agree. */
    data->point.x = panel_y;
    data->point.y = BSP_LCD_H_RES - 1 - panel_x;
}

esp_err_t board_display_start(screen_orientation_t orientation)
{
    const bool landscape = orientation == SCREEN_ORIENTATION_LANDSCAPE;
    bsp_display_cfg_t config = {
        .lv_adapter_cfg = ESP_LV_ADAPTER_DEFAULT_CONFIG(),
        .rotation = landscape ? ESP_LV_ADAPTER_ROTATE_90 : ESP_LV_ADAPTER_ROTATE_0,
        .tear_avoid_mode = ESP_LV_ADAPTER_TEAR_AVOID_MODE_TRIPLE_PARTIAL,
        .touch_flags = { .swap_xy = 0, .mirror_x = 0, .mirror_y = 0 },
    };

    s_logical_width = landscape ? BSP_LCD_V_RES : BSP_LCD_H_RES;
    s_logical_height = landscape ? BSP_LCD_H_RES : BSP_LCD_V_RES;

    lv_display_t *display = bsp_display_start_with_config(&config);
    ESP_RETURN_ON_FALSE(display != NULL, ESP_FAIL,
                        TAG, "Display or GT911 initialization failed");
    s_touch_indev = bsp_display_get_input_dev();
    ESP_RETURN_ON_FALSE(s_touch_indev != NULL, ESP_FAIL, TAG, "Touch input device unavailable");
    if (landscape) {
        ESP_RETURN_ON_FALSE(board_display_lock(), ESP_ERR_TIMEOUT, TAG, "Could not lock LVGL input");
        s_panel_touch_read = lv_indev_get_read_cb(s_touch_indev);
        if (s_panel_touch_read != NULL) {
            lv_indev_set_read_cb(s_touch_indev, read_landscape_touch);
        }
        board_display_unlock();
        ESP_RETURN_ON_FALSE(s_panel_touch_read != NULL, ESP_FAIL, TAG, "Touch input reader unavailable");
    }
    return bsp_display_backlight_on();
}

bool board_display_lock(void)
{
    return bsp_display_lock(1000) == ESP_OK;
}

void board_display_unlock(void)
{
    bsp_display_unlock();
}

bool board_touch_read(int32_t *x, int32_t *y, bool *pressed)
{
    if (x == NULL || y == NULL || pressed == NULL || s_touch_indev == NULL) {
        return false;
    }

    lv_point_t point = {0};
    lv_indev_get_point(s_touch_indev, &point);
    *x = clamp_coordinate(point.x, s_logical_width);
    *y = clamp_coordinate(point.y, s_logical_height);
    *pressed = lv_indev_get_state(s_touch_indev) == LV_INDEV_STATE_PRESSED;
    return true;
}

esp_err_t board_ble_start(void)
{
    /* P4 has no radio. This profile uses ESP32-C6-MINI-1 over SDIO.
     * Leave the radio idle until a verified C6 HCI backend can host the GATT service. */
    return ESP_ERR_NOT_SUPPORTED;
}
