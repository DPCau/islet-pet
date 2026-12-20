#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../../main/touch_self_test.c"
#include "../../main/companion_tasks.c"
#include "misc/lv_text_private.h"
static unsigned last_type;
static size_t sent_size;
static uint8_t sent[48];
bool companion_secure_send(uint8_t type, const uint8_t *data, size_t size) {
    assert(size >= 4 && size <= sizeof(sent));
    memcpy(sent, data, size);
    last_type = type;
    sent_size = size;
    return true;
}
void companion_secure_approve(void) {}
void companion_secure_forget(void) {}
void islet_ble_disconnect(bool pause) { (void)pause; }
void islet_ble_pairing(bool allow) { (void)allow; }
bool islet_ble_pairing_active(void) { return true; }
bool islet_ble_save_enabled(bool enabled) { (void)enabled; return true; }
void companion_content_name(lv_obj_t *target) { (void)target; }
void companion_content_tick(lv_obj_t *pet, lv_obj_t *settings_pet, lv_obj_t *status, unsigned mood, bool reduced) {
    (void)pet; (void)settings_pet; (void)status; (void)mood; (void)reduced;
}

#include "misc/lv_timer_private.h"

static int saves, restarts;
static bool save_ok;
static bool pressed;
static lv_point_t point;
static screen_orientation_t saved;
static int framebuffer_width, framebuffer_height;
static uint16_t framebuffer[800 * 800];
static const char *shot_dir;

static void log_message(lv_log_level_t level, const char *message)
{
    if (level >= LV_LOG_LEVEL_WARN) fputs(message, stderr);
}

