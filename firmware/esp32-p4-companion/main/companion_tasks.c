#include "src/misc/cache/instance/lv_image_cache.h"
#include "companion_tasks.h"
#include "companion_secure.h"
#include "esp_heap_caps.h"
#include "zlib.h"
#include <stdio.h>
#include <string.h>
#include <stdlib.h>

LV_FONT_DECLARE(lv_font_islet_sc_20);
LV_FONT_DECLARE(lv_font_islet_sc_28);

static struct {
    lv_obj_t *home, *screen, *body;
    bool wide, waiting, more, enhanced;
    uint8_t filter, hosts[COMPANION_HOST_COUNT][3];
    lv_obj_t *clock, *row_time[5];
    uint32_t remaining[5], started, last_second;
    bool timing;
    uint8_t view, page, question, count, mode, options;
    bool multi, custom;
    uint32_t token, review, rows[5];
    uint32_t pending_nonce, sent_at, submitted_token;
    lv_timer_t *timeout;
    uint16_t choices[16];
    lv_image_dsc_t image;
    uint8_t *pixels;
} s;
static uint32_t s_next_nonce;
static const char *const host_names[COMPANION_HOST_COUNT] = {
    "Claude Code", "Codex", "WorkBuddy", "WorkBuddy CLI", "Antigravity", "DeepSeek Harness", "通用", "Gemini CLI"
};
static void show_hosts(void);
static void tick_clocks(void);

static uint16_t u16(const uint8_t *b) { return b[0] | ((uint16_t)b[1] << 8); }
static uint32_t u32(const uint8_t *b) { return b[0] | ((uint32_t)b[1] << 8) | ((uint32_t)b[2] << 16) | ((uint32_t)b[3] << 24); }
static void put32(uint8_t *p, uint32_t n) { for (unsigned i=0; i<4; i++) p[i]=(uint8_t)(n>>(8*i)); }

static lv_obj_t *label(lv_obj_t *parent, const char *text, bool large)
{
    lv_obj_t *obj = lv_label_create(parent);
    lv_obj_set_style_text_font(obj, large ? &lv_font_islet_sc_28 : &lv_font_islet_sc_20, 0);
    lv_obj_set_style_text_color(obj, lv_color_hex(0xf2f5fa), 0);
    lv_label_set_text(obj, text);
    return obj;
}

static void press(lv_event_t *event);
static lv_obj_t *button(lv_obj_t *parent, const char *text, unsigned action, int width)
{
    lv_obj_t *obj = lv_button_create(parent);
    lv_obj_set_size(obj, width, 48);
    lv_obj_set_style_bg_color(obj, lv_color_hex(0x203343), 0);
    lv_obj_set_style_radius(obj, 12, 0);
    lv_obj_set_style_shadow_width(obj, 0, 0);
    lv_obj_center(label(obj, text, false));
    lv_obj_add_event_cb(obj, press, LV_EVENT_CLICKED, (void *)(uintptr_t)action);
    return obj;
}

static void clear_body(void)
{
    s.timing = false;
    if (s.clock) lv_label_set_text(s.clock, "");
    memset(s.row_time, 0, sizeof(s.row_time));
    lv_obj_clean(s.body);
    lv_obj_scroll_to_y(s.body, 0, LV_ANIM_OFF);
    lv_image_cache_drop(&s.image);
    free(s.pixels);
    s.pixels = NULL;
}

static void status(const char *text)
{
    clear_body();
    label(s.body, text, false);
}

static void send(uint8_t type, const uint8_t *data, size_t len)
{
    uint8_t request[48];
    if (s.waiting || len > sizeof(request) - 4) return;
    if (++s_next_nonce == 0) ++s_next_nonce;
    put32(request, s_next_nonce);
    memcpy(request + 4, data, len);
    if (companion_secure_send(type, request, len + 4)) {
        s.waiting = true;
        s.pending_nonce = s_next_nonce;
        s.sent_at = lv_tick_get();
        status("正在加载…");
    } else status("连接已断开");
}

