#include "companion_presentation.h"

#include <assert.h>
#include <string.h>

static islet_present_input_t base_input(void)
{
    islet_present_input_t input;
    memset(&input, 0, sizeof(input));
    input.connected = true;
    return input;
}

static void mode_priority(void)
{
    islet_present_state_t state;
    islet_present_init(&state);
    islet_present_input_t input = base_input();

    /* idle */
    islet_present_update(&state, &input, 0);
    assert(state.mode == ISLET_PRESENT_IDLE);

    /* working overrides idle */
    input.working[0] = 1;
    islet_present_update(&state, &input, 100);
    assert(state.mode == ISLET_PRESENT_WORKING);

    /* pending overrides working */
    input.pending[1] = 1;
    islet_present_update(&state, &input, 200);
    assert(state.mode == ISLET_PRESENT_PENDING);

    /* updating overrides pending */
    input.updating = true;
    islet_present_update(&state, &input, 300);
    assert(state.mode == ISLET_PRESENT_UPDATING);

    /* disconnected overrides updating */
    input.connected = false;
    islet_present_update(&state, &input, 400);
    assert(state.mode == ISLET_PRESENT_DISCONNECTED);

    /* locked overrides everything */
    input.locked = true;
    islet_present_update(&state, &input, 500);
    assert(state.mode == ISLET_PRESENT_LOCKED);

    /* unlocking returns to the next-highest active mode */
    input.locked = false;
    input.connected = true;
    input.updating = false;
    islet_present_update(&state, &input, 600);
    assert(state.mode == ISLET_PRESENT_PENDING);

    /* clearing pending leaves working */
    input.pending[1] = 0;
    islet_present_update(&state, &input, 700);
    assert(state.mode == ISLET_PRESENT_WORKING);

    /* clearing working leaves idle when no deadline is pending */
    input.working[0] = 0;
    islet_present_update(&state, &input, 800);
    assert(state.mode == ISLET_PRESENT_IDLE);
}

static void complete_deadline(void)
{
    islet_present_state_t state;
    islet_present_init(&state);
    islet_present_input_t input = base_input();

    /* Rising edge of completed starts a 4000 ms deadline. */
    input.completed = true;
    islet_present_update(&state, &input, 1000);
    assert(state.mode == ISLET_PRESENT_COMPLETE);
    assert(state.has_complete_deadline);
    assert(state.complete_deadline_ms == 1000 + ISLET_PRESENT_COMPLETE_MS);

    /* Still complete just before the deadline. */
    islet_present_update(&state, &input, 1000 + ISLET_PRESENT_COMPLETE_MS - 1);
    assert(state.mode == ISLET_PRESENT_COMPLETE);

    /* Expired at exactly the deadline. */
    islet_present_update(&state, &input, 1000 + ISLET_PRESENT_COMPLETE_MS);
    assert(state.mode == ISLET_PRESENT_IDLE);
    assert(!state.has_complete_deadline);

    /* Holding completed high does not restart the deadline. */
    islet_present_update(&state, &input, 6000);
    assert(state.mode == ISLET_PRESENT_IDLE);
    assert(!state.has_complete_deadline);

    /* A fresh rising edge starts a new deadline. */
    input.completed = false;
    islet_present_update(&state, &input, 6100);
    input.completed = true;
    islet_present_update(&state, &input, 6200);
    assert(state.mode == ISLET_PRESENT_COMPLETE);
    assert(state.has_complete_deadline);
    assert(state.complete_deadline_ms == 6200 + ISLET_PRESENT_COMPLETE_MS);

    /* Pending cancels the completion deadline. */
    input.pending[0] = 1;
    islet_present_update(&state, &input, 6300);
    assert(state.mode == ISLET_PRESENT_PENDING);
    assert(!state.has_complete_deadline);
}

static void sensitive_generation(void)
{
    islet_present_state_t state;
    islet_present_state_t before;
    islet_present_init(&state);
    islet_present_input_t input = base_input();

    islet_present_update(&state, &input, 0);
    assert(!state.sensitive);
    assert(state.sensitive_generation == 0);

    /* Entering locked raises sensitivity and increments the generation once. */
    input.locked = true;
    before = state;
    islet_present_update(&state, &input, 100);
    assert(state.sensitive);
    assert(state.sensitive_generation == 1);
    assert(islet_present_requires_clear(&before, &state, &input));

    /* Staying locked does not increment the generation again, though the
       clear requirement remains active while the sensitive mode holds. */
    before = state;
    islet_present_update(&state, &input, 200);
    assert(state.sensitive_generation == 1);
    assert(islet_present_requires_clear(&before, &state, &input));

    /* Unlocking clears sensitivity and requires a clear on the locked state. */
    input.locked = false;
    islet_present_update(&state, &input, 300);
    assert(!state.sensitive);
    assert(state.sensitive_generation == 1);

    /* Disconnected is also sensitive. */
    input.connected = false;
    before = state;
    islet_present_update(&state, &input, 400);
    assert(state.sensitive);
    assert(state.sensitive_generation == 2);
    assert(islet_present_requires_clear(&before, &state, &input));

    /* Reconnecting clears sensitivity, then an expired input raises it again. */
    input.connected = true;
    islet_present_update(&state, &input, 450);
    assert(!state.sensitive);
    assert(state.sensitive_generation == 2);

    input.expired = true;
    before = state;
    islet_present_update(&state, &input, 500);
    assert(state.sensitive);
    assert(state.sensitive_generation == 3);
    assert(islet_present_requires_clear(&before, &state, &input));
}

