#include "snapshot_demo.h"

#include <assert.h>

typedef struct {
    bool ready;
    unsigned calls;
    islet_snapshot_t shown;
} display_t;

static bool apply(void *context, const islet_snapshot_t *snapshot)
{
    display_t *display = context;
    ++display->calls;
    if (!display->ready) {
        return false;
    }
    display->shown = *snapshot;
    return true;
}

int main(void)
{
    islet_snapshot_demo_t demo = {0};
    display_t display = {0};
    assert(!islet_snapshot_demo_next(&demo));
    assert(islet_snapshot_demo_open(&demo, apply, &display));
    assert(!islet_snapshot_demo_next(&demo));
    assert(display.calls == 1 && display.shown.revision == 0);
    display.ready = true;

    const islet_mood_t moods[] = {ISLET_MOOD_IDLE, ISLET_MOOD_WORKING, ISLET_MOOD_WAITING,
                                 ISLET_MOOD_CELEBRATING, ISLET_MOOD_FAILED, ISLET_MOOD_IDLE};
    const uint16_t sessions[] = {0, 2, 3, 1, 1, 0};
    const uint32_t unread[] = {0, 0, 1, 0, 2, 0};
    for (size_t i = 0; i < sizeof(moods) / sizeof(moods[0]); ++i) {
        assert(islet_snapshot_demo_next(&demo));
        assert(display.shown.epoch == 1 && display.shown.revision == i + 1);
        assert(display.shown.mood == moods[i]);
        assert(display.shown.active_sessions == sessions[i]);
        assert(display.shown.unread == unread[i]);
    }
    assert(display.calls == 7);

    islet_snapshot_demo_close(&demo);
    assert(!islet_snapshot_demo_next(&demo));
    assert(islet_snapshot_demo_open(&demo, apply, &display));
    assert(islet_snapshot_demo_next(&demo));
    assert(display.calls == 8 && display.shown.revision == 1 && display.shown.mood == ISLET_MOOD_IDLE);
    return 0;
}