static void query(void)
{
    if (s.view == 3) {
        const uint8_t refresh = 1;
        send(26, &refresh, 1);
    } else if (s.view == 2) {
        uint8_t data[39] = {2, 0,0,0,0, s.wide, s.page};
        put32(data + 1, s.token);
        for (unsigned i=0; i<s.count; i++) { data[7+i*2]=(uint8_t)s.choices[i]; data[8+i*2]=(uint8_t)(s.choices[i]>>8); }
        send(22, data, 7 + s.count*2);
    } else if (s.view == 1) {
        uint8_t data[8] = {1, s.wide, 0,0,0,0, s.question, s.page};
        put32(data + 2, s.token);
        send(20, data, sizeof(data));
    } else {
        uint8_t data[4] = {0, s.wide, s.page, s.filter};
        send(20, data, s.enhanced ? 4 : 3);
    }
}

void companion_tasks_close(void)
{
    if (!s.screen) return;
    if (lv_screen_active() == s.screen) lv_screen_load(s.home);
    if (s.timeout) lv_timer_delete(s.timeout);
    clear_body();
    lv_obj_delete(s.screen);
    memset(&s, 0, sizeof(s));
}

static void clear_choices(void)
{
    memset(s.choices, 0, sizeof(s.choices));
    s.review = 0;
    s.submitted_token = 0;
}

static void expired(void)
{
    clear_choices();
    status("请求已过期");
    button(s.body, "返回列表", 1, 122);
}

static void tick_clocks(void)
{
    if (!s.timing || s.waiting) return;
    uint32_t elapsed = lv_tick_elaps(s.started);
    if (s.view != 0 && elapsed >= s.remaining[0]) { expired(); return; }
    if (s.last_second == elapsed / 1000u) return;
    s.last_second = elapsed / 1000u;
    for (unsigned i = 0; i < (s.view == 0 ? 5u : 1u); ++i) {
        lv_obj_t *clock = s.view == 0 ? s.row_time[i] : s.clock;
        if (!clock) continue;
        if (elapsed >= s.remaining[i]) {
            lv_label_set_text(clock, "已过期");
            lv_obj_add_state(lv_obj_get_parent(clock), LV_STATE_DISABLED);
            continue;
        }
        unsigned seconds = 1u + (s.remaining[i] - elapsed - 1u) / 1000u;
        lv_label_set_text_fmt(clock, "%02u:%02u", seconds / 60, seconds % 60);
        lv_obj_set_style_text_color(clock, lv_color_hex(seconds <= 10 ? 0xffad83 : 0x96f6e0), 0);
    }
}

