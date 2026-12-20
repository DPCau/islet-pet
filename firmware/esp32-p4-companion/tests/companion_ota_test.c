#include "companion_ota.h"

#include <assert.h>
#include <string.h>

enum {
    QUERY = 40, START, BLOCK, CONFIRM, COMPLETE, CANCEL, RESULT,
    OK = 0, INVALID, FAILED, UNKNOWN, BUSY,
    BLOCK_HEADER = 35,
    IMAGE_SIZE = 3 * ISLET_OTA_BLOCK_SIZE + 19,
};

typedef struct {
    uint8_t image[IMAGE_SIZE];
    uint8_t flash[IMAGE_SIZE];
    uint8_t header[ISLET_OTA_HEADER_BYTES];
    uint8_t checkpoint_digest[32];
    uint32_t checkpoint;
    uint32_t blockers;
    bool fail_write;
    bool fail_save;
    bool fail_clear;
    bool fail_activate;
    unsigned activations;
    uint8_t reply[ISLET_OTA_REPLY_BYTES];
    islet_ota_ops_t ops;
    islet_ota_t ota;
} fixture_t;

static void le32(uint8_t out[4], uint32_t value)
{
    for (unsigned i = 0; i < 4; ++i) out[i] = (uint8_t)(value >> (8 * i));
}

static uint32_t from_le32(const uint8_t data[4])
{
    return (uint32_t)data[0] | (uint32_t)data[1] << 8 |
           (uint32_t)data[2] << 16 | (uint32_t)data[3] << 24;
}

/* Deterministic stand-in for the digest callback. The test never touches Flash. */
static bool fake_digest(void *ctx, const uint8_t *data, size_t size, uint8_t out[32])
{
    (void)ctx;
    uint32_t value = 2166136261u;
    for (size_t i = 0; i < size; ++i) value = (value ^ data[i]) * 16777619u;
    memset(out, 0, 32);
    le32(out, value);
    return true;
}

static bool accept_header(void *ctx, const islet_ota_header_t *header)
{
    (void)ctx;
    return header->version_code == 3000 && header->package_size == IMAGE_SIZE &&
           memcmp(header->board_model, "waveshare-p4-4.3", ISLET_OTA_BOARD_BYTES) == 0 &&
           memcmp(header->layout, "landscape", sizeof("landscape")) == 0 &&
           memcmp(header->version, "0.3.0", sizeof("0.3.0")) == 0;
}

static bool write_block(void *ctx, uint16_t index, const uint8_t *data, size_t size)
{
    fixture_t *f = ctx;
    const size_t offset = (size_t)index * ISLET_OTA_BLOCK_SIZE;
    if (f->fail_write || offset > sizeof(f->flash) || size > sizeof(f->flash) - offset) return false;
    memcpy(f->flash + offset, data, size);
    return true;
}

static bool save_checkpoint(void *ctx, const uint8_t digest[32], uint32_t confirmed)
{
    fixture_t *f = ctx;
    if (f->fail_save) return false;
    memcpy(f->checkpoint_digest, digest, sizeof(f->checkpoint_digest));
    f->checkpoint = confirmed;
    return true;
}

static bool load_checkpoint(void *ctx, uint8_t digest[32], uint32_t *confirmed)
{
    fixture_t *f = ctx;
    if (!f->checkpoint) return false;
    memcpy(digest, f->checkpoint_digest, sizeof(f->checkpoint_digest));
    *confirmed = f->checkpoint;
    return true;
}

static bool clear_checkpoint(void *ctx)
{
    fixture_t *f = ctx;
    if (f->fail_clear) return false;
    f->checkpoint = 0;
    return true;
}

static bool verify_prefix(void *ctx, uint32_t size)
{
    fixture_t *f = ctx;
    return size <= sizeof(f->flash) && memcmp(f->flash, f->image, size) == 0;
}

static bool verify_package(void *ctx, uint32_t size, const uint8_t digest[32])
{
    fixture_t *f = ctx;
    uint8_t actual[32];
    return size == sizeof(f->flash) && fake_digest(ctx, f->flash, size, actual) &&
           memcmp(actual, digest, sizeof(actual)) == 0;
}

static bool activate(void *ctx)
{
    fixture_t *f = ctx;
    ++f->activations;
    return !f->fail_activate;
}

