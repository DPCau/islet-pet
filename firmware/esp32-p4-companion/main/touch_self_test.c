#include "touch_self_test.h"

#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#include "board.h"
#include "ble_server.h"
#include "companion_content.h"
#include "companion_presentation.h"
#include "companion_secure.h"
#include "companion_tasks.h"
#include "agent_icons.h"
#include <string.h>
#include "esp_system.h"
#include "lvgl.h"
#include "orientation.h"
#include "sdkconfig.h"

#ifdef CONFIG_ISLET_SNAPSHOT_PREVIEW
#include "snapshot_demo.h"
#endif

LV_FONT_DECLARE(lv_font_islet_sc_20);
LV_FONT_DECLARE(lv_font_islet_sc_28);

#define MARKER_SIZE 28

#define COLOR_BG          0x0D1118
#define COLOR_PANEL       0x171E2B
#define COLOR_PANEL_EDGE  0x2A354A
#define COLOR_TEXT        0xF2F5FA
#define COLOR_MUTED       0x9FB0C9
#define COLOR_ACCENT      0x7DD3FC
#define COLOR_ZONE        0x182231
#define COLOR_ZONE_EDGE   0x30405A
#define COLOR_ZONE_HIT    0x123F36
#define COLOR_ZONE_HIT_EDGE 0x34D399
#define COLOR_BUTTON      0x2563EB
#define COLOR_BUTTON_EDGE 0x7AA2FF
#define COLOR_PRESSED     0xF59E0B
#define COLOR_PRESSED_EDGE 0xFFE08A
#define COLOR_SUCCESS     0x059669
#define COLOR_SUCCESS_EDGE 0x6EE7B7
#define COLOR_WARNING     0xFCA5A5
#define COLOR_MARKER      0xFDE047
#define COLOR_MARKER_EDGE 0xEF4444

typedef struct {
    lv_obj_t *home_screen;
    lv_obj_t *bluetooth_screen;
    lv_obj_t *bluetooth_action;
    lv_obj_t *bluetooth_cancel;
    lv_obj_t *bluetooth_status;
    lv_obj_t *bluetooth_code;
    lv_obj_t *pet_image;
    lv_obj_t *pet_sync;
    lv_obj_t *work;
    lv_obj_t *pending;
    lv_obj_t *work_hosts;
    lv_obj_t *pending_hosts;
    lv_obj_t *tasks_button, *hosts_button;
    bool enhanced;
    lv_obj_t *connection_settings;
    lv_obj_t *pet_name;
    lv_obj_t *pet_name_image;
    lv_obj_t *disconnect;
    lv_obj_t *forget;
    islet_ui_link_t link;
    bool bluetooth_on, pairing, locked, reduced;
    unsigned mood;
    islet_present_input_t home_input;
    islet_present_state_t home_state;
    uint64_t home_time;
    uint32_t home_tick;
    lv_obj_t *home_badge_label;
    lv_obj_t *home_status_label;
    lv_obj_t *test_subtitle_label;
    lv_obj_t *self_test_screen;
    lv_obj_t *settings_screen;
    lv_obj_t *settings_button;
    lv_obj_t *test_back_button;
    lv_obj_t *self_test_entry_button;
#ifdef CONFIG_ISLET_SNAPSHOT_PREVIEW
    lv_obj_t *preview_entry_button;
#endif
    lv_obj_t *option_buttons[2];
    lv_obj_t *option_labels[2];
    lv_obj_t *settings_status_label;
    lv_obj_t *save_button;
    lv_obj_t *back_button;
    lv_obj_t *coord_label;
    lv_obj_t *state_label;
    lv_obj_t *zone_state_label;
    lv_obj_t *last_release_label;
    lv_obj_t *marker;
    lv_obj_t *zones[4];
    lv_obj_t *zone_labels[4];
    lv_obj_t *button;
    lv_obj_t *button_label;
    lv_obj_t *button_feedback;
    uint32_t zone_hits[4];
    uint32_t click_count;
    int32_t screen_w;
    int32_t screen_h;
    int8_t active_zone;
    int8_t last_zone;
    screen_orientation_t orientation;
    screen_orientation_t selected_orientation;
    bool settings_locked;
    bool touch_was_pressed;
    bool button_pressed;
    bool button_cancelled;
    bool have_touch_point;
    bool last_rendered_pressed;
    int32_t last_rendered_x;
    int32_t last_rendered_y;
    bool marker_visible;
    int32_t marker_x;
    int32_t marker_y;
    lv_timer_t *poll_timer;
    islet_snapshot_t remote_snapshot;
    bool has_remote_snapshot;
} touch_ui_t;

static touch_ui_t s_ui = {
    .active_zone = -1,
    .last_zone = -1,
};

static const char *const k_zone_names[4] = {
    "左上",
    "右上",
    "左下",
    "右下",
};

static void open_settings(void);
static void return_home(void);

static bool is_landscape(void)
{
    return s_ui.orientation == SCREEN_ORIENTATION_LANDSCAPE;
}

static const char *orientation_name(screen_orientation_t orientation)
{
    return orientation == SCREEN_ORIENTATION_LANDSCAPE ? "横屏" : "竖屏";
}

static lv_obj_t *create_label(lv_obj_t *parent, const char *text, const lv_font_t *font,
                              uint32_t color, lv_text_align_t align)
{
    lv_obj_t *label = lv_label_create(parent);
    lv_label_set_text(label, text);
    lv_obj_set_style_text_font(label, font, LV_PART_MAIN);
    lv_obj_set_style_text_color(label, lv_color_hex(color), LV_PART_MAIN);
    lv_obj_set_style_text_align(label, align, LV_PART_MAIN);
    lv_obj_set_style_bg_opa(label, LV_OPA_TRANSP, LV_PART_MAIN);
    return label;
}