static void press(lv_event_t *event)
{
    const unsigned action = (unsigned)(uintptr_t)lv_event_get_user_data(event);
    if (action == 0) { companion_tasks_close(); return; }
    if (s.waiting) return;
    if (s.view == 3) {
        if (action == 11) query();
        else if (action == 2 || action == 3) { s.page = action == 3 ? 1 : 0; show_hosts(); }
        return;
    }
    if (s.timing && s.view != 0 && lv_tick_elaps(s.started) >= s.remaining[0]) { expired(); return; }
    if (action >= 50 && action < 66) {
        unsigned index = action - 50;
        uint16_t mask = (uint16_t)(1u << index);
        if (s.multi) s.choices[s.question] ^= mask;
        else s.choices[s.question] = mask;
        lv_obj_t *row = lv_obj_get_parent(lv_event_get_target_obj(event));
        for (unsigned i=0; i<s.options; ++i) {
            lv_obj_t *opt = lv_obj_get_child(row, (int32_t)i);
            if (opt) lv_obj_set_style_bg_color(opt, lv_color_hex(s.choices[s.question] & (1u << i) ? 0x117862 : 0x203343), 0);
        }
        return;
    }
    if (action >= 30 && action < 35) {
        s.token = s.rows[action - 30];
        s.view = 1; s.page = 0; s.question = 0;
        clear_choices();
    } else if (action == 1) {
        clear_choices();
        s.view = 0; s.page = 0;
    } else if (action == 2 && s.page) {
        --s.page;
    } else if (action == 3 && s.more && s.page < 255) {
        ++s.page;
    } else if (action == 4 && s.question > 0) {
        --s.question; s.page = 0;
    } else if (action == 5 && s.question + 1 < s.count) {
        ++s.question; s.page = 0;
    } else if (action == 6) {
        for (unsigned i=0; i<s.count; ++i) {
            if (!s.choices[i]) {
                s.question = (uint8_t)i; s.page = 0;
                query(); return;
            }
        }
        s.view = 2; s.page = 0;
    } else if (action == 7) {
        uint8_t data[38] = {1,0,0,0,0,s.question};
        put32(data + 1, s.token);
        for (unsigned i=0;i<s.count;i++) { data[6+i*2]=(uint8_t)s.choices[i]; data[7+i*2]=(uint8_t)(s.choices[i]>>8); }
        send(22, data, 6+s.count*2); return;
    } else if (action == 8) {
        uint8_t data[5] = {0};
        put32(data + 1, s.token);
        send(22, data, sizeof(data)); return;
    } else if (action == 9 && s.review) {
        uint8_t data[9] = {3};
        put32(data + 1, s.token);
        put32(data + 5, s.review);
        s.submitted_token = s.token;
        send(22, data, sizeof(data)); return;
    } else if (action == 10) {
        s.review = 0;
        s.view = 1; s.page = 0;
    } else if (action != 11) return;
    query();
}

static void request_timeout(lv_timer_t *timer)
{
    (void)timer;
    tick_clocks();
    if (!s.waiting || lv_tick_elaps(s.sent_at) < 8000) return;
    s.waiting = false;
    s.pending_nonce = 0;
    status("加载超时");
    button(s.body, "重试", 11, 100);
    if (s.view == 3) return;
    if (s.view == 2 && s.review && s.submitted_token == s.token) button(s.body, "重新提交", 9, 140);
    button(s.body, "返回列表", 1, 122);
}

static void open_screen(lv_obj_t *home, bool landscape, bool enhanced, uint8_t filter, bool hosts)
{
    if (s.screen) return;
    s.home = home;
    s.wide = landscape;
    s.enhanced = enhanced;
    s.filter = filter;
    s.view = hosts ? 3 : 0;
    s.screen = lv_obj_create(NULL);
    lv_obj_set_style_bg_color(s.screen, lv_color_hex(0x0b121a), 0);
    const char *caption = hosts ? "宿主接入" : filter < COMPANION_HOST_COUNT ? host_names[filter] : "待处理";
    lv_obj_t *title = label(s.screen, caption, hosts || filter == COMPANION_ALL_HOSTS);
    s.clock = label(s.screen, "", false);
    lv_obj_align(s.clock, LV_ALIGN_TOP_RIGHT, -164, 24);
    lv_obj_set_pos(title, 22, 19);
    lv_obj_t *back = button(s.screen, hosts ? "返回设置" : "返回主页", 0, 126);
    lv_obj_align(back, LV_ALIGN_TOP_RIGHT, -20, 12);
    s.body = lv_obj_create(s.screen);
    lv_obj_set_pos(s.body, 20, 70);
    lv_obj_set_size(s.body, landscape ? 760 : 440, landscape ? 396 : 716);
    lv_obj_set_style_bg_color(s.body, lv_color_hex(0x101c28), 0);
    lv_obj_set_style_border_width(s.body, 0, 0);
    lv_obj_set_style_pad_all(s.body, 8, 0);
    lv_obj_set_style_pad_row(s.body, 10, 0);
    lv_obj_set_flex_flow(s.body, LV_FLEX_FLOW_COLUMN);
    lv_screen_load(s.screen);
    s.timeout = lv_timer_create(request_timeout, 250, NULL);
    if (hosts) {
        const uint8_t refresh = 0;
        send(26, &refresh, 1);
    } else query();
}

