#include "companion_presentation.h"

#include <string.h>

void islet_present_init(islet_present_state_t *state)
{
    if (!state) return;
    memset(state, 0, sizeof(*state));
    state->mode = ISLET_PRESENT_IDLE;
}

static uint32_t totals(const uint16_t *values)
{
    uint32_t total = 0;
    for (uint8_t index = 0; index < ISLET_PRESENT_SOURCE_COUNT; ++index) {
        total += values[index];
    }
    return total;
}

void islet_present_update(islet_present_state_t *state, const islet_present_input_t *input,
                          uint64_t now_ms)
{
    if (!state || !input) return;
    state->reduced_motion = input->reduced_motion;
    if (input->completed && !state->completed_input) {
        state->has_complete_deadline = true;
        state->complete_deadline_ms = now_ms + ISLET_PRESENT_COMPLETE_MS;
    }
    state->completed_input = input->completed;
    if (state->has_complete_deadline && now_ms >= state->complete_deadline_ms) {
        state->has_complete_deadline = false;
    }

    islet_present_mode_t mode;
    if (input->locked) {
        mode = ISLET_PRESENT_LOCKED;
    } else if (!input->connected) {
        mode = ISLET_PRESENT_DISCONNECTED;
    } else if (input->updating) {
        mode = ISLET_PRESENT_UPDATING;
    } else if (totals(input->pending) > 0) {
        mode = ISLET_PRESENT_PENDING;
    } else if (totals(input->working) > 0) {
        mode = ISLET_PRESENT_WORKING;
    } else if (state->has_complete_deadline) {
        mode = ISLET_PRESENT_COMPLETE;
    } else {
        mode = ISLET_PRESENT_IDLE;
    }
    state->mode = mode;

    const bool sensitive =
        mode == ISLET_PRESENT_LOCKED || mode == ISLET_PRESENT_DISCONNECTED || input->expired;
    if (sensitive || mode == ISLET_PRESENT_UPDATING || mode == ISLET_PRESENT_PENDING ||
        mode == ISLET_PRESENT_WORKING) {
        state->has_complete_deadline = false;
    }
    if (sensitive && !state->sensitive) {
        ++state->sensitive_generation;
    }
    state->sensitive = sensitive;
}

bool islet_present_requires_clear(const islet_present_state_t *before,
                                  const islet_present_state_t *after,
                                  const islet_present_input_t *input)
{
    if (!before || !after || !input) return false;
    return after->sensitive_generation != before->sensitive_generation ||
           after->mode == ISLET_PRESENT_LOCKED ||
           after->mode == ISLET_PRESENT_DISCONNECTED || input->expired;
}

islet_present_sources_t islet_present_visible_sources(const islet_present_input_t *input)
{
    islet_present_sources_t result;
    memset(&result, 0, sizeof(result));
    if (!input) return result;
    bool used[ISLET_PRESENT_SOURCE_COUNT] = {false};
    for (uint8_t rank = 0; rank < ISLET_PRESENT_VISIBLE_SOURCES; ++rank) {
        uint8_t best = ISLET_PRESENT_SOURCE_COUNT;
        uint16_t best_count = 0;
        for (uint8_t source = 0; source < ISLET_PRESENT_SOURCE_COUNT; ++source) {
            if (used[source] || input->pending[source] == 0) continue;
            if (best == ISLET_PRESENT_SOURCE_COUNT || input->pending[source] > best_count) {
                best = source;
                best_count = input->pending[source];
            }
        }
        if (best == ISLET_PRESENT_SOURCE_COUNT) break;
        used[best] = true;
        result.items[result.count].source = best;
        result.items[result.count].count = best_count;
        ++result.count;
    }
    for (uint8_t source = 0; source < ISLET_PRESENT_SOURCE_COUNT; ++source) {
        if (!used[source] && input->pending[source] > 0) {
            ++result.overflow;
        }
    }
    return result;
}

uint16_t islet_present_v2_count(const islet_present_input_t *input, uint8_t slot)
{
    if (!input || slot >= ISLET_PRESENT_V2_SLOTS) return 0;
    switch (slot) {
        case 0: return input->working[0];
        case 1: return input->working[1];
        case 2: return input->working[2];
        case 3: return input->working[3];
        case 4: return input->working[4];
        case 5: return input->working[5];
        /* Generic slot also carries the Gemini CLI count in the v3 snapshot. */
        case 6: {
            const uint32_t sum = (uint32_t)input->working[6] + input->working[7];
            return sum > UINT16_MAX ? UINT16_MAX : (uint16_t)sum;
        }
        default: return 0;
    }
}

islet_present_layout_t islet_present_layout(islet_present_orientation_t orientation)
{
    islet_present_layout_t layout;
    memset(&layout, 0, sizeof(layout));
    layout.list_rows = ISLET_PRESENT_LIST_ROWS;
    layout.detail_lines = ISLET_PRESENT_DETAIL_LINES;
    layout.touch_min = ISLET_PRESENT_TOUCH_MIN;
    layout.primary_height = ISLET_PRESENT_PRIMARY_HEIGHT;
    if (orientation == ISLET_PRESENT_LANDSCAPE) {
        layout.pet_x = 64;
        layout.pet_y = 90;
        layout.pet_w = 288;
        layout.pet_h = 264;
        layout.water_y = 354;
        layout.status_x = 421;
        layout.status_y = 90;
    } else {
        layout.pet_x = 96;
        layout.pet_y = 94;
        layout.pet_w = 288;
        layout.pet_h = 264;
        layout.water_y = 358;
        layout.status_x = 32;
        layout.status_y = 407;
    }
    return layout;
}

islet_present_palette_t islet_present_palette(islet_present_theme_t theme)
{
    islet_present_palette_t palette;
    if (theme == ISLET_PRESENT_LIGHT) {
        palette.background = 0xE4F1FFu;
        palette.text = 0x112344u;
        palette.accent = 0x1264D5u;
        palette.primary = 0x1264D5u;
    } else {
        palette.background = 0x0C152Cu;
        palette.text = 0xF7F9FFu;
        palette.accent = 0x92C1FFu;
        palette.primary = 0x92C1FFu;
    }
    return palette;
}

uint32_t islet_present_motion_ms(islet_present_motion_t motion, bool reduced_motion)
{
    if (reduced_motion) return 0;
    switch (motion) {
        case ISLET_PRESENT_MOTION_PRESS: return 100;
        case ISLET_PRESENT_MOTION_STATE: return 230;
        case ISLET_PRESENT_MOTION_ENTER: return 260;
        case ISLET_PRESENT_MOTION_LEAVE: return 185;
        case ISLET_PRESENT_MOTION_CHECK: return 210;
        default: return 0;
    }
}

bool islet_present_decision_valid(uint8_t decision)
{
    return decision == (uint8_t)ISLET_PRESENT_ALLOW_ONCE ||
           decision == (uint8_t)ISLET_PRESENT_DENY;
}
