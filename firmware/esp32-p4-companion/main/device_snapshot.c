#include "device_snapshot.h"

#include "device_frames.h"

#include <inttypes.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    const uint8_t *p;
    const uint8_t *end;
} cursor_t;

static void space(cursor_t *c)
{
    while (c->p < c->end && (*c->p == ' ' || *c->p == '\r' || *c->p == '\n' || *c->p == '\t')) {
        ++c->p;
    }
}

static bool take(cursor_t *c, uint8_t ch)
{
    space(c);
    if (c->p == c->end || *c->p != ch) {
        return false;
    }
    ++c->p;
    return true;
}

static int hex(uint8_t ch)
{
    if (ch >= '0' && ch <= '9') {
        return ch - '0';
    }
    if (ch >= 'a' && ch <= 'f') {
        return ch - 'a' + 10;
    }
    if (ch >= 'A' && ch <= 'F') {
        return ch - 'A' + 10;
    }
    return -1;
}

/* All legal names and enum values are printable ASCII. Match decoded
 * spellings (including JSON \u escapes), not raw lexemes, for duplicate checks.
 */
static int token(cursor_t *c, const char *const *names, unsigned count)
{
    char word[sizeof("activeSessions")];
    size_t len = 0;
    if (!take(c, '"')) {
        return -1;
    }
    while (c->p < c->end) {
        unsigned ch = *c->p++;
        if (ch == '"') {
            word[len] = '\0';
            for (unsigned i = 0; i < count; ++i) {
                if (strcmp(word, names[i]) == 0) {
                    return (int)i;
                }
            }
            return -1;
        }
        if (ch == '\\') {
            // No short JSON escape can produce a character in the whitelist.
            if (c->end - c->p < 5 || *c->p++ != 'u') {
                return -1;
            }
            ch = 0;
            for (unsigned i = 0; i < 4; ++i) {
                int nibble = hex(*c->p++);
                if (nibble < 0) {
                    return -1;
                }
                ch = (ch << 4) | (unsigned)nibble;
            }
        }
        if (ch < ' ' || ch > '~' || len == sizeof(word) - 1) {
            return -1;
        }
        word[len++] = (char)ch;
    }
    return -1;
}

static bool digit(const cursor_t *c)
{
    return c->p < c->end && *c->p >= '0' && *c->p <= '9';
}

static bool uint_value(cursor_t *c, uint64_t *out)
{
    space(c);
    if (!digit(c)) {
        return false;
    }
    if (*c->p == '0') {
        ++c->p;
        *out = 0;
        return !digit(c);
    }
    uint64_t n = 0;
    do {
        unsigned d = (unsigned)(*c->p++ - '0');
        if (n > (UINT64_MAX - d) / 10) {
            return false;
        }
        n = n * 10 + d;
    } while (digit(c));
    *out = n;
    return true;
}

/* Each allowed field in these small objects is also required. Positive
 * results are one-based field indices, zero ends a complete object.
 */
static int member(cursor_t *c, const char *const *names, unsigned count, unsigned *seen)
{
    if (*seen != 0) {
        if (take(c, '}')) {
            return *seen == (1u << count) - 1u ? 0 : -1;
        }
        if (!take(c, ',')) {
            return -1;
        }
    }
    int field = token(c, names, count);
    if (field < 0 || (*seen & (1u << field)) != 0 || !take(c, ':')) {
        return -1;
    }
    *seen |= 1u << field;
    return field + 1;
}

static bool snapshot_data(cursor_t *c, islet_snapshot_t *out)
{
    static const char *const fields[] = {"mood", "activeSessions", "unread"};
    static const char *const moods[] = {"idle", "working", "waiting", "celebrating", "failed"};
    if (!take(c, '{')) {
        return false;
    }
    unsigned seen = 0;
    for (;;) {
        uint64_t n;
        int m;
        switch (member(c, fields, 3, &seen)) {
        case 1:
            m = token(c, moods, 5);
            if (m < 0) {
                return false;
            }
            out->mood = (islet_mood_t)m;
            break;
        case 2:
            if (!uint_value(c, &n) || n > UINT16_MAX) {
                return false;
            }
            out->active_sessions = (uint16_t)n;
            break;
        case 3:
            if (!uint_value(c, &n) || n > UINT32_MAX) {
                return false;
            }
            out->unread = (uint32_t)n;
            break;
        case 0:
            return true;
        default:
            return false;
        }
    }
}

static bool snapshot_message(cursor_t *c, islet_snapshot_t *out)
{
    static const char *const fields[] = {"type", "data"};
    static const char *const types[] = {"state.snapshot"};
    if (!take(c, '{')) {
        return false;
    }
    unsigned seen = 0;
    for (;;) {
        switch (member(c, fields, 2, &seen)) {
        case 1:
            if (token(c, types, 1) != 0) {
                return false;
            }
            break;
        case 2:
            if (!snapshot_data(c, out)) {
                return false;
            }
            break;
        case 0:
            return true;
        default:
            return false;
        }
    }
}

bool islet_snapshot_decode(const uint8_t *payload, size_t length, islet_snapshot_t *out)
{
    static const char *const fields[] = {"v", "epoch", "revision", "message"};
    if (!payload || !out || !length || length > ISLET_FRAME_MAX_MESSAGE) {
        return false;
    }
    cursor_t c = {payload, payload + length};
    if (!take(&c, '{')) {
        return false;
    }
    islet_snapshot_t candidate = {0};
    unsigned seen = 0;
    for (;;) {
        uint64_t v;
        switch (member(&c, fields, 4, &seen)) {
        case 1:
            if (!uint_value(&c, &v) || v != 1) {
                return false;
            }
            break;
        case 2:
            if (!uint_value(&c, &candidate.epoch) || candidate.epoch == 0) {
                return false;
            }
            break;
        case 3:
            if (!uint_value(&c, &candidate.revision) || candidate.revision == 0) {
                return false;
            }
            break;
        case 4:
            if (!snapshot_message(&c, &candidate)) {
                return false;
            }
            break;
        case 0:
            space(&c);
            if (c.p != c.end) {
                return false;
            }
            *out = candidate;
            return true;
        default:
            return false;
        }
    }
}

#define ACK_FORMAT(EPOCH, REVISION) \
    "{\"v\":1,\"epoch\":" EPOCH ",\"revision\":" REVISION ",\"message\":{\"type\":\"state.ack\"}}"

_Static_assert(sizeof(ACK_FORMAT("18446744073709551615", "18446744073709551615")) - 1 ==
               ISLET_SNAPSHOT_ACK_MAX_BYTES, "ACK buffer must fit both maximum identifiers");

size_t islet_snapshot_ack(uint64_t epoch, uint64_t revision, uint8_t *out, size_t capacity)
{
    char buf[ISLET_SNAPSHOT_ACK_MAX_BYTES + 1];
    if (!out || !epoch || !revision) {
        return 0;
    }
    int length = snprintf(buf, sizeof(buf), ACK_FORMAT("%" PRIu64, "%" PRIu64), epoch, revision);
    if (length < 0 || (size_t)length >= sizeof(buf) || (size_t)length > capacity) {
        return 0;
    }
    memcpy(out, buf, (size_t)length);
    return (size_t)length;
}