void companion_tasks_open(lv_obj_t *home, bool landscape, bool enhanced, uint8_t filter)
{
    open_screen(home, landscape, enhanced, filter, false);
}

void companion_hosts_open(lv_obj_t *settings, bool landscape)
{
    open_screen(settings, landscape, true, COMPANION_ALL_HOSTS, true);
}

static bool image(const uint8_t *data, size_t size)
{
    if (size < 6) return false;
    uint16_t w = u16(data), h = u16(data + 2);
    if (w != (s.wide ? 728 : 424) || !h || h > (s.view == 0 ? 290 : 189) || data[4] > 1) return false;
    const size_t stride = (w + 7u) / 8u;
    unsigned long bytes = stride * h;
    uint8_t *bits = heap_caps_malloc(bytes, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    if (!bits) return false;
    const bool ok = uncompress(bits, &bytes, data + 5, size - 5) == Z_OK && bytes == stride*h;
    if (!ok) { free(bits); return false; }
    s.pixels = heap_caps_malloc((size_t)w*h, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    if (!s.pixels) { free(bits); return false; }
    for (uint16_t y=0;y<h;y++) for (uint16_t x=0;x<w;x++)
        s.pixels[(size_t)y*w+x] = bits[(size_t)y*stride+x/8] & (128u>>(x%8)) ? 255 : 0;
    free(bits);
    s.image = (lv_image_dsc_t){.header={.magic=LV_IMAGE_HEADER_MAGIC,.cf=LV_COLOR_FORMAT_A8,.w=w,.h=h,.stride=w},
        .data_size=(uint32_t)w*h,.data=s.pixels};
    lv_obj_t *obj = lv_image_create(s.body);
    lv_obj_set_style_image_recolor(obj, lv_color_hex(0xf2f5fa), 0);
    lv_obj_set_style_image_recolor_opa(obj, LV_OPA_COVER, 0);
    lv_image_set_src(obj, &s.image);
    if (s.view == 0) {
        for (unsigned i = 0; i < h / 58u && s.rows[i]; ++i) {
            lv_obj_t *hit = button(obj, "›", 30 + i, w);
            lv_obj_set_height(hit, 58);
            lv_obj_set_style_pad_all(hit, 0, 0);
            if (s.enhanced) {
                s.row_time[i] = label(hit, "", false);
                lv_obj_align(s.row_time[i], LV_ALIGN_RIGHT_MID, -36, 0);
            }
            lv_obj_set_pos(hit, 0, i * 58u);
            lv_obj_set_style_bg_opa(hit, LV_OPA_TRANSP, 0);
            lv_obj_set_style_bg_opa(hit, LV_OPA_20, LV_STATE_PRESSED);
            lv_obj_align(lv_obj_get_child(hit, 0), LV_ALIGN_RIGHT_MID, -8, 0);
        }
    }
    s.more = data[4] != 0;
    return true;
}

static lv_obj_t *row(void)
{
    lv_obj_t *obj = lv_obj_create(s.body);
    lv_obj_set_size(obj, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_style_border_width(obj, 0, 0);
    lv_obj_set_style_bg_opa(obj, LV_OPA_TRANSP, 0);
    lv_obj_set_style_pad_all(obj, 0, 0);
    lv_obj_set_style_pad_gap(obj, 8, 0);
    lv_obj_set_flex_flow(obj, LV_FLEX_FLOW_ROW_WRAP);
    return obj;
}

static void show_hosts(void)
{
    static const char *const modes[] = {"未检测", "未接入", "仅提醒", "逐次交互", "桥接插件", "配置异常", "按请求"};
    static const char *const issues[] = {
        "", "Hook 已禁用", "插件已禁用", "配置不可读", "配置格式异常", "配置不可写",
        "检查配置或更新路径", "本地入口异常", "版本过低，请升级", "请在 /hooks 核对信任"
    };
    clear_body();
    for (unsigned i = s.page * 4u; i < s.page * 4u + 4u; ++i) {
        const uint8_t mode = s.hosts[i][0], flags = s.hosts[i][1], issue = s.hosts[i][2];
        lv_obj_t *card = lv_obj_create(s.body);
        lv_obj_set_size(card, LV_PCT(100), s.wide ? 69 : 124);
        lv_obj_remove_flag(card, LV_OBJ_FLAG_SCROLLABLE);
        lv_obj_set_style_bg_color(card, lv_color_hex(0x192c3d), 0);
        lv_obj_set_style_border_width(card, 0, 0);
        lv_obj_set_style_pad_all(card, 10, 0);
        lv_obj_t *name = label(card, host_names[i], false);
        lv_obj_align(name, LV_ALIGN_TOP_LEFT, 0, 0);
        lv_obj_t *state = label(card, modes[mode], false);
        lv_obj_align(state, LV_ALIGN_TOP_RIGHT, 0, 0);
        lv_obj_set_style_text_color(state, lv_color_hex(issue ? 0xffc576 : 0x96f6e0), 0);
        const char *cap = flags & 4 ? "调用前确认" : (flags & 3) == 3 ? "审批与作答" :
            flags & 2 ? "逐次审批" : flags & 1 ? "作答" : mode == 2 ? "仅查看" : "不可回写";
        const char *hint = issue ? issues[issue] : flags & 16 ? "待确认" : "";
        lv_obj_t *detail = label(card, "", false);
        lv_obj_set_width(detail, LV_PCT(100));
        lv_obj_set_style_text_color(detail, lv_color_hex(0xc1d6e6), 0);
        lv_label_set_text_fmt(detail, "%s%s%s%s%s%s", i == 1 ? "Hook " : "", cap, *hint ? " · " : "", hint,
            i == 1 ? (s.wide ? "    " : "\n") : "", i == 1 ? (flags & 8 ? "app-server 已开启 · 审批与作答" : "app-server 已关闭") : "");
        lv_obj_align(detail, LV_ALIGN_TOP_LEFT, 0, s.wide ? 25 : 37);
    }
    lv_obj_t *actions = row();
    button(actions, s.page ? "上一页" : "下一页", s.page ? 2 : 3, 110);
    button(actions, "刷新", 11, 100);
    lv_obj_set_flex_align(actions, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_START);
    lv_obj_t *hint = label(actions, "在电脑配置", false);
    lv_obj_set_style_text_color(hint, lv_color_hex(0x9fb0c9), 0);
}

static void start_timer(void)
{
    s.timing = s.enhanced;
    s.started = lv_tick_get();
    s.last_second = UINT32_MAX;
    tick_clocks();
}

bool companion_tasks_message(uint8_t type, const uint8_t *data, size_t len)
{
    if (!s.screen) return true;
    if (len < 5) return false;
    const uint32_t nonce = u32(data);
    data += 4; len -= 4;
    if (nonce == 0 && type == 23) {
        if (s.view == 3) return true;
        if (data[0] == 12 && s.enhanced && len == 1) {
            if (!s.waiting && s.view == 0) { s.page = 0; query(); }
            return true;
        }
        if (s.enhanced) {
            if (len != 5 || s.view == 0 || u32(data+1) != s.token) return true;
        } else if (data[0] == 8 && s.view == 0) return true;
        else if (data[0] != 8 && (len != 5 || u32(data + 1) != s.submitted_token || s.waiting || s.view != 2)) return true;
        len = 1;
    } else if (!nonce || nonce != s.pending_nonce) return true;
    s.pending_nonce = 0;
    s.waiting = false;
    if (s.view == 3) {
        if (type != 27 || len != sizeof(s.hosts)) return false;
        for (size_t i = 0; i < len; i += 3) {
            if (data[i] > 6 || data[i+1] > 31 || data[i+2] > 9) return false;
        }
        memcpy(s.hosts, data, len);
        show_hosts();
        return true;
    }
    if (type == 23 && len == 1) {
        const char *copy[] = {"操作结束", "已在电脑打开应用", "请在电脑继续填写", "已提交 · 等待宿主确认",
            "已提交", "宿主已确认", "提交或加载失败", "请回到原终端", "待办已结束",
            "请求已取消", "请求已过期", "已在电脑处理"};
        if (data[0] == 3) {
            s.review = 0;
            memset(s.choices, 0, sizeof(s.choices));
        } else if (data[0] != 6 || s.view == 2) clear_choices();
        status(data[0] < 12 ? copy[data[0]] : copy[6]);
        if (data[0] == 6 && s.view < 2) button(s.body, "重试", 11, 100);
        button(s.body, "返回列表", 1, 142);
        return true;
    }
    if (type != 21 || len < 3 || data[0] != s.view) return true;
    clear_body();
    bool valid = false;
    const unsigned extra = s.enhanced ? 4u : 0u;
    const unsigned stride = 4u + extra;
    if (s.view == 0 && data[1] <= 5 && len >= 3 + data[1]*stride) {
        const unsigned count = data[1];
        memset(s.rows, 0, sizeof(s.rows));
        for (unsigned i=0;i<count;i++) {
            s.rows[i] = u32(data + 3 + stride*i);
            if (s.enhanced) s.remaining[i] = u32(data + 7 + stride*i);
        }
        valid = image(data + 3 + stride*count, len - 3 - stride*count);
        s.more = data[2] != 0;
    } else if (s.view == 1 && len >= 11+extra && u32(data+1)==s.token && data[5]<=2 &&
               data[6] && data[6]<=16 && data[7]<data[6] && data[7]==s.question && data[8]<=16 &&
               data[9]<=1 && data[10]<=1 && (data[5]!=2 || (data[8]==2 && !data[9] && !data[10]))) {
        s.mode=data[5]; s.count=data[6]; s.question=data[7]; s.options=data[8];
        s.multi=data[9]!=0; s.custom=data[10]!=0;
        char text[48]; snprintf(text, sizeof(text), "第 %u / %u 题", (unsigned)s.question+1, (unsigned)s.count);
        if (s.count>1) label(s.body, text, false);
        if (s.enhanced) s.remaining[0] = u32(data+11);
        valid=image(data+11+extra,len-11-extra);
        if (valid && s.mode && s.options) {
            lv_obj_t *options = row();
            for (unsigned i=0;i<s.options;++i) {
                char option[8]; snprintf(option,sizeof(option),"%u",i+1);
                const char *caption = s.mode == 2 ? (i == 0 ? "允许一次" : "拒绝") : option;
                lv_obj_t *item = button(options,caption,50+i,s.mode == 2 ? 118 : 58);
                if (s.choices[s.question] & (1u<<i)) lv_obj_set_style_bg_color(item,lv_color_hex(0x117862),0);
            }
        }
        if (valid) {
            lv_obj_t *actions = row();
            if (!s.mode) button(actions, "在电脑打开应用", 8, 182);
            else {
                if (s.question>0) button(actions, "上一题", 4, 92);
                if (s.question+1<s.count) button(actions, "下一题", 5, 92);
                if (s.custom) button(actions, "在电脑填写", 7, 142);
                if (s.options) button(actions, "检查选择", 6, 122);
            }
            button(actions, "返回列表", 1, 122);
        }
    } else if (s.view == 2 && len >= 9+extra && u32(data+1)==s.token) {
        s.review=u32(data+5);
        label(s.body, "确认本次提交", true);
        if (s.enhanced) s.remaining[0] = u32(data+9);
        valid=image(data+9+extra,len-9-extra);
        if (valid) {
            lv_obj_t *actions=row();
            button(actions,"返回修改",10,122);
            if (!s.more && s.review) button(actions,"确认提交",9,142);
        }
    }
    if (!valid) { status("内容加载失败"); button(s.body, "重试", 11, 100); button(s.body, "返回列表", 1, 122); return true; }
    start_timer();
    if ((s.page || s.more) && (!s.enhanced || s.timing)) {
        lv_obj_t *pages=row();
        if (s.page) button(pages, "上一页", 2, 94);
        if (s.more) button(pages, "下一页", 3, 94);
    }
    return true;
}
