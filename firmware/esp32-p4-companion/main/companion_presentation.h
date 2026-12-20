#ifndef COMPANION_PRESENTATION_H
#define COMPANION_PRESENTATION_H

#include <stdbool.h>
#include <stdint.h>

/* Pure lakeside presentation model. This header must not include LVGL. */
#define ISLET_PRESENT_SOURCE_COUNT 8u
#define ISLET_PRESENT_VISIBLE_SOURCES 3u
#define ISLET_PRESENT_V2_SLOTS 7u
#define ISLET_PRESENT_LIST_ROWS 5u
#define ISLET_PRESENT_DETAIL_LINES 7u
#define ISLET_PRESENT_TOUCH_MIN 64u
#define ISLET_PRESENT_PRIMARY_HEIGHT 68u
#define ISLET_PRESENT_COMPLETE_MS 4000u

typedef enum {
    ISLET_PRESENT_IDLE = 0,
    ISLET_PRESENT_WORKING = 1,
    ISLET_PRESENT_PENDING = 2,
    ISLET_PRESENT_COMPLETE = 3,
    ISLET_PRESENT_LOCKED = 4,
    ISLET_PRESENT_DISCONNECTED = 5,
    ISLET_PRESENT_UPDATING = 6
} islet_present_mode_t;

typedef enum {
    ISLET_PRESENT_DARK = 0,
    ISLET_PRESENT_LIGHT = 1
} islet_present_theme_t;

typedef enum {
    ISLET_PRESENT_PORTRAIT = 0,
    ISLET_PRESENT_LANDSCAPE = 1
} islet_present_orientation_t;

/* Approvals have exactly two valid answers: allow once, or deny. */
typedef enum {
    ISLET_PRESENT_ALLOW_ONCE = 1,
    ISLET_PRESENT_DENY = 2
} islet_present_decision_t;

typedef enum {
    ISLET_PRESENT_MOTION_PRESS = 0,
    ISLET_PRESENT_MOTION_STATE = 1,
    ISLET_PRESENT_MOTION_ENTER = 2,
    ISLET_PRESENT_MOTION_LEAVE = 3,
    ISLET_PRESENT_MOTION_CHECK = 4
} islet_present_motion_t;

typedef struct {
    bool locked;
    bool connected;
    bool updating;
    bool reduced_motion;
    bool expired;
    bool completed;
    uint16_t working[ISLET_PRESENT_SOURCE_COUNT];
    uint16_t pending[ISLET_PRESENT_SOURCE_COUNT];
} islet_present_input_t;

typedef struct {
    islet_present_mode_t mode;
    bool reduced_motion;
    bool has_complete_deadline;
    uint64_t complete_deadline_ms;
    uint32_t sensitive_generation;
    bool completed_input;
    bool sensitive;
} islet_present_state_t;

typedef struct {
    uint8_t source;
    uint16_t count;
} islet_present_source_t;

typedef struct {
    islet_present_source_t items[ISLET_PRESENT_VISIBLE_SOURCES];
    uint8_t count;
    uint16_t overflow;
} islet_present_sources_t;

typedef struct {
    int16_t pet_x;
    int16_t pet_y;
    int16_t pet_w;
    int16_t pet_h;
    int16_t water_y;
    int16_t status_x;
    int16_t status_y;
    uint8_t list_rows;
    uint8_t detail_lines;
    uint8_t touch_min;
    uint8_t primary_height;
} islet_present_layout_t;

typedef struct {
    uint32_t background;
    uint32_t text;
    uint32_t accent;
    uint32_t primary;
} islet_present_palette_t;

void islet_present_init(islet_present_state_t *state);
void islet_present_update(islet_present_state_t *state, const islet_present_input_t *input,
                          uint64_t now_ms);
bool islet_present_requires_clear(const islet_present_state_t *before,
                                  const islet_present_state_t *after,
                                  const islet_present_input_t *input);
islet_present_sources_t islet_present_visible_sources(const islet_present_input_t *input);
uint16_t islet_present_v2_count(const islet_present_input_t *input, uint8_t slot);
islet_present_layout_t islet_present_layout(islet_present_orientation_t orientation);
islet_present_palette_t islet_present_palette(islet_present_theme_t theme);
uint32_t islet_present_motion_ms(islet_present_motion_t motion, bool reduced_motion);
bool islet_present_decision_valid(uint8_t decision);

#endif