static void pending_sources(void)
{
    islet_present_input_t input = base_input();
    islet_present_sources_t sources;

    /* No pending sources yields an empty list and no overflow. */
    sources = islet_present_visible_sources(&input);
    assert(sources.count == 0 && sources.overflow == 0);

    /* All eight sources pending: the three highest counts win, ties favor lower index. */
    input.pending[0] = 2;
    input.pending[1] = 5;
    input.pending[2] = 5;
    input.pending[3] = 1;
    input.pending[4] = 9;
    input.pending[5] = 4;
    input.pending[6] = 2;
    input.pending[7] = 1;
    sources = islet_present_visible_sources(&input);
    assert(sources.count == ISLET_PRESENT_VISIBLE_SOURCES);
    assert(sources.items[0].source == 4 && sources.items[0].count == 9);
    assert(sources.items[1].source == 1 && sources.items[1].count == 5);
    assert(sources.items[2].source == 2 && sources.items[2].count == 5);
    assert(sources.overflow == 5);

    /* Fewer than three pending sources: no overflow and zeros are skipped. */
    memset(&input, 0, sizeof(input));
    input.pending[3] = 7;
    input.pending[6] = 2;
    sources = islet_present_visible_sources(&input);
    assert(sources.count == 2 && sources.overflow == 0);
    assert(sources.items[0].source == 3 && sources.items[0].count == 7);
    assert(sources.items[1].source == 6 && sources.items[1].count == 2);
}

static void v2_counts(void)
{
    islet_present_input_t input = base_input();
    input.working[0] = 1;
    input.working[5] = 6;
    input.working[6] = 7;
    input.working[7] = 8;

    assert(islet_present_v2_count(&input, 0) == 1);
    assert(islet_present_v2_count(&input, 5) == 6);
    /* Slot 6 aggregates the working[6] and working[7] sources. */
    assert(islet_present_v2_count(&input, 6) == 15);
    /* Out-of-range slots and null input return zero. */
    assert(islet_present_v2_count(&input, ISLET_PRESENT_V2_SLOTS) == 0);
    assert(islet_present_v2_count(NULL, 0) == 0);

    /* Saturation prevents overflow when summing the v3 generic slot. */
    input.working[6] = UINT16_MAX;
    input.working[7] = 10;
    assert(islet_present_v2_count(&input, 6) == UINT16_MAX);
}

static void layout_and_palette(void)
{
    const islet_present_layout_t landscape = islet_present_layout(ISLET_PRESENT_LANDSCAPE);
    assert(landscape.pet_x == 64 && landscape.pet_y == 90);
    assert(landscape.pet_w == 288 && landscape.pet_h == 264);
    assert(landscape.water_y == 354);
    assert(landscape.status_x == 421 && landscape.status_y == 90);
    assert(landscape.list_rows == ISLET_PRESENT_LIST_ROWS);
    assert(landscape.detail_lines == ISLET_PRESENT_DETAIL_LINES);
    assert(landscape.touch_min == ISLET_PRESENT_TOUCH_MIN);
    assert(landscape.primary_height == ISLET_PRESENT_PRIMARY_HEIGHT);

    const islet_present_layout_t portrait = islet_present_layout(ISLET_PRESENT_PORTRAIT);
    assert(portrait.pet_x == 96 && portrait.pet_y == 94);
    assert(portrait.pet_w == 288 && portrait.pet_h == 264);
    assert(portrait.water_y == 358);
    assert(portrait.status_x == 32 && portrait.status_y == 407);
    assert(portrait.list_rows == ISLET_PRESENT_LIST_ROWS);
    assert(portrait.detail_lines == ISLET_PRESENT_DETAIL_LINES);
    assert(portrait.touch_min == ISLET_PRESENT_TOUCH_MIN);
    assert(portrait.primary_height == ISLET_PRESENT_PRIMARY_HEIGHT);

    const islet_present_palette_t dark = islet_present_palette(ISLET_PRESENT_DARK);
    assert(dark.background == 0x0C152Cu);
    assert(dark.text == 0xF7F9FFu);
    assert(dark.accent == 0x92C1FFu);
    assert(dark.primary == 0x92C1FFu);

    const islet_present_palette_t light = islet_present_palette(ISLET_PRESENT_LIGHT);
    assert(light.background == 0xE4F1FFu);
    assert(light.text == 0x112344u);
    assert(light.accent == 0x1264D5u);
    assert(light.primary == 0x1264D5u);
}

static void motion_and_decisions(void)
{
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_PRESS, false) == 100);
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_STATE, false) == 230);
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_ENTER, false) == 260);
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_LEAVE, false) == 185);
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_CHECK, false) == 210);
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_PRESS, true) == 0);
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_STATE, true) == 0);
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_ENTER, true) == 0);
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_LEAVE, true) == 0);
    assert(islet_present_motion_ms(ISLET_PRESENT_MOTION_CHECK, true) == 0);

    /* Only allow-once and deny are valid answers. */
    assert(!islet_present_decision_valid(0));
    assert(islet_present_decision_valid(ISLET_PRESENT_ALLOW_ONCE));
    assert(islet_present_decision_valid(ISLET_PRESENT_DENY));
    assert(!islet_present_decision_valid(3));
    assert(!islet_present_decision_valid(255));
}

static void null_inputs_are_safe(void)
{
    islet_present_state_t state;
    islet_present_init(&state);
    islet_present_init(NULL);
    islet_present_update(NULL, NULL, 0);
    islet_present_update(&state, NULL, 0);
    assert(!islet_present_requires_clear(NULL, &state, NULL));
    assert(islet_present_visible_sources(NULL).count == 0);
    assert(islet_present_v2_count(NULL, 0) == 0);
}

int main(void)
{
    mode_priority();
    complete_deadline();
    sensitive_generation();
    pending_sources();
    v2_counts();
    layout_and_palette();
    motion_and_decisions();
    null_inputs_are_safe();
    return 0;
}