static uint32_t blockers(void *ctx)
{
    return ((fixture_t *)ctx)->blockers;
}

static void init(fixture_t *f)
{
    memset(f, 0, sizeof(*f));
    for (size_t i = 0; i < sizeof(f->image); ++i) f->image[i] = (uint8_t)(i * 31u);
    f->header[0] = 1;
    le32(f->header + 2, 3000);
    le32(f->header + 6, IMAGE_SIZE);
    memcpy(f->header + 10, "waveshare-p4-4.3", ISLET_OTA_BOARD_BYTES);
    memcpy(f->header + 26, "landscape", sizeof("landscape"));
    memcpy(f->header + 42, "0.3.0", sizeof("0.3.0"));
    fake_digest(f, f->image, sizeof(f->image), f->header + 74);
    f->ops = (islet_ota_ops_t){
        .ctx = f, .accept_header = accept_header, .sha256 = fake_digest,
        .write_block = write_block, .save_checkpoint = save_checkpoint,
        .load_checkpoint = load_checkpoint, .clear_checkpoint = clear_checkpoint,
        .verify_prefix = verify_prefix, .verify_package = verify_package,
        .activate = activate, .activation_blockers = blockers,
    };
    islet_ota_init(&f->ota, &f->ops);
}

static void receive(fixture_t *f, uint8_t type, const uint8_t *data, size_t size,
                    size_t reply_size, uint8_t code, uint8_t request)
{
    assert(islet_ota_receive(&f->ota, type, data, size, f->reply, sizeof(f->reply)) == reply_size);
    assert(f->reply[0] == code && f->reply[1] == request);
}

static void start(fixture_t *f, uint32_t confirmed)
{
    receive(f, START, f->header, sizeof(f->header), 7, OK, 0);
    assert(f->reply[2] == ISLET_OTA_RECEIVING && from_le32(f->reply + 3) == confirmed);
}

static void block(fixture_t *f, uint16_t index, size_t size, bool corrupt, uint8_t result)
{
    uint8_t data[BLOCK_HEADER + ISLET_OTA_BLOCK_SIZE] = { 11, (uint8_t)index, (uint8_t)(index >> 8) };
    memcpy(data + BLOCK_HEADER, f->image + (size_t)index * ISLET_OTA_BLOCK_SIZE, size);
    fake_digest(f, data + BLOCK_HEADER, size, data + 3);
    if (corrupt) data[3] ^= 1u;
    receive(f, BLOCK, data, BLOCK_HEADER + size, result == OK ? 6 : 2, result, 11);
    if (result == OK) assert(from_le32(f->reply + 2) == (uint32_t)index * ISLET_OTA_BLOCK_SIZE + size);
}

static void complete(fixture_t *f, bool corrupt, uint8_t result)
{
    uint8_t data[33] = { 16 };
    memcpy(data + 1, f->header + 74, 32);
    if (corrupt) data[1] ^= 1u;
    receive(f, COMPLETE, data, sizeof(data), result == OK ? 3 : 2, result, 16);
    if (result == OK) assert(f->reply[2] == ISLET_OTA_READY);
}