static lv_obj_t *create_panel(lv_obj_t *parent, int32_t x, int32_t y, int32_t w, int32_t h,
                              uint32_t bg_color, uint32_t border_color, int32_t radius)
{
    lv_obj_t *panel = lv_obj_create(parent);
    lv_obj_set_pos(panel, x, y);
    lv_obj_set_size(panel, w, h);
    lv_obj_set_style_bg_color(panel, lv_color_hex(bg_color), LV_PART_MAIN);
    lv_obj_set_style_bg_opa(panel, LV_OPA_COVER, LV_PART_MAIN);
    lv_obj_set_style_border_color(panel, lv_color_hex(border_color), LV_PART_MAIN);
    lv_obj_set_style_border_width(panel, 2, LV_PART_MAIN);
    lv_obj_set_style_radius(panel, radius, LV_PART_MAIN);
    lv_obj_set_style_pad_all(panel, 0, LV_PART_MAIN);
    lv_obj_remove_flag(panel, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_remove_flag(panel, LV_OBJ_FLAG_CLICKABLE);
    return panel;
}

static lv_obj_t *create_button(lv_obj_t *parent, const char *text, int32_t x, int32_t y,
                               int32_t w, int32_t h, uint32_t bg_color,
                               uint32_t border_color, int32_t radius, lv_obj_t **label_out)
{
    lv_obj_t *button = lv_button_create(parent);
    lv_obj_set_pos(button, x, y);
    lv_obj_set_size(button, w, h);
    lv_obj_set_style_bg_color(button, lv_color_hex(bg_color), LV_PART_MAIN);
    lv_obj_set_style_bg_opa(button, LV_OPA_COVER, LV_PART_MAIN);
    lv_obj_set_style_border_color(button, lv_color_hex(border_color), LV_PART_MAIN);
    lv_obj_set_style_border_width(button, 2, LV_PART_MAIN);
    lv_obj_set_style_radius(button, radius, LV_PART_MAIN);
    lv_obj_set_style_bg_color(button, lv_color_hex(COLOR_PRESSED),
                              LV_PART_MAIN | LV_STATE_PRESSED);
    lv_obj_set_style_border_color(button, lv_color_hex(COLOR_PRESSED_EDGE),
                                  LV_PART_MAIN | LV_STATE_PRESSED);
    lv_obj_set_style_border_width(button, 3, LV_PART_MAIN | LV_STATE_PRESSED);

    lv_obj_t *label = create_label(button, text, &lv_font_islet_sc_20,
                                   0xFFFFFF, LV_TEXT_ALIGN_CENTER);
    lv_obj_center(label);
    if (label_out != NULL) {
        *label_out = label;
    }
    return button;
}

static void style_screen(lv_obj_t *screen)
{
    lv_obj_set_style_bg_color(screen, lv_color_hex(COLOR_BG), LV_PART_MAIN);
    lv_obj_set_style_bg_opa(screen, LV_OPA_COVER, LV_PART_MAIN);
    lv_obj_set_style_pad_all(screen, 0, LV_PART_MAIN);
    lv_obj_set_style_border_width(screen, 0, LV_PART_MAIN);
    lv_obj_remove_flag(screen, LV_OBJ_FLAG_SCROLLABLE);
}

static void set_zone_active(int8_t zone, bool active)
{
    if (zone < 0 || zone >= 4) {
        return;
    }

    lv_obj_t *box = s_ui.zones[zone];
    lv_obj_set_style_bg_color(box, lv_color_hex(active ? COLOR_ZONE_HIT : COLOR_ZONE), LV_PART_MAIN);
    lv_obj_set_style_border_color(box,
                                  lv_color_hex(active ? COLOR_ZONE_HIT_EDGE : COLOR_ZONE_EDGE),
                                  LV_PART_MAIN);
    lv_obj_set_style_border_width(box, active ? 4 : 2, LV_PART_MAIN);
    lv_obj_set_style_text_color(s_ui.zone_labels[zone],
                                lv_color_hex(active ? 0xFFFFFF : COLOR_TEXT), LV_PART_MAIN);
}

static void update_zone_label(int8_t zone)
{
    if (zone < 0 || zone >= 4) {
        return;
    }

    char text[40];
    snprintf(text, sizeof(text), "%s\n命中 %u",
             k_zone_names[zone], (unsigned)s_ui.zone_hits[zone]);
    lv_label_set_text(s_ui.zone_labels[zone], text);
}

static int8_t find_zone(int32_t x, int32_t y)
{
    for (int8_t i = 0; i < 4; i++) {
        lv_area_t area;
        lv_obj_get_coords(s_ui.zones[i], &area);
        if (x >= area.x1 && x <= area.x2 && y >= area.y1 && y <= area.y2) {
            return i;
        }
    }
    return -1;
}

static int32_t clamp_coordinate(int32_t value, int32_t limit)
{
    if (value < 0) {
        return 0;
    }
    if (value >= limit) {
        return limit - 1;
    }
    return value;
}

static void update_marker(int32_t x, int32_t y, bool visible)
{
    if (!visible) {
        if (s_ui.marker_visible) {
            lv_obj_add_flag(s_ui.marker, LV_OBJ_FLAG_HIDDEN);
            s_ui.marker_visible = false;
        }
        return;
    }

    int32_t marker_x = x - (MARKER_SIZE / 2);
    int32_t marker_y = y - (MARKER_SIZE / 2);
    const int32_t max_x = (s_ui.screen_w > MARKER_SIZE) ? s_ui.screen_w - MARKER_SIZE : 0;
    const int32_t max_y = (s_ui.screen_h > MARKER_SIZE) ? s_ui.screen_h - MARKER_SIZE : 0;
    if (marker_x < 0) {
        marker_x = 0;
    } else if (marker_x > max_x) {
        marker_x = max_x;
    }
    if (marker_y < 0) {
        marker_y = 0;
    } else if (marker_y > max_y) {
        marker_y = max_y;
    }

    if (!s_ui.marker_visible || s_ui.marker_x != marker_x || s_ui.marker_y != marker_y) {
        lv_obj_set_pos(s_ui.marker, marker_x, marker_y);
        s_ui.marker_x = marker_x;
        s_ui.marker_y = marker_y;
    }
    if (!s_ui.marker_visible) {
        lv_obj_remove_flag(s_ui.marker, LV_OBJ_FLAG_HIDDEN);
        s_ui.marker_visible = true;
    }
}

static void update_touch_readout(int32_t x, int32_t y, bool pressed)
{
    if (s_ui.have_touch_point && s_ui.last_rendered_x == x &&
            s_ui.last_rendered_y == y && s_ui.last_rendered_pressed == pressed) {
        return;
    }

    char text[64];
    snprintf(text, sizeof(text), "坐标: X=%d  Y=%d", (int)x, (int)y);
    lv_label_set_text(s_ui.coord_label, text);
    lv_label_set_text(s_ui.state_label, pressed ? "状态: 按下" : "状态: 松开");

    s_ui.have_touch_point = true;
    s_ui.last_rendered_x = x;
    s_ui.last_rendered_y = y;
    s_ui.last_rendered_pressed = pressed;
}

static void set_settings_status(const char *text, uint32_t color)
{
    lv_label_set_text(s_ui.settings_status_label, text);
    lv_obj_set_style_text_color(s_ui.settings_status_label, lv_color_hex(color), LV_PART_MAIN);
}

static void set_settings_status_for(const char *prefix, screen_orientation_t orientation,
                                    uint32_t color)
{
    char text[64];
    snprintf(text, sizeof(text), "%s: %s", prefix, orientation_name(orientation));
    set_settings_status(text, color);
}

static void update_orientation_options(void)
{
    for (int32_t i = 0; i < 2; i++) {
        const bool selected = (int32_t)s_ui.selected_orientation == i;
        lv_obj_t *button = s_ui.option_buttons[i];
        lv_obj_set_style_bg_color(button,
                                  lv_color_hex(selected ? COLOR_BUTTON : COLOR_PANEL),
                                  LV_PART_MAIN);
        lv_obj_set_style_border_color(button,
                                      lv_color_hex(selected ? COLOR_BUTTON_EDGE : COLOR_PANEL_EDGE),
                                      LV_PART_MAIN);
        lv_obj_set_style_border_width(button, selected ? 3 : 2, LV_PART_MAIN);
        lv_obj_set_style_text_color(s_ui.option_labels[i],
                                    lv_color_hex(selected ? 0xFFFFFF : COLOR_TEXT),
                                    LV_PART_MAIN);
    }
}

static void reset_main_touch_ui(void)
{
    update_marker(0, 0, false);
    set_zone_active(s_ui.active_zone, false);
    s_ui.active_zone = -1;
    s_ui.touch_was_pressed = false;
}

static void open_settings(void)
{
    if (s_ui.self_test_screen == NULL || s_ui.settings_screen == NULL) {
        return;
    }

    reset_main_touch_ui();
    if (s_ui.poll_timer != NULL) {
        lv_timer_pause(s_ui.poll_timer);
    }

    s_ui.selected_orientation = s_ui.orientation;
    s_ui.settings_locked = false;
    lv_obj_remove_state(s_ui.option_buttons[0], LV_STATE_DISABLED);
    lv_obj_remove_state(s_ui.option_buttons[1], LV_STATE_DISABLED);
    lv_obj_remove_state(s_ui.save_button, LV_STATE_DISABLED);
    lv_obj_remove_state(s_ui.back_button, LV_STATE_DISABLED);
    lv_obj_remove_state(s_ui.self_test_entry_button, LV_STATE_DISABLED);
#ifdef CONFIG_ISLET_SNAPSHOT_PREVIEW
    lv_obj_remove_state(s_ui.preview_entry_button, LV_STATE_DISABLED);
#endif
    update_orientation_options();
    set_settings_status_for("当前方向", s_ui.orientation, COLOR_MUTED);
    lv_screen_load(s_ui.settings_screen);
}

static void return_home(void)
{
    if (s_ui.settings_locked || s_ui.home_screen == NULL) {
        return;
    }

    s_ui.selected_orientation = s_ui.orientation;
    update_orientation_options();
    lv_screen_load(s_ui.has_remote_snapshot ? s_ui.home_screen : s_ui.bluetooth_screen);
    if (s_ui.poll_timer != NULL) {
        lv_timer_pause(s_ui.poll_timer);
    }
}

static void restart_timer_cb(lv_timer_t *timer)
{
    (void)timer;
    esp_restart();
}

static void touch_poll_timer_cb(lv_timer_t *timer)
{
    (void)timer;

    int32_t x = 0;
    int32_t y = 0;
    bool pressed = false;
    if (!board_touch_read(&x, &y, &pressed)) {
        return;
    }

    x = clamp_coordinate(x, s_ui.screen_w);
    y = clamp_coordinate(y, s_ui.screen_h);

    if (pressed) {
        update_touch_readout(x, y, true);
        update_marker(x, y, true);

        const int8_t zone = find_zone(x, y);
        if (!s_ui.touch_was_pressed) {
            s_ui.last_zone = zone;
            if (zone >= 0) {
                s_ui.zone_hits[zone]++;
                update_zone_label(zone);
            }
        } else if (zone >= 0) {
            s_ui.last_zone = zone;
        }
        if (zone != s_ui.active_zone) {
            set_zone_active(s_ui.active_zone, false);
            set_zone_active(zone, true);
            s_ui.active_zone = zone;

            char text[40];
            snprintf(text, sizeof(text), "当前区域: %s",
                     zone >= 0 ? k_zone_names[zone] : "无");
            lv_label_set_text(s_ui.zone_state_label, text);
        }
    } else {
        update_marker(x, y, false);
        if (s_ui.touch_was_pressed) {
            update_touch_readout(x, y, false);
            update_marker(x, y, false);

            char last_text[64];
            snprintf(last_text, sizeof(last_text), "最近松开: X=%d  Y=%d", (int)x, (int)y);
            lv_label_set_text(s_ui.last_release_label, last_text);

            set_zone_active(s_ui.active_zone, false);
            s_ui.active_zone = -1;

            char zone_text[40];
            snprintf(zone_text, sizeof(zone_text), "上次区域: %s",
                     s_ui.last_zone >= 0 ? k_zone_names[s_ui.last_zone] : "无");
            lv_label_set_text(s_ui.zone_state_label, zone_text);
        }
    }

    s_ui.touch_was_pressed = pressed;
}

static void button_event_cb(lv_event_t *event)
{
    const lv_event_code_t code = lv_event_get_code(event);

    switch (code) {
    case LV_EVENT_PRESSED:
        s_ui.button_pressed = true;
        s_ui.button_cancelled = false;
        lv_obj_set_style_text_color(s_ui.button_label, lv_color_hex(0x111827), LV_PART_MAIN);
        lv_label_set_text(s_ui.button_label, "已按下");
        lv_obj_set_style_text_color(s_ui.button_feedback, lv_color_hex(COLOR_PRESSED), LV_PART_MAIN);
        lv_label_set_text(s_ui.button_feedback, "按下反馈: 按钮已响应");
        break;

    case LV_EVENT_RELEASED:
        if (s_ui.button_pressed && !s_ui.button_cancelled) {
            lv_obj_set_style_bg_color(s_ui.button, lv_color_hex(COLOR_SUCCESS), LV_PART_MAIN);
            lv_obj_set_style_border_color(s_ui.button, lv_color_hex(COLOR_SUCCESS_EDGE), LV_PART_MAIN);
            lv_obj_set_style_text_color(s_ui.button_label, lv_color_hex(0xFFFFFF), LV_PART_MAIN);
            lv_label_set_text(s_ui.button_label, "已松开");
            lv_obj_set_style_text_color(s_ui.button_feedback,
                                        lv_color_hex(COLOR_SUCCESS_EDGE), LV_PART_MAIN);
            lv_label_set_text(s_ui.button_feedback, "松开反馈: 已触发");
        }
        s_ui.button_pressed = false;
        break;

    case LV_EVENT_CLICKED:
        s_ui.click_count++;
        s_ui.button_cancelled = false;
        lv_obj_set_style_bg_color(s_ui.button, lv_color_hex(COLOR_SUCCESS), LV_PART_MAIN);
        lv_obj_set_style_border_color(s_ui.button, lv_color_hex(COLOR_SUCCESS_EDGE), LV_PART_MAIN);
        lv_obj_set_style_text_color(s_ui.button_label, lv_color_hex(0xFFFFFF), LV_PART_MAIN);
        lv_label_set_text(s_ui.button_label, "已松开");
        lv_obj_set_style_text_color(s_ui.button_feedback,
                                    lv_color_hex(COLOR_SUCCESS_EDGE), LV_PART_MAIN);
        {
            char text[64];
            snprintf(text, sizeof(text), "点击反馈: 正常 (第 %u 次)", (unsigned)s_ui.click_count);
            lv_label_set_text(s_ui.button_feedback, text);
        }
        break;

    case LV_EVENT_PRESS_LOST:
        s_ui.button_pressed = false;
        s_ui.button_cancelled = true;
        lv_obj_set_style_bg_color(s_ui.button, lv_color_hex(COLOR_BUTTON), LV_PART_MAIN);
        lv_obj_set_style_border_color(s_ui.button, lv_color_hex(COLOR_BUTTON_EDGE), LV_PART_MAIN);
        lv_obj_set_style_text_color(s_ui.button_label, lv_color_hex(0xFFFFFF), LV_PART_MAIN);
        lv_label_set_text(s_ui.button_label, "按下测试");
        lv_obj_set_style_text_color(s_ui.button_feedback, lv_color_hex(COLOR_WARNING), LV_PART_MAIN);
        lv_label_set_text(s_ui.button_feedback, "按下已取消，请重试");
        break;

    default:
        break;
    }
}

static void settings_button_event_cb(lv_event_t *event)
{
    if (lv_event_get_code(event) == LV_EVENT_CLICKED) {
        open_settings();
    }
}

static void self_test_entry_event_cb(lv_event_t *event)
{
    if (lv_event_get_code(event) != LV_EVENT_CLICKED || s_ui.self_test_screen == NULL) {
        return;
    }

    reset_main_touch_ui();
    lv_screen_load(s_ui.self_test_screen);
    if (s_ui.poll_timer != NULL) {
        lv_timer_resume(s_ui.poll_timer);
    }
}

static void orientation_option_event_cb(lv_event_t *event)
{
    if (lv_event_get_code(event) != LV_EVENT_CLICKED || s_ui.settings_locked) {
        return;
    }

    const intptr_t option = (intptr_t)lv_event_get_user_data(event);
    s_ui.selected_orientation = option == 0 ? SCREEN_ORIENTATION_PORTRAIT
                                            : SCREEN_ORIENTATION_LANDSCAPE;
    update_orientation_options();
    set_settings_status_for("已选择", s_ui.selected_orientation, COLOR_ACCENT);
}

static void save_button_event_cb(lv_event_t *event)
{
    if (lv_event_get_code(event) != LV_EVENT_CLICKED || s_ui.settings_locked) {
        return;
    }

    if (!screen_orientation_save(s_ui.selected_orientation)) {
        set_settings_status("保存失败，未重启", COLOR_WARNING);
        return;
    }

    s_ui.orientation = s_ui.selected_orientation;
    s_ui.settings_locked = true;
    lv_obj_add_state(s_ui.option_buttons[0], LV_STATE_DISABLED);
    lv_obj_add_state(s_ui.option_buttons[1], LV_STATE_DISABLED);
    lv_obj_add_state(s_ui.save_button, LV_STATE_DISABLED);
    lv_obj_add_state(s_ui.back_button, LV_STATE_DISABLED);
    lv_obj_add_state(s_ui.self_test_entry_button, LV_STATE_DISABLED);
#ifdef CONFIG_ISLET_SNAPSHOT_PREVIEW
    lv_obj_add_state(s_ui.preview_entry_button, LV_STATE_DISABLED);
#endif
    set_settings_status("已保存，正在重启", COLOR_SUCCESS_EDGE);

    lv_timer_t *restart_timer = lv_timer_create(restart_timer_cb, 500, NULL);
    if (restart_timer != NULL) {
        lv_timer_set_repeat_count(restart_timer, 1);
    } else {
        esp_restart();
    }
}

static void back_button_event_cb(lv_event_t *event)
{
    if (lv_event_get_code(event) == LV_EVENT_CLICKED) {
        return_home();
    }
}

#ifdef CONFIG_ISLET_SNAPSHOT_PREVIEW
static islet_snapshot_demo_t s_demo;
static lv_obj_t *s_preview_screen;
static lv_obj_t *s_preview_mood;
static lv_obj_t *s_preview_counts;
static lv_obj_t *s_preview_feedback;

static bool preview_apply(void *context, const islet_snapshot_t *snapshot)
{
    (void)context;
    static const char *const moods[] = {
        [ISLET_MOOD_IDLE] = "空闲",
        [ISLET_MOOD_WORKING] = "工作中",
        [ISLET_MOOD_WAITING] = "等待",
        [ISLET_MOOD_CELEBRATING] = "已完成",
        [ISLET_MOOD_FAILED] = "失败",
    };
    unsigned mood = (unsigned)snapshot->mood;
    if (mood >= sizeof(moods) / sizeof(moods[0]) || !moods[mood]) {
        return false;
    }
    char text[80];
    snprintf(text, sizeof(text), "状态：%s", moods[mood]);
    lv_label_set_text(s_preview_mood, text);
    snprintf(text, sizeof(text), "活跃会话：%u   未读：%" PRIu32,
             (unsigned)snapshot->active_sessions, snapshot->unread);
    lv_label_set_text(s_preview_counts, text);
    return true;
}

static void preview_next(void)
{
    bool ok = islet_snapshot_demo_next(&s_demo);
    lv_label_set_text(s_preview_feedback, ok ? "样例已应用" : "应用失败，请重试");
}

static void preview_next_event(lv_event_t *event)
{
    (void)event;
    preview_next();
}

static void preview_back_event(lv_event_t *event)
{
    (void)event;
    islet_snapshot_demo_close(&s_demo);
    lv_screen_load(s_ui.settings_screen);
    if (s_ui.poll_timer != NULL) {
        lv_timer_pause(s_ui.poll_timer);
    }
}

static lv_obj_t *preview_label(lv_obj_t *card, const char *text, int32_t y, uint32_t color)
{
    lv_obj_t *label = create_label(card, text, &lv_font_islet_sc_20, color, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(label, 24, y);
    lv_obj_set_width(label, 344);
    return label;
}

static void preview_open_event(lv_event_t *event)
{
    (void)event;
    if (s_preview_screen == NULL) {
        s_preview_screen = lv_obj_create(NULL);
        style_screen(s_preview_screen);
        lv_obj_t *card = create_panel(s_preview_screen, (s_ui.screen_w - 400) / 2,
                                      (s_ui.screen_h - 306) / 2, 400, 306,
                                      COLOR_PANEL, COLOR_PANEL_EDGE, 24);
        preview_label(card, "桌宠状态预览", 24, COLOR_ACCENT);
        preview_label(card, "离线样例，未连接桌面", 56, COLOR_MUTED);
        s_preview_mood = preview_label(card, "", 108, COLOR_TEXT);
        s_preview_counts = preview_label(card, "", 142, COLOR_TEXT);
        s_preview_feedback = preview_label(card, "", 190, COLOR_MUTED);
        lv_obj_t *next = create_button(card, "下一项", 24, 232, 170, 52,
                                       COLOR_BUTTON, COLOR_BUTTON_EDGE, 14, NULL);
        lv_obj_t *back = create_button(card, "返回", 206, 232, 170, 52,
                                       COLOR_PANEL, COLOR_PANEL_EDGE, 14, NULL);
        lv_obj_add_event_cb(next, preview_next_event, LV_EVENT_CLICKED, NULL);
        lv_obj_add_event_cb(back, preview_back_event, LV_EVENT_CLICKED, NULL);
    }
    reset_main_touch_ui();
    if (s_ui.poll_timer != NULL) {
        lv_timer_pause(s_ui.poll_timer);
    }
    lv_label_set_text(s_preview_mood, "");
    lv_label_set_text(s_preview_counts, "");
    if (islet_snapshot_demo_open(&s_demo, preview_apply, NULL)) {
        preview_next();
    } else {
        lv_label_set_text(s_preview_feedback, "无法启动样例");
    }
    lv_screen_load(s_preview_screen);
}
#endif

static void create_header(lv_obj_t *screen, bool radio_enabled)
{
    const bool landscape = is_landscape();

    lv_obj_t *title = create_label(screen, "Islet Pet 触摸自检",
                                   &lv_font_islet_sc_28, COLOR_TEXT, LV_TEXT_ALIGN_LEFT);
    s_ui.test_back_button = create_button(screen, "返回",
                                         landscape ? 684 : 364, landscape ? 12 : 18,
                                         96, 42, COLOR_PANEL, COLOR_PANEL_EDGE,
                                         14, NULL);
    lv_obj_add_event_cb(s_ui.test_back_button, settings_button_event_cb,
                        LV_EVENT_CLICKED, NULL);

    char radio_text[64];
    snprintf(radio_text, sizeof(radio_text), "离线 | %s",
             radio_enabled ? "无线已启用" : "无线默认关闭");
    lv_obj_t *subtitle = create_label(screen, radio_text,
                                      &lv_font_islet_sc_20, COLOR_MUTED, LV_TEXT_ALIGN_LEFT);
    s_ui.test_subtitle_label = subtitle;

    if (landscape) {
        lv_obj_set_pos(title, 20, 12);
        lv_obj_set_size(title, 520, 40);
        lv_obj_set_pos(subtitle, 22, 58);
        lv_obj_set_size(subtitle, 360, 30);
    } else {
        lv_obj_set_pos(title, 24, 18);
        lv_obj_set_size(title, 328, 40);
        lv_obj_set_pos(subtitle, 24, 60);
        lv_obj_set_size(subtitle, 432, 30);
    }

}

static void create_info_card(lv_obj_t *screen)
{
    const bool landscape = is_landscape();
    const int32_t card_w = landscape ? 360 : 440;
    lv_obj_t *card = create_panel(screen, 20, landscape ? 94 : 98, card_w, 176,
                                  COLOR_PANEL, COLOR_PANEL_EDGE, 20);
    const int32_t inner_w = card_w - 32;

    lv_obj_t *title = create_label(card, "实时触点 | GT911",
                                   &lv_font_islet_sc_20, COLOR_ACCENT, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(title, 16, 12);
    lv_obj_set_size(title, inner_w, 26);

    s_ui.coord_label = create_label(card, "坐标: X=---  Y=---",
                                     &lv_font_islet_sc_28, COLOR_TEXT, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.coord_label, 16, 40);
    lv_obj_set_size(s_ui.coord_label, inner_w, 38);

    s_ui.state_label = create_label(card, "状态: 等待触摸",
                                     &lv_font_islet_sc_20, COLOR_TEXT, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.state_label, 16, 84);
    lv_obj_set_size(s_ui.state_label, inner_w, 26);

    s_ui.zone_state_label = create_label(card, "当前区域: 无",
                                          &lv_font_islet_sc_20, COLOR_TEXT, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.zone_state_label, 16, 112);
    lv_obj_set_size(s_ui.zone_state_label, inner_w, 26);

    s_ui.last_release_label = create_label(card, "最近松开: X=---  Y=---",
                                            &lv_font_islet_sc_20, COLOR_MUTED, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.last_release_label, 16, 140);
    lv_obj_set_size(s_ui.last_release_label, inner_w, 26);
}

static void create_region_grid(lv_obj_t *screen)
{
    const bool landscape = is_landscape();
    lv_obj_t *heading = create_label(screen, "主要区域",
                                     &lv_font_islet_sc_20, COLOR_ACCENT, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(heading, landscape ? 404 : 24, landscape ? 60 : 286);
    lv_obj_set_size(heading, landscape ? 376 : 432, 28);

    const int32_t zone_x[4] = {
        landscape ? 400 : 20,
        landscape ? 598 : 246,
        landscape ? 400 : 20,
        landscape ? 598 : 246,
    };
    const int32_t zone_y[4] = {
        landscape ? 94 : 320,
        landscape ? 94 : 320,
        landscape ? 190 : 442,
        landscape ? 190 : 442,
    };
    const int32_t zone_w = landscape ? 182 : 214;
    const int32_t zone_h = landscape ? 84 : 110;

    for (int8_t i = 0; i < 4; i++) {
        s_ui.zones[i] = create_panel(screen, zone_x[i], zone_y[i], zone_w, zone_h,
                                     COLOR_ZONE, COLOR_ZONE_EDGE, 18);
        s_ui.zone_labels[i] = create_label(s_ui.zones[i], k_zone_names[i],
                                            &lv_font_islet_sc_20, COLOR_TEXT,
                                            LV_TEXT_ALIGN_CENTER);
        lv_obj_set_style_text_line_space(s_ui.zone_labels[i], landscape ? 3 : 6, LV_PART_MAIN);
        lv_obj_center(s_ui.zone_labels[i]);
        update_zone_label(i);
    }
}

static void create_button_section(lv_obj_t *screen)
{
    const bool landscape = is_landscape();
    lv_obj_t *heading = create_label(screen, "点击反馈",
                                     &lv_font_islet_sc_20, COLOR_ACCENT, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(heading, landscape ? 24 : 24, landscape ? 288 : 566);
    lv_obj_set_size(heading, landscape ? 752 : 432, 28);

    s_ui.button = create_button(screen, "按下测试",
                                landscape ? 20 : 140, landscape ? 320 : 598,
                                landscape ? 160 : 200, 56, COLOR_BUTTON, COLOR_BUTTON_EDGE,
                                20, &s_ui.button_label);
    lv_obj_add_event_cb(s_ui.button, button_event_cb, LV_EVENT_PRESSED, NULL);
    lv_obj_add_event_cb(s_ui.button, button_event_cb, LV_EVENT_RELEASED, NULL);
    lv_obj_add_event_cb(s_ui.button, button_event_cb, LV_EVENT_CLICKED, NULL);
    lv_obj_add_event_cb(s_ui.button, button_event_cb, LV_EVENT_PRESS_LOST, NULL);

    s_ui.button_feedback = create_label(screen, "等待点击",
                                         &lv_font_islet_sc_20, COLOR_MUTED, LV_TEXT_ALIGN_CENTER);
    lv_obj_set_pos(s_ui.button_feedback, landscape ? 196 : 20, landscape ? 334 : 660);
    lv_obj_set_size(s_ui.button_feedback, landscape ? 580 : 440, 28);

    lv_obj_t *hint = create_label(screen, "轻触按钮，观察按下与松开反馈",
                                  &lv_font_islet_sc_20, COLOR_MUTED, LV_TEXT_ALIGN_CENTER);
    lv_obj_set_pos(hint, landscape ? 24 : 20, landscape ? 388 : 696);
    lv_obj_set_size(hint, landscape ? 752 : 440, 28);

    char range_text[64];
    snprintf(range_text, sizeof(range_text), "范围: X 0-%d | Y 0-%d",
             (int)(s_ui.screen_w - 1), (int)(s_ui.screen_h - 1));
    lv_obj_t *range = create_label(screen, range_text,
                                   &lv_font_islet_sc_20, COLOR_MUTED, LV_TEXT_ALIGN_CENTER);
    lv_obj_set_pos(range, landscape ? 24 : 20, landscape ? 422 : 734);
    lv_obj_set_size(range, landscape ? 752 : 440, 28);
}

static void bluetooth_toggle_event(lv_event_t *event)
{
    (void)event;
    if (islet_ble_save_enabled(!s_ui.bluetooth_on)) {
        lv_label_set_text(s_ui.bluetooth_status, "正在重启蓝牙…");
        lv_timer_t *restart = lv_timer_create(restart_timer_cb, 350, NULL);
        if (restart) lv_timer_set_repeat_count(restart, 1);
    } else lv_label_set_text(s_ui.bluetooth_status, "无法保存蓝牙开关");
}

static void pairing_event(lv_event_t *event)
{
    (void)event;
    if (s_ui.link == ISLET_UI_LINK_CONFIRM_DEVICE) {
        companion_secure_approve();
        lv_label_set_text(s_ui.bluetooth_status, "等待电脑确认");
        lv_obj_add_state(s_ui.bluetooth_action, LV_STATE_DISABLED);
    } else if (s_ui.pairing || s_ui.link == ISLET_UI_LINK_PAIRING) {
        s_ui.pairing = false;
        islet_ble_pairing(false);
        lv_label_set_text(s_ui.bluetooth_code, "");
        lv_label_set_text(s_ui.bluetooth_status, "配对已取消");
        lv_label_set_text(lv_obj_get_child(s_ui.bluetooth_action, 0), "进入配对");
    } else {
        s_ui.pairing = true;
        islet_ble_pairing(true);
        lv_label_set_text(s_ui.bluetooth_status, "请在电脑中选择连接");
        lv_label_set_text(lv_obj_get_child(s_ui.bluetooth_action, 0), "取消配对");
    }
}

static void cancel_pairing_event(lv_event_t *event)
{
    (void)event;
    s_ui.pairing = false;
    islet_ble_pairing(false);
}

static void disconnect_event(lv_event_t *event)
{
    (void)event;
    islet_ble_disconnect(true);
}

static void forget_event(lv_event_t *event)
{
    (void)event;
    companion_secure_forget();
    lv_label_set_text(s_ui.connection_settings, "已解除设备信任");
}

static void tasks_event(lv_event_t *event)
{
    if (s_ui.link != ISLET_UI_LINK_TRUSTED || s_ui.locked) return;
    uint8_t filter = (uint8_t)(uintptr_t)lv_event_get_user_data(event);
    companion_tasks_open(s_ui.home_screen, is_landscape(), s_ui.enhanced, filter);
}

static void hosts_event(lv_event_t *event)
{
    (void)event;
    if (s_ui.link == ISLET_UI_LINK_TRUSTED && s_ui.enhanced && !s_ui.locked && !s_ui.settings_locked)
        companion_hosts_open(s_ui.settings_screen, is_landscape());
}

static void home_update_mode(void)
{
    const uint32_t tick = lv_tick_get();
    s_ui.home_time += (uint32_t)(tick - s_ui.home_tick);
    s_ui.home_tick = tick;
    islet_present_update(&s_ui.home_state, &s_ui.home_input, s_ui.home_time);
}

static void home_clear_tasks(void)
{
    companion_tasks_close();
    lv_obj_clean(s_ui.work_hosts);
    lv_obj_clean(s_ui.pending_hosts);
    lv_label_set_text(s_ui.work, "");
    lv_label_set_text(s_ui.pending, "");
    lv_obj_add_flag(s_ui.work, LV_OBJ_FLAG_HIDDEN);
    lv_obj_add_flag(s_ui.pending, LV_OBJ_FLAG_HIDDEN);
    lv_obj_add_flag(s_ui.tasks_button, LV_OBJ_FLAG_HIDDEN);
    lv_obj_add_state(s_ui.tasks_button, LV_STATE_DISABLED);
}

static void home_update_caption(void)
{
    const char *caption = "";
    switch (s_ui.home_state.mode) {
    case ISLET_PRESENT_LOCKED: caption = "电脑已锁定"; break;
    case ISLET_PRESENT_COMPLETE: caption = "完成庆祝"; break;
    case ISLET_PRESENT_IDLE: caption = s_ui.mood == ISLET_MOOD_FAILED ? "出错" : "待命中"; break;
    default: break;
    }
    lv_label_set_text(s_ui.home_status_label, caption);
}

static void pet_timer(lv_timer_t *timer)
{
    (void)timer;
    if (s_ui.pairing && s_ui.link == ISLET_UI_LINK_ADVERTISING && !islet_ble_pairing_active()) {
        s_ui.pairing = false;
        lv_label_set_text(s_ui.bluetooth_status, "配对窗口已关闭");
        lv_label_set_text(lv_obj_get_child(s_ui.bluetooth_action, 0), "进入配对");
    }
    if (lv_screen_active() == s_ui.home_screen && s_ui.link == ISLET_UI_LINK_TRUSTED) {
        const islet_present_mode_t before = s_ui.home_state.mode;
        home_update_mode();
        if (before != s_ui.home_state.mode) home_update_caption();
        unsigned mood = s_ui.locked ? ISLET_MOOD_IDLE : s_ui.mood;
        if (mood == ISLET_MOOD_CELEBRATING && s_ui.home_state.mode != ISLET_PRESENT_COMPLETE)
            mood = ISLET_MOOD_IDLE;
        companion_content_tick(s_ui.pet_image, NULL, s_ui.pet_sync, mood, s_ui.reduced);
    } else if (lv_screen_active() == s_ui.settings_screen) {
        companion_content_name(s_ui.pet_name_image);
    }
}

static void home_platforms(lv_obj_t *parent, const uint8_t *counts, unsigned group)
{
    static uint8_t pixels[COMPANION_HOST_COUNT][24 * 24];
    static lv_image_dsc_t icons[COMPANION_HOST_COUNT];
    static bool initialized;
    if (!initialized) {
        for (unsigned host = 0; host < COMPANION_HOST_COUNT; ++host) {
            for (unsigned i = 0; i < sizeof(pixels[host]); ++i)
                pixels[host][i] = k_agent_icons[host][i / 8] & (128u >> (i % 8)) ? 255 : 0;
            icons[host] = (lv_image_dsc_t){.header={.magic=LV_IMAGE_HEADER_MAGIC,.cf=LV_COLOR_FORMAT_A8,.w=24,.h=24,.stride=24},
                .data_size=sizeof(pixels[host]),.data=pixels[host]};
        }
        initialized = true;
    }
    lv_obj_clean(parent);
    const unsigned slots = s_ui.enhanced ? COMPANION_HOST_COUNT : 7;
    for (unsigned host = 0; host < slots; ++host) {
        const unsigned count = counts[host * 2 + group];
        if (!count) continue;
        lv_obj_t *chip = lv_obj_create(parent);
        lv_obj_remove_style_all(chip);
        lv_obj_remove_flag(chip, LV_OBJ_FLAG_SCROLLABLE);
        lv_obj_set_size(chip, 78, 28);
        if (s_ui.enhanced) {
            lv_obj_add_flag(chip, LV_OBJ_FLAG_CLICKABLE);
            lv_obj_set_style_bg_color(chip, lv_color_hex(0x284a50), LV_STATE_PRESSED);
            lv_obj_set_style_bg_opa(chip, LV_OPA_COVER, LV_STATE_PRESSED);
            lv_obj_add_event_cb(chip, tasks_event, LV_EVENT_CLICKED, (void *)(uintptr_t)host);
        }
        lv_obj_t *icon = lv_image_create(chip);
        lv_image_set_src(icon, &icons[host]);
        lv_obj_set_style_image_recolor(icon, lv_color_hex(COLOR_MUTED), 0);
        lv_obj_set_style_image_recolor_opa(icon, LV_OPA_COVER, 0);
        lv_obj_align(icon, LV_ALIGN_LEFT_MID, 0, 0);
        lv_obj_t *label = create_label(chip, "", &lv_font_islet_sc_20, COLOR_MUTED, LV_TEXT_ALIGN_LEFT);
        lv_label_set_text_fmt(label, "%u", count);
        lv_obj_align(label, LV_ALIGN_LEFT_MID, 25, 0);
    }
}

static lv_obj_t *header_button(lv_obj_t *screen)
{
    lv_obj_t *button = create_button(screen, "设置", s_ui.screen_w - 114, 12, 94, 48,
                                     COLOR_PANEL, COLOR_PANEL_EDGE, 14, NULL);
    lv_obj_add_event_cb(button, settings_button_event_cb, LV_EVENT_CLICKED, NULL);
    return button;
}

static islet_present_layout_t lakeside_layout(void)
{
    return islet_present_layout(is_landscape() ? ISLET_PRESENT_LANDSCAPE : ISLET_PRESENT_PORTRAIT);
}

static void style_lakeside_screen(lv_obj_t *screen, const islet_present_layout_t *layout,
                                  const islet_present_palette_t *palette)
{
    style_screen(screen);
    lv_obj_set_style_bg_color(screen, lv_color_hex(palette->background), 0);
    lv_obj_set_style_bg_grad_color(screen, lv_color_hex(0x214662), 0);
    lv_obj_set_style_bg_grad_dir(screen, LV_GRAD_DIR_VER, 0);
    const int center = layout->pet_x + layout->pet_w / 2;
    for (int i = 0; i < 3; ++i) {
        const int width = 94 + i * 46;
        lv_obj_t *ripple = create_panel(screen, center - width / 2,
                                       layout->water_y + 16 + i * 6,
                                       width, 2, palette->accent, palette->accent, 1);
        lv_obj_set_style_border_width(ripple, 0, 0);
        lv_obj_set_style_bg_opa(ripple, LV_OPA_20, 0);
    }
}

static void create_bluetooth_screen(void)
{
    const islet_present_layout_t layout = lakeside_layout();
    const islet_present_palette_t palette = islet_present_palette(ISLET_PRESENT_DARK);
    s_ui.bluetooth_screen = lv_obj_create(NULL);
    lv_obj_t *screen = s_ui.bluetooth_screen;
    style_lakeside_screen(screen, &layout, &palette);

    const int center = layout.pet_x + layout.pet_w / 2;
    const int moon_y = layout.pet_y + layout.pet_h / 2;
    lv_obj_t *halo = create_panel(screen, center - 55, moon_y - 55, 110, 110,
                                 palette.accent, palette.accent, LV_RADIUS_CIRCLE);
    lv_obj_set_style_border_width(halo, 0, 0);
    lv_obj_set_style_bg_opa(halo, LV_OPA_10, 0);
    lv_obj_t *moon = create_panel(screen, center - 32, moon_y - 32, 64, 64,
                                 0xCFE4FC, palette.accent, LV_RADIUS_CIRCLE);
    lv_obj_set_style_border_width(moon, 0, 0);
    lv_obj_t *brand = create_label(screen, "Islet Pet", &lv_font_islet_sc_20, palette.accent, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(brand, 22, 23);
    lv_obj_set_height(header_button(screen), layout.touch_min);

    const int x = layout.status_x, y = layout.status_y, w = s_ui.screen_w - x - 24;
    lv_obj_t *title = create_label(screen, "蓝牙连接", &lv_font_islet_sc_28, palette.text, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(title, x, y + 18);
    s_ui.bluetooth_status = create_label(screen, "正在启动蓝牙…", &lv_font_islet_sc_20, palette.text, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.bluetooth_status, x, y + 66);
    lv_obj_set_width(s_ui.bluetooth_status, w);
    s_ui.bluetooth_code = create_label(screen, "", &lv_font_islet_sc_28, palette.accent, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.bluetooth_code, x, y + 110);
    lv_obj_set_width(s_ui.bluetooth_code, w);

    lv_obj_t *actions = lv_obj_create(screen);
    lv_obj_remove_style_all(actions);
    lv_obj_remove_flag(actions, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_pos(actions, x, y + 172);
    lv_obj_set_size(actions, w, layout.primary_height);
    lv_obj_set_style_pad_column(actions, 12, 0);
    lv_obj_set_flex_flow(actions, LV_FLEX_FLOW_ROW);
    s_ui.bluetooth_action = create_button(actions, "进入配对", 0, 0, 1, layout.primary_height,
                                          0x2259A7, palette.primary, 14, NULL);
    lv_obj_add_event_cb(s_ui.bluetooth_action, pairing_event, LV_EVENT_CLICKED, NULL);
    lv_obj_set_flex_grow(s_ui.bluetooth_action, 1);
    s_ui.bluetooth_cancel = create_button(actions, "取消确认", 0, 0, 1, layout.primary_height,
                                          COLOR_PANEL, COLOR_PANEL_EDGE, 14, NULL);
    lv_obj_add_event_cb(s_ui.bluetooth_cancel, cancel_pairing_event, LV_EVENT_CLICKED, NULL);
    lv_obj_set_flex_grow(s_ui.bluetooth_cancel, 1);
    lv_obj_add_flag(s_ui.bluetooth_cancel, LV_OBJ_FLAG_HIDDEN);

    const char *toggle = s_ui.bluetooth_on ? "关闭蓝牙" : "开启蓝牙";
    lv_obj_t *button = create_button(screen, toggle, x, y + 252, w, layout.touch_min,
                                      COLOR_PANEL, COLOR_PANEL_EDGE, 14, NULL);
    lv_obj_add_event_cb(button, bluetooth_toggle_event, LV_EVENT_CLICKED, NULL);
}

static void create_home_screen(void)
{
    const islet_present_layout_t layout = lakeside_layout();
    const islet_present_palette_t palette = islet_present_palette(ISLET_PRESENT_DARK);
    islet_present_init(&s_ui.home_state);
    s_ui.home_screen = lv_screen_active();
    style_lakeside_screen(s_ui.home_screen, &layout, &palette);
    s_ui.home_badge_label = create_label(s_ui.home_screen, "已连接", &lv_font_islet_sc_20, 0x96f6e0, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.home_badge_label, 22, 23);
    s_ui.settings_button = header_button(s_ui.home_screen);
    lv_obj_set_height(s_ui.settings_button, layout.touch_min);
    lv_obj_t *pet_panel = create_panel(s_ui.home_screen, layout.pet_x, layout.pet_y,
                                      layout.pet_w, layout.pet_h + 28,
                                      palette.background, palette.background, 0);
    lv_obj_set_style_bg_opa(pet_panel, LV_OPA_TRANSP, 0);
    lv_obj_set_style_border_width(pet_panel, 0, 0);
    s_ui.pet_image = lv_image_create(pet_panel);
    lv_obj_align(s_ui.pet_image, LV_ALIGN_CENTER, 0, -14);
    s_ui.pet_sync = create_label(s_ui.home_screen, "", &lv_font_islet_sc_20, palette.text, LV_TEXT_ALIGN_CENTER);
    lv_obj_set_width(s_ui.pet_sync, layout.pet_w);
    lv_obj_set_pos(s_ui.pet_sync, layout.pet_x, layout.water_y + 39);
    const int x = layout.status_x, y = layout.status_y, w = s_ui.screen_w - x - 24;
    s_ui.work = create_label(s_ui.home_screen, "工作中 0", &lv_font_islet_sc_28, palette.text, LV_TEXT_ALIGN_LEFT);
    s_ui.work_hosts = lv_obj_create(s_ui.home_screen);
    s_ui.pending = create_label(s_ui.home_screen, "待处理 0", &lv_font_islet_sc_28, 0xffc576, LV_TEXT_ALIGN_LEFT);
    s_ui.pending_hosts = lv_obj_create(s_ui.home_screen);
    lv_obj_set_pos(s_ui.work, x, y + 18);
    lv_obj_set_pos(s_ui.pending, x, y + 124);
    lv_obj_t *groups[] = {s_ui.work_hosts, s_ui.pending_hosts};
    for (unsigned i = 0; i < 2; ++i) {
        lv_obj_remove_style_all(groups[i]);
        lv_obj_remove_flag(groups[i], LV_OBJ_FLAG_SCROLLABLE);
        lv_obj_set_size(groups[i], w, 58);
        lv_obj_set_style_pad_column(groups[i], 4, 0);
        lv_obj_set_style_pad_row(groups[i], 2, 0);
        lv_obj_set_flex_flow(groups[i], LV_FLEX_FLOW_ROW_WRAP);
        lv_obj_set_pos(groups[i], x, y + (i == 0 ? 62 : 166));
    }
    s_ui.home_status_label = create_label(s_ui.home_screen, "等待电脑同步", &lv_font_islet_sc_28, palette.text, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.home_status_label, x, y + 18);
    lv_obj_set_width(s_ui.home_status_label, w);
    s_ui.tasks_button = create_button(s_ui.home_screen, "查看待办", x,
                                      s_ui.screen_h - layout.primary_height - 22, w,
                                      layout.primary_height, 0x2259A7, palette.primary, 16, NULL);
    lv_obj_add_event_cb(s_ui.tasks_button, tasks_event, LV_EVENT_CLICKED, (void *)(uintptr_t)COMPANION_ALL_HOSTS);
    lv_obj_add_state(s_ui.tasks_button, LV_STATE_DISABLED);
    lv_timer_create(pet_timer, 70, NULL);
}

static void create_settings_screen(void)
{
    const bool landscape = is_landscape();
    s_ui.settings_screen = lv_obj_create(NULL);
    style_screen(s_ui.settings_screen);

    int32_t card_w = landscape ? s_ui.screen_w - 40 : 440;
    int32_t card_h = s_ui.screen_h - 24;
    if (card_w > s_ui.screen_w - 32) {
        card_w = s_ui.screen_w - 32;
    }
    if (card_h > s_ui.screen_h - 24) {
        card_h = s_ui.screen_h - 24;
    }
    const int32_t card_x = (s_ui.screen_w - card_w) / 2;
    const int32_t card_y = (s_ui.screen_h - card_h) / 2;

    lv_obj_t *card = create_panel(s_ui.settings_screen, card_x, card_y, card_w, card_h,
                                  COLOR_PANEL, COLOR_PANEL_EDGE, 24);
    const int32_t left_x = 24;
    const int32_t left_w = landscape ? 352 : card_w - 48;

    lv_obj_t *title = create_label(card, "设置",
                                   &lv_font_islet_sc_20, COLOR_TEXT, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(title, 24, landscape ? 16 : 20);
    lv_obj_set_size(title, card_w - 48, 32);

    lv_obj_t *section = create_label(card, "屏幕方向",
                                     &lv_font_islet_sc_20, COLOR_ACCENT, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(section, left_x, landscape ? 58 : 46);
    lv_obj_set_size(section, left_w, 28);

    lv_obj_t *instruction = create_label(card, "请选择屏幕方向",
                                         &lv_font_islet_sc_20, COLOR_MUTED, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(instruction, left_x, landscape ? 86 : 74);
    lv_obj_set_size(instruction, left_w, 28);

    const int32_t option_y = landscape ? 118 : 108;
    const int32_t option_w = (left_w - 12) / 2;
    const int32_t option_h = landscape ? 64 : 70;
    s_ui.option_buttons[0] = create_button(card, "竖屏", left_x, option_y, option_w, option_h,
                                           COLOR_PANEL, COLOR_PANEL_EDGE, 16,
                                           &s_ui.option_labels[0]);
    s_ui.option_buttons[1] = create_button(card, "横屏", left_x + option_w + 12, option_y,
                                           option_w, option_h, COLOR_PANEL, COLOR_PANEL_EDGE,
                                           16, &s_ui.option_labels[1]);
    lv_obj_add_event_cb(s_ui.option_buttons[0], orientation_option_event_cb,
                        LV_EVENT_CLICKED, (void *)(intptr_t)0);
    lv_obj_add_event_cb(s_ui.option_buttons[1], orientation_option_event_cb,
                        LV_EVENT_CLICKED, (void *)(intptr_t)1);

    s_ui.settings_status_label = create_label(card, "当前方向: 竖屏",
                                              &lv_font_islet_sc_20, COLOR_MUTED,
                                              LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.settings_status_label, left_x, landscape ? 190 : 183);
    lv_obj_set_size(s_ui.settings_status_label, left_w, 30);

    lv_obj_t *note = create_label(card, "保存后重启生效",
                                  &lv_font_islet_sc_20, COLOR_MUTED, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(note, left_x, landscape ? 218 : 213);
    lv_obj_set_size(note, left_w, 28);

    s_ui.save_button = create_button(card, "保存并重启", left_x, landscape ? 256 : 247,
                                     left_w, landscape ? 58 : 62,
                                     COLOR_BUTTON, COLOR_BUTTON_EDGE, 18, NULL);
    lv_obj_add_event_cb(s_ui.save_button, save_button_event_cb, LV_EVENT_CLICKED, NULL);

    s_ui.back_button = create_button(card, "返回", left_x, landscape ? 340 : 690,
                                     left_w, landscape ? 52 : 56,
                                     COLOR_PANEL, COLOR_PANEL_EDGE, 16, NULL);
    lv_obj_add_event_cb(s_ui.back_button, back_button_event_cb, LV_EVENT_CLICKED, NULL);

    const int32_t tools_x = landscape ? 408 : 24;
    const int32_t tools_w = landscape ? card_w - 432 : card_w - 48;
    const int connection_y = landscape ? 55 : 328;
    s_ui.connection_settings = create_label(card, "设备连接", &lv_font_islet_sc_20, COLOR_ACCENT, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.connection_settings, tools_x, connection_y);
    s_ui.pet_name = create_label(card, "当前宠物", &lv_font_islet_sc_20, COLOR_MUTED, LV_TEXT_ALIGN_LEFT);
    lv_obj_set_pos(s_ui.pet_name, tools_x, connection_y+36);
    s_ui.pet_name_image = lv_image_create(card);
    lv_obj_set_pos(s_ui.pet_name_image, tools_x+92, connection_y+36);
    lv_obj_set_style_image_recolor(s_ui.pet_name_image, lv_color_hex(COLOR_TEXT), 0);
    lv_obj_set_style_image_recolor_opa(s_ui.pet_name_image, LV_OPA_COVER, 0);
    lv_obj_t *bluetooth = create_button(card, s_ui.bluetooth_on ? "关闭蓝牙" : "开启蓝牙",
        tools_x, connection_y+74, tools_w, 48, COLOR_PANEL, COLOR_PANEL_EDGE, 14, NULL);
    lv_obj_add_event_cb(bluetooth, bluetooth_toggle_event, LV_EVENT_CLICKED, NULL);
    s_ui.disconnect = create_button(card, "断开连接", tools_x, connection_y+132,
        tools_w, 48, COLOR_PANEL, COLOR_PANEL_EDGE, 14, NULL);
    lv_obj_add_event_cb(s_ui.disconnect, disconnect_event, LV_EVENT_CLICKED, NULL);
    s_ui.forget = create_button(card, "解除信任", tools_x, connection_y+190,
        tools_w, 48, COLOR_PANEL, COLOR_PANEL_EDGE, 14, NULL);
    lv_obj_add_event_cb(s_ui.forget, forget_event, LV_EVENT_CLICKED, NULL);
    s_ui.hosts_button = create_button(card, "宿主接入", tools_x, connection_y+248,
        tools_w, 48, COLOR_PANEL, COLOR_PANEL_EDGE, 14, NULL);
    lv_obj_add_event_cb(s_ui.hosts_button, hosts_event, LV_EVENT_CLICKED, NULL);
    lv_obj_add_state(s_ui.hosts_button, LV_STATE_DISABLED);
    const int32_t tools_y = connection_y + 306;
    int32_t test_x = tools_x, test_w = tools_w;
#ifdef CONFIG_ISLET_SNAPSHOT_PREVIEW
    s_ui.preview_entry_button = create_button(card, "状态预览", tools_x, tools_y,
                                              (tools_w - 10) / 2, 48,
                                              COLOR_PANEL, COLOR_PANEL_EDGE, 16,
                                              NULL);
    lv_obj_add_event_cb(s_ui.preview_entry_button, preview_open_event,
                        LV_EVENT_CLICKED, NULL);
    test_w = (tools_w - 10) / 2;
    test_x += test_w + 10;
#endif
    s_ui.self_test_entry_button = create_button(card, "触摸自检", test_x, tools_y,
                                                test_w, 48,
                                                COLOR_PANEL, COLOR_PANEL_EDGE, 16, NULL);
    lv_obj_add_event_cb(s_ui.self_test_entry_button, self_test_entry_event_cb,
                        LV_EVENT_CLICKED, NULL);

    update_orientation_options();
}

void islet_ui_create(bool radio_enabled, screen_orientation_t orientation)
{
    lv_display_t *display = lv_display_get_default();
    int32_t screen_w = display != NULL ? lv_display_get_horizontal_resolution(display) : 480;
    int32_t screen_h = display != NULL ? lv_display_get_vertical_resolution(display) : 800;
    if (screen_w <= 0 || screen_h <= 0) {
        screen_w = 480;
        screen_h = 800;
    }
    if (orientation != SCREEN_ORIENTATION_LANDSCAPE) {
        orientation = SCREEN_ORIENTATION_PORTRAIT;
    }

    s_ui = (touch_ui_t){
        .active_zone = -1,
        .last_zone = -1,
        .screen_w = screen_w,
        .screen_h = screen_h,
        .orientation = orientation,
        .selected_orientation = orientation,
        .bluetooth_on = radio_enabled,
        .locked = true,
    };

    create_home_screen();
    create_bluetooth_screen();

    s_ui.self_test_screen = lv_obj_create(NULL);
    style_screen(s_ui.self_test_screen);

    create_header(s_ui.self_test_screen, radio_enabled);
    create_info_card(s_ui.self_test_screen);
    create_region_grid(s_ui.self_test_screen);
    create_button_section(s_ui.self_test_screen);

    s_ui.marker = lv_obj_create(s_ui.self_test_screen);
    lv_obj_set_size(s_ui.marker, MARKER_SIZE, MARKER_SIZE);
    lv_obj_set_style_bg_color(s_ui.marker, lv_color_hex(COLOR_MARKER), LV_PART_MAIN);
    lv_obj_set_style_bg_opa(s_ui.marker, LV_OPA_80, LV_PART_MAIN);
    lv_obj_set_style_border_color(s_ui.marker, lv_color_hex(COLOR_MARKER_EDGE), LV_PART_MAIN);
    lv_obj_set_style_border_width(s_ui.marker, 3, LV_PART_MAIN);
    lv_obj_set_style_radius(s_ui.marker, LV_RADIUS_CIRCLE, LV_PART_MAIN);
    lv_obj_set_style_pad_all(s_ui.marker, 0, LV_PART_MAIN);
    lv_obj_remove_flag(s_ui.marker, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_remove_flag(s_ui.marker, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_add_flag(s_ui.marker, LV_OBJ_FLAG_HIDDEN);
    lv_obj_move_foreground(s_ui.marker);

    create_settings_screen();
    lv_screen_load(s_ui.bluetooth_screen);
    islet_ui_set_link(radio_enabled ? ISLET_UI_LINK_STARTING : ISLET_UI_LINK_DISABLED, 0);
    lv_obj_update_layout(s_ui.home_screen);
    lv_obj_update_layout(s_ui.self_test_screen);
    lv_obj_update_layout(s_ui.settings_screen);
    s_ui.poll_timer = lv_timer_create(touch_poll_timer_cb, 30, NULL);
    if (s_ui.poll_timer != NULL) {
    lv_timer_pause(s_ui.poll_timer);
    }
}

void islet_ui_set_link(islet_ui_link_t link, uint32_t passkey)
{
    if (!s_ui.bluetooth_screen) return;
    s_ui.link = link;
    const bool online = link == ISLET_UI_LINK_TRUSTED;
    const char *status = "等待电脑连接";
    const char *action = s_ui.pairing ? "取消配对" : "进入配对";
    switch (link) {
    case ISLET_UI_LINK_DISABLED: status = "蓝牙已关闭"; break;
    case ISLET_UI_LINK_STARTING: status = "正在启动蓝牙…"; break;
    case ISLET_UI_LINK_CONNECTED: status = "正在建立连接"; break;
    case ISLET_UI_LINK_PAIRING: status = "在电脑输入蓝牙配对码"; action = "取消配对"; break;
    case ISLET_UI_LINK_SECURED:
    case ISLET_UI_LINK_READY: status = "蓝牙已连接 · 等待电脑"; break;
    case ISLET_UI_LINK_CONFIRM_DEVICE: status = "核对电脑上的设备确认码"; action = "确认设备"; break;
    case ISLET_UI_LINK_TRUSTED: status = "已信任设备"; s_ui.pairing = false; break;
    case ISLET_UI_LINK_SECURE_FAILED: status = "设备验证失败，请重新连接"; break;
    case ISLET_UI_LINK_ERROR: status = "蓝牙不可用"; break;
    default: break;
    }
    lv_label_set_text(s_ui.bluetooth_status, status);
    lv_label_set_text(s_ui.connection_settings, status);
    lv_label_set_text(lv_obj_get_child(s_ui.bluetooth_action, 0), action);
    if (link == ISLET_UI_LINK_CONFIRM_DEVICE) {
        lv_obj_remove_flag(s_ui.bluetooth_cancel, LV_OBJ_FLAG_HIDDEN);
    } else {
        lv_obj_add_flag(s_ui.bluetooth_cancel, LV_OBJ_FLAG_HIDDEN);
    }
    lv_label_set_text(s_ui.bluetooth_code, "");
    if (link == ISLET_UI_LINK_PAIRING || link == ISLET_UI_LINK_CONFIRM_DEVICE) {
        char code[16];
        snprintf(code, sizeof(code), "%06" PRIu32, passkey);
        lv_label_set_text(s_ui.bluetooth_code, code);
    }
    if (s_ui.bluetooth_on) lv_obj_remove_state(s_ui.bluetooth_action, LV_STATE_DISABLED);
    else lv_obj_add_state(s_ui.bluetooth_action, LV_STATE_DISABLED);
    if (online) {
        lv_obj_remove_state(s_ui.disconnect, LV_STATE_DISABLED);
        lv_obj_remove_state(s_ui.forget, LV_STATE_DISABLED);
    } else {
        s_ui.has_remote_snapshot = false;
        s_ui.enhanced = false;
        lv_obj_add_state(s_ui.hosts_button, LV_STATE_DISABLED);
        s_ui.locked = true;
        s_ui.mood = 0;
        s_ui.home_input = (islet_present_input_t){0};
        home_update_mode();
        home_clear_tasks();
        home_update_caption();
        lv_obj_add_state(s_ui.disconnect, LV_STATE_DISABLED);
        lv_obj_remove_state(s_ui.forget, LV_STATE_DISABLED);
        if (lv_screen_active() == s_ui.home_screen) lv_screen_load(s_ui.bluetooth_screen);
    }
    if (s_ui.test_subtitle_label) lv_label_set_text(s_ui.test_subtitle_label, status);
}

bool islet_ui_companion_message(uint8_t type, const uint8_t *data, size_t size)
{
    if (type != 3) return s_ui.link != ISLET_UI_LINK_TRUSTED || s_ui.locked || companion_tasks_message(type, data, size);
    if ((size != 17 && size != 19) || data[0] > 1 || data[1] > 4 || data[2] > 1) return false;
    if (s_ui.link != ISLET_UI_LINK_TRUSTED) return true;
    const bool prior_enhanced = s_ui.enhanced;
    const islet_present_input_t prior = s_ui.home_input;
    const islet_present_state_t prior_state = s_ui.home_state;
    s_ui.enhanced = size == 19;
    s_ui.locked = data[0] != 0;
    if (s_ui.enhanced && !s_ui.locked) lv_obj_remove_state(s_ui.hosts_button, LV_STATE_DISABLED);
    else lv_obj_add_state(s_ui.hosts_button, LV_STATE_DISABLED);
    s_ui.mood = data[1];
    s_ui.reduced = data[2]!=0;
    s_ui.home_input = (islet_present_input_t){
        .locked = s_ui.locked,
        .connected = true,
        .reduced_motion = s_ui.reduced,
        .completed = !s_ui.locked && s_ui.mood == ISLET_MOOD_CELEBRATING,
    };
    unsigned counts[2] = {0};
    if (!s_ui.locked) {
        for (size_t host = 0; host < (size - 3) / 2; ++host) {
            s_ui.home_input.working[host] = data[3 + host * 2];
            s_ui.home_input.pending[host] = data[4 + host * 2];
            counts[0] += s_ui.home_input.working[host];
            counts[1] += s_ui.home_input.pending[host];
        }
    }
    home_update_mode();
    if (islet_present_requires_clear(&prior_state, &s_ui.home_state, &s_ui.home_input)) {
        home_clear_tasks();
    } else {
        if (prior_enhanced != s_ui.enhanced ||
            memcmp(prior.working, s_ui.home_input.working, sizeof(prior.working)) != 0) {
            lv_label_set_text_fmt(s_ui.work, "工作中 %u", counts[0]);
            home_platforms(s_ui.work_hosts, data + 3, 0);
        }
        if (prior_enhanced != s_ui.enhanced ||
            memcmp(prior.pending, s_ui.home_input.pending, sizeof(prior.pending)) != 0) {
            lv_label_set_text_fmt(s_ui.pending, "待处理 %u", counts[1]);
            home_platforms(s_ui.pending_hosts, data + 3, 1);
        }
        if (counts[0]) lv_obj_remove_flag(s_ui.work, LV_OBJ_FLAG_HIDDEN);
        else lv_obj_add_flag(s_ui.work, LV_OBJ_FLAG_HIDDEN);
        if (counts[1]) {
            lv_obj_remove_flag(s_ui.pending, LV_OBJ_FLAG_HIDDEN);
            lv_obj_remove_flag(s_ui.tasks_button, LV_OBJ_FLAG_HIDDEN);
            lv_obj_remove_state(s_ui.tasks_button, LV_STATE_DISABLED);
        } else {
            lv_obj_add_flag(s_ui.pending, LV_OBJ_FLAG_HIDDEN);
            lv_obj_add_flag(s_ui.tasks_button, LV_OBJ_FLAG_HIDDEN);
            lv_obj_add_state(s_ui.tasks_button, LV_STATE_DISABLED);
        }
    }
    home_update_caption();
    lv_label_set_text(s_ui.home_badge_label, !s_ui.locked && counts[1] ? "有待办" : "已连接");
    lv_obj_set_style_text_color(s_ui.home_badge_label, lv_color_hex(!s_ui.locked && counts[1] ? 0xffc576 : 0x96f6e0), 0);
    s_ui.has_remote_snapshot = true;
    if (lv_screen_active() == s_ui.bluetooth_screen) lv_screen_load(s_ui.home_screen);
    return true;
}

bool islet_ui_apply_snapshot(const islet_snapshot_t *snapshot)
{
    if (snapshot == NULL || s_ui.home_status_label == NULL) {
        return false;
    }
    const char *mood = NULL;
    switch (snapshot->mood) {
    case ISLET_MOOD_IDLE:
        mood = "待机";
        break;
    case ISLET_MOOD_WORKING:
        mood = "工作中";
        break;
    case ISLET_MOOD_WAITING:
        mood = "等待回应";
        break;
    case ISLET_MOOD_CELEBRATING:
        mood = "完成庆祝";
        break;
    case ISLET_MOOD_FAILED:
        mood = "出错";
        break;
    default:
        return false;
    }

    char status[80];
    const int written = snprintf(status, sizeof(status), "%s\n会话%u · 未读%u",
                                 mood, (unsigned)snapshot->active_sessions,
                                 (unsigned)snapshot->unread);
    if (written <= 0 || (size_t)written >= sizeof(status)) {
        return false;
    }
    lv_label_set_text(s_ui.home_status_label, status);
    if (s_ui.link != ISLET_UI_LINK_TRUSTED) {
        lv_label_set_text(s_ui.bluetooth_status, "已连接 · 请升级电脑应用");
        lv_label_set_text(s_ui.home_badge_label, "基础连接");
        return true;
    }
    s_ui.remote_snapshot = *snapshot;
    s_ui.has_remote_snapshot = true;
    return true;
}