void esp_restart(void) { ++restarts; }
bool screen_orientation_save(screen_orientation_t value)
{
    ++saves;
    if (save_ok) saved = value;
    return save_ok;
}
bool board_touch_read(int32_t *x, int32_t *y, bool *p)
{
    *x = point.x;
    *y = point.y;
    *p = pressed;
    return true;
}
static void flush(lv_display_t *d, const lv_area_t *a, uint8_t *p)
{
    const int32_t width = a->x2 - a->x1 + 1;
    const uint16_t *pixels = (const uint16_t *)p;
    for (int32_t y = a->y1; y <= a->y2; ++y) {
        memcpy(&framebuffer[y * framebuffer_width + a->x1],
               &pixels[(y - a->y1) * width], (size_t)width * sizeof(uint16_t));
    }
    lv_display_flush_ready(d);
}
static void save_ppm(const char *name)
{
    if (shot_dir == NULL) return;
    lv_display_t *display = lv_display_get_default();
    lv_obj_invalidate(lv_screen_active());
    lv_refr_now(display);
    char path[512];
    int n = snprintf(path, sizeof(path), "%s/%s.ppm", shot_dir, name);
    assert(n > 0 && (size_t)n < sizeof(path));
    FILE *file = fopen(path, "wb");
    assert(file != NULL);
    fprintf(file, "P6\n%d %d\n255\n", framebuffer_width, framebuffer_height);
    for (int y = 0; y < framebuffer_height; ++y) {
        for (int x = 0; x < framebuffer_width; ++x) {
            uint16_t v = framebuffer[y * framebuffer_width + x];
            unsigned char rgb[3] = {
                (unsigned char)(((v >> 11) & 31) * 255 / 31),
                (unsigned char)(((v >> 5) & 63) * 255 / 63),
                (unsigned char)((v & 31) * 255 / 31),
            };
            fwrite(rgb, 1, sizeof(rgb), file);
        }
    }
    fclose(file);
}
static void pointer(lv_indev_t *i, lv_indev_data_t *data)
{
    (void)i;
    data->point = point;
    data->state = pressed ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED;
}
static void check_widget(lv_obj_t *obj, int w, int h)
{
    lv_area_t a;
    lv_obj_get_coords(obj, &a);
    if (a.x1 < 0 || a.y1 < 0 || a.x2 >= w || a.y2 >= h) {
        fprintf(stderr, "widget out of screen: (%d,%d)-(%d,%d) in %dx%d\n",
                (int)a.x1, (int)a.y1, (int)a.x2, (int)a.y2, w, h);
        abort();
    }
    if (lv_obj_check_type(obj, &lv_label_class)) {
        const lv_font_t *font = lv_obj_get_style_text_font(obj, LV_PART_MAIN);
        const char *text = lv_label_get_text(obj);
        lv_point_t size;
        int32_t letter_space = lv_obj_get_style_text_letter_space(obj, LV_PART_MAIN);
        int32_t line_space = lv_obj_get_style_text_line_space(obj, LV_PART_MAIN);
        int32_t width = lv_obj_get_content_width(obj), height = lv_obj_get_content_height(obj);
        lv_text_get_size(&size, text, font, letter_space, line_space, width, LV_TEXT_FLAG_NONE);
        if (size.x > width || size.y > height) {
            fprintf(stderr, "text clipped: measured %dx%d, bounds %dx%d: %s\n",
                    size.x, size.y, width, height, text);
            abort();
        }
        uint32_t offset = 0;
        while (text[offset]) {
            uint32_t ch = lv_text_encoded_next(text, &offset);
            if (ch == '\n') continue;
            lv_font_glyph_dsc_t dsc;
            if (!lv_font_get_glyph_dsc(font, &dsc, ch, 0) || dsc.is_placeholder) {
                fprintf(stderr, "missing U+%04X in %s\n", (unsigned)ch, text);
                abort();
            }
        }
    }
    for (uint32_t i = 0; i < lv_obj_get_child_count(obj); ++i) {
        check_widget(lv_obj_get_child(obj, i), w, h);
    }
}
static bool has_label(lv_obj_t *obj, const char *text)
{
    if (lv_obj_check_type(obj, &lv_label_class) && strcmp(lv_label_get_text(obj), text) == 0) {
        return true;
    }
    for (uint32_t i = 0; i < lv_obj_get_child_count(obj); ++i) {
        if (has_label(lv_obj_get_child(obj, i), text)) return true;
    }
    return false;
}
static void click(lv_indev_t *input, lv_obj_t *target)
{
    lv_obj_update_layout(lv_screen_active());
    lv_area_t area;
    lv_obj_get_coords(target, &area);
    point = (lv_point_t) {(area.x1 + area.x2) / 2, (area.y1 + area.y2) / 2};
    pressed = true;
    lv_indev_read(input);
    pressed = false;
    lv_indev_read(input);
}
// Wrap synthetic text pixels in the same compressed envelope as boardRenderer.
static void reply(uint8_t *data, size_t offset, unsigned height)
{
    unsigned width = s.wide ? 728 : 424;
    put32(data, s.pending_nonce);
    data[offset] = (uint8_t)width;
    data[offset+1] = (uint8_t)(width>>8);
    data[offset+2] = (uint8_t)height;
    data[offset+3] = (uint8_t)(height>>8);
    static const uint8_t pixels[91 * 290];
    unsigned long bytes = 256;
    assert(compress(data+offset+5, &bytes, pixels, width/8*height) == Z_OK);
    assert(companion_tasks_message(21, data, offset+5+bytes));
    assert(!s.waiting);
}

static void open_first(lv_indev_t *indev)
{
    uint8_t list[512] = {0};
    list[5] = 1;
    put32(list+7, 71);
    put32(list+11, 55000);
    reply(list, 15, 58);
    assert(has_label(s.body, "00:55"));
    click(indev, lv_obj_get_child(lv_obj_get_child(s.body, 0), 0));
    assert(s.view == 1 && s.token == 71 && s.waiting);
}

static void permission(uint32_t time)
{
    uint8_t detail[512] = {0};
    detail[4] = 1;
    put32(detail+5, 71);
    detail[9] = 2;
    detail[10] = 1;
    detail[12] = 2;
    put32(detail+15, time);
    reply(detail, 19, 189);
}