static void test_resume_and_activate(void)
{
    fixture_t f;
    init(&f);
    start(&f, 0);
    receive(&f, START, f.header, sizeof(f.header), 2, BUSY, 0);
    block(&f, 0, 19, false, INVALID);
    block(&f, 0, ISLET_OTA_BLOCK_SIZE, true, INVALID);
    block(&f, 0, ISLET_OTA_BLOCK_SIZE, false, OK);
    assert(f.checkpoint == 0);
    block(&f, 1, ISLET_OTA_BLOCK_SIZE, false, OK);
    assert(f.checkpoint == ISLET_OTA_CHECKPOINT_BYTES);
    block(&f, 2, ISLET_OTA_BLOCK_SIZE, false, OK);

    uint8_t confirm[5] = { 10 };
    le32(confirm + 1, 4097);
    receive(&f, CONFIRM, confirm, sizeof(confirm), 2, INVALID, 10);
    le32(confirm + 1, 4096);
    receive(&f, CONFIRM, confirm, sizeof(confirm), 6, OK, 10);
    assert(from_le32(f.reply + 2) == 3u * ISLET_OTA_BLOCK_SIZE);

    islet_ota_disconnect(&f.ota);
    islet_ota_disconnect(&f.ota);
    uint8_t request = 7;
    receive(&f, QUERY, &request, 1, 7, OK, request);
    assert(f.reply[2] == ISLET_OTA_PAUSED && from_le32(f.reply + 3) == f.checkpoint);
    start(&f, ISLET_OTA_CHECKPOINT_BYTES);
    block(&f, 2, ISLET_OTA_BLOCK_SIZE, false, OK);
    block(&f, 3, 19, false, OK);
    assert(f.checkpoint == IMAGE_SIZE);
    complete(&f, true, INVALID);
    complete(&f, false, OK);

    f.blockers = 6;
    uint32_t blocked_by = 0;
    assert(islet_ota_poll(&f.ota, &blocked_by).state == ISLET_OTA_READY);
    assert(blocked_by == 6 && f.activations == 0);
    islet_ota_disconnect(&f.ota);
    f.blockers = 0;
    assert(islet_ota_poll(&f.ota, NULL).state == ISLET_OTA_PAUSED && f.activations == 0);
    start(&f, IMAGE_SIZE);
    complete(&f, false, OK);
    assert(islet_ota_poll(&f.ota, NULL).state == ISLET_OTA_DONE);
    assert(islet_ota_poll(&f.ota, NULL).state == ISLET_OTA_DONE);
    assert(f.activations == 1 && f.checkpoint == 0);
}

static void test_failures(void)
{
    fixture_t f;
    init(&f);
    start(&f, 0);
    f.fail_write = true;
    block(&f, 0, ISLET_OTA_BLOCK_SIZE, false, FAILED);
    assert(f.ota.state == ISLET_OTA_FAILED && f.checkpoint == 0);

    init(&f);
    start(&f, 0);
    block(&f, 0, ISLET_OTA_BLOCK_SIZE, false, OK);
    f.fail_save = true;
    block(&f, 1, ISLET_OTA_BLOCK_SIZE, false, FAILED);
    assert(f.ota.state == ISLET_OTA_FAILED && f.checkpoint == 0);

    init(&f);
    start(&f, 0);
    block(&f, 0, ISLET_OTA_BLOCK_SIZE, false, OK);
    block(&f, 1, ISLET_OTA_BLOCK_SIZE, false, OK);
    islet_ota_disconnect(&f.ota);
    f.flash[0] ^= 1u;
    receive(&f, START, f.header, sizeof(f.header), 2, INVALID, 0);
    assert(f.ota.state == ISLET_OTA_IDLE && f.checkpoint == 0);

    start(&f, 0);
    for (uint16_t i = 0; i < 3; ++i) block(&f, i, ISLET_OTA_BLOCK_SIZE, false, OK);
    block(&f, 3, 19, false, OK);
    complete(&f, false, OK);
    f.fail_activate = true;
    assert(islet_ota_poll(&f.ota, NULL).result == FAILED);
    assert(f.ota.state == ISLET_OTA_FAILED && f.checkpoint == 0);
}

static void test_cancel_and_default(void)
{
    fixture_t f;
    init(&f);
    uint8_t request = 21;
    receive(&f, RESULT, &request, 1, 2, UNKNOWN, request);
    receive(&f, QUERY, &request, 0, 2, INVALID, 0);
    f.header[1] = 1;
    receive(&f, START, f.header, sizeof(f.header), 2, INVALID, 0);
    f.header[1] = 0;
    start(&f, 0);
    block(&f, 0, ISLET_OTA_BLOCK_SIZE, false, OK);
    block(&f, 1, ISLET_OTA_BLOCK_SIZE, false, OK);
    receive(&f, CANCEL, &request, 1, 2, OK, request);
    assert(f.ota.state == ISLET_OTA_CANCELLED && f.checkpoint == 0 && f.ota.confirmed == 0);
    start(&f, 0);
    f.fail_clear = true;
    receive(&f, CANCEL, &request, 1, 2, FAILED, request);
    assert(f.ota.state == ISLET_OTA_FAILED);

    islet_ota_init(&f.ota, NULL);
    receive(&f, START, f.header, sizeof(f.header), 2, INVALID, 0);
    assert(islet_ota_poll(&f.ota, NULL).state == ISLET_OTA_FAILED);
    assert(f.activations == 0);
}

int main(void)
{
    test_resume_and_activate();
    test_failures();
    test_cancel_and_default();
    return 0;
}