int main(int argc, char **argv)
{
    assert(argc == 2 || argc == 3);
    bool landscape = argv[1][0] == 'l';
    shot_dir = argc == 3 ? argv[2] : NULL;
    int w = landscape ? 800 : 480, h = landscape ? 480 : 800;
    framebuffer_width = w;
    framebuffer_height = h;
    const screen_orientation_t start = landscape ? SCREEN_ORIENTATION_LANDSCAPE : SCREEN_ORIENTATION_PORTRAIT;
    lv_init();
    lv_log_register_print_cb(log_message);
    lv_display_t *display = lv_display_create(w, h);
    _Alignas(64) static uint16_t buffer[800 * 30];
    lv_display_set_buffers(display, buffer, NULL, sizeof(buffer), LV_DISPLAY_RENDER_MODE_PARTIAL);
    lv_display_set_flush_cb(display, flush);
    lv_indev_t *indev = lv_indev_create();
    lv_indev_set_type(indev, LV_INDEV_TYPE_POINTER);
    lv_indev_set_read_cb(indev, pointer);
    islet_ui_create(true, start);
    assert(lv_screen_active() == s_ui.bluetooth_screen);
    assert(lv_obj_get_style_bg_grad_dir(s_ui.bluetooth_screen, 0) == LV_GRAD_DIR_VER);
    assert(has_label(s_ui.bluetooth_screen, "Islet Pet"));
    islet_ui_set_link(ISLET_UI_LINK_ADVERTISING, 0);
    assert(has_label(s_ui.bluetooth_screen, "等待电脑连接"));
    lv_obj_update_layout(s_ui.bluetooth_screen);
    assert(lv_obj_get_height(s_ui.bluetooth_action) >= ISLET_PRESENT_TOUCH_MIN);
    const int32_t pairing_width = lv_obj_get_width(s_ui.bluetooth_action);
    click(indev, s_ui.bluetooth_action);
    assert(s_ui.pairing && has_label(s_ui.bluetooth_screen, "取消配对"));
    save_ppm("bluetooth");
    islet_ui_set_link(ISLET_UI_LINK_CONFIRM_DEVICE, 123456);
    lv_obj_update_layout(s_ui.bluetooth_screen);
    assert(!lv_obj_has_flag(s_ui.bluetooth_cancel, LV_OBJ_FLAG_HIDDEN));
    assert(lv_obj_get_width(s_ui.bluetooth_action) < pairing_width);
    assert(lv_obj_get_height(s_ui.bluetooth_cancel) >= ISLET_PRESENT_TOUCH_MIN);
    assert(has_label(s_ui.bluetooth_screen, "123456"));
    check_widget(s_ui.bluetooth_screen, w, h);
    save_ppm("confirm");
    islet_ui_set_link(ISLET_UI_LINK_TRUSTED, 0);
    assert(lv_screen_active() == s_ui.bluetooth_screen);
    uint8_t summary[19] = {0, 1, 0};
    memset(summary+3, 1, 16);
    assert(islet_ui_companion_message(3, summary, 17));
    assert(has_label(s_ui.home_screen, "待处理 7") && !s_ui.enhanced);
    assert(lv_obj_has_state(s_ui.hosts_button, LV_STATE_DISABLED));
    click(indev, s_ui.tasks_button);
    assert(last_type == 20 && sent_size == 7 && !s.enhanced);
    uint8_t legacy[512] = {0};
    legacy[5] = 1;
    put32(legacy+7, 72);
    reply(legacy, 11, 58);
    assert(s.rows[0] == 72 && !s.timing && !s.row_time[0]);
    companion_tasks_close();
    assert(!islet_ui_companion_message(3, summary, 18));
    assert(islet_ui_companion_message(3, summary, 19));
    assert(has_label(s_ui.home_screen, "待处理 8"));
    assert(lv_obj_get_child_count(s_ui.pending_hosts) == 8);
    lv_obj_t *first_source = lv_obj_get_child(s_ui.pending_hosts, 0);
    assert(islet_ui_companion_message(3, summary, sizeof(summary)));
    assert(lv_obj_get_child(s_ui.pending_hosts, 0) == first_source);
    lv_obj_update_layout(s_ui.home_screen);
    assert(lv_obj_get_height(s_ui.tasks_button) >= ISLET_PRESENT_TOUCH_MIN);
    check_widget(s_ui.home_screen, w, h);
    save_ppm("eight-sources");
    click(indev, s_ui.settings_button);
    lv_obj_update_layout(s_ui.settings_screen);
    check_widget(s_ui.settings_screen, w, h);
    click(indev, s_ui.hosts_button);
    assert(last_type == 26 && sent[4] == 0 && s.waiting);
    uint8_t hosts[28] = {0,0,0,0, 3,3,0, 3,10,9, 2,0,0, 5,0,8, 3,4,0, 4,3,0, 6,3,0, 0,0,0};
    put32(hosts, s.pending_nonce+1);
    assert(companion_tasks_message(27, hosts, sizeof(hosts)) && s.waiting);
    put32(hosts, s.pending_nonce);
    assert(!companion_tasks_message(27, hosts, sizeof(hosts)-1));
    companion_tasks_close();
    click(indev, s_ui.hosts_button);
    put32(hosts, s.pending_nonce);
    assert(companion_tasks_message(27, hosts, sizeof(hosts)) && !s.waiting);
    assert(has_label(s.body, "Codex"));
    lv_obj_update_layout(s.screen);
    check_widget(s.screen, w, h);
    save_ppm("hosts");
    click(indev, lv_obj_get_child(lv_obj_get_child(s.body, 4), 0));
    assert(has_label(s.body, "Gemini CLI"));
    lv_obj_update_layout(s.screen);
    check_widget(s.screen, w, h);
    save_ppm("hosts-second");
    click(indev, lv_obj_get_child(lv_obj_get_child(s.body, 4), 1));
    assert(last_type == 26 && sent[4] == 1);
    companion_tasks_close();
    click(indev, s_ui.back_button);
    click(indev, lv_obj_get_child(s_ui.pending_hosts, 7));
    assert(last_type == 20 && sent_size == 8 && sent[7] == 7);
    uint8_t empty[512] = {0};
    reply(empty, 7, 58);
    const uint8_t changed[5] = {0,0,0,0,12};
    assert(companion_tasks_message(23, changed, sizeof(changed)));
    assert(s.waiting && sent[7] == 7 && sent[6] == 0);
    open_first(indev);
    permission(16000);
    lv_obj_update_layout(s.screen);
    check_widget(s.screen, w, h);
    save_ppm("approval");
    click(indev, lv_obj_get_child(lv_obj_get_child(s.body, 1), 1));
    assert(s.choices[0] == 2 && !s.review);
    click(indev, lv_obj_get_child(lv_obj_get_child(s.body, 1), 0));
    assert(s.choices[0] == 1);
    click(indev, lv_obj_get_child(lv_obj_get_child(s.body, 2), 0));
    assert(last_type == 22 && sent[4] == 2 && sent[11] == 1);
    uint8_t review[512] = {0};
    review[4] = 2;
    put32(review+5, 71);
    put32(review+9, 57);
    put32(review+13, 8000);
    reply(review, 17, 189);
    assert(has_label(s.screen, "确认提交"));
    click(indev, lv_obj_get_child(lv_obj_get_child(s.body, 2), 1));
    assert(last_type == 22 && sent[4] == 3 && u32(sent+9) == 57);
    uint8_t outcome[9] = {0};
    put32(outcome, s.pending_nonce);
    outcome[4] = 3;
    assert(companion_tasks_message(23, outcome, 5));
    assert(has_label(s.body, "已提交 · 等待宿主确认"));
    put32(outcome, 0);
    outcome[4] = 5;
    put32(outcome+5, 70);
    assert(companion_tasks_message(23, outcome, 9) && !has_label(s.body, "宿主已确认"));
    put32(outcome+5, 71);
    assert(companion_tasks_message(23, outcome, 9) && has_label(s.body, "宿主已确认"));
    companion_tasks_close();
    click(indev, s_ui.tasks_button);
    assert(sent[7] == COMPANION_ALL_HOSTS);
    open_first(indev);
    permission(1000);
    lv_tick_inc(1100);
    request_timeout(NULL);
    assert(has_label(s.body, "请求已过期") && !s.review);
    click(indev, lv_obj_get_child(s.body, 1));
    open_first(indev);
    uint8_t detail[512] = {0};
    detail[4] = 1;
    put32(detail+5, 71);
    detail[9] = 1;
    detail[10] = detail[12] = 16;
    detail[13] = detail[14] = 1;
    put32(detail+15, 120000);
    reply(detail, 19, 54);
    lv_obj_t *buttons = lv_obj_get_child(s.body, 2);
    assert(lv_obj_get_child_count(buttons) == 16);
    click(indev, lv_obj_get_child(buttons, 0));
    click(indev, lv_obj_get_child(buttons, 15));
    assert(s.choices[0] == 0x8001);
    assert(has_label(s.body, "在电脑填写"));
    click(indev, lv_obj_get_child(lv_obj_get_child(s.body, 3), 1));
    assert(last_type == 22 && sent_size == 42 && sent[4] == 1);
    assert(u32(sent+5) == 71 && sent[9] == 0 && u16(sent+10) == 0x8001);
    uint8_t handoff[5] = {0,0,0,0,2};
    put32(handoff, s.pending_nonce);
    assert(companion_tasks_message(23, handoff, sizeof(handoff)));
    assert(has_label(s.body, "请在电脑继续填写"));
    outcome[4] = 11;
    assert(companion_tasks_message(23, outcome, 9) && has_label(s.body, "已在电脑处理"));
    click(indev, lv_obj_get_child(s.body, 1));
    open_first(indev);
    permission(10000);
    click(indev, lv_obj_get_child(lv_obj_get_child(s.body, 1), 0));
    assert(s.choices[0] == 1);
    outcome[4] = 9;
    assert(companion_tasks_message(23, outcome, 9) && !s.choices[0]);
    assert(has_label(s.body, "请求已取消"));
    summary[0] = 1;
    assert(islet_ui_companion_message(3, summary, sizeof(summary)));
    assert(!s.screen && lv_obj_has_flag(s_ui.tasks_button, LV_OBJ_FLAG_HIDDEN));
    assert(lv_obj_has_state(s_ui.hosts_button, LV_STATE_DISABLED));
    assert(lv_obj_get_child_count(s_ui.pending_hosts) == 0);
    assert(lv_obj_get_child_count(s_ui.work_hosts) == 0);
    assert(has_label(s_ui.home_screen, "电脑已锁定"));
    uint8_t completed[19] = {0, ISLET_MOOD_CELEBRATING, 1};
    assert(islet_ui_companion_message(3, completed, sizeof(completed)));
    assert(has_label(s_ui.home_screen, "完成庆祝"));
    lv_tick_inc(ISLET_PRESENT_COMPLETE_MS);
    pet_timer(NULL);
    assert(has_label(s_ui.home_screen, "待命中"));
    summary[0] = 0;
    assert(islet_ui_companion_message(3, summary, sizeof(summary)));
    click(indev, s_ui.tasks_button);
    islet_ui_set_link(ISLET_UI_LINK_ADVERTISING, 0);
    assert(!s.screen && lv_screen_active() == s_ui.bluetooth_screen);
    printf("%dx%d: host status, filter, timer, approval, cancellation, lock and disconnect passed\n", w, h);
    return 0;
}
