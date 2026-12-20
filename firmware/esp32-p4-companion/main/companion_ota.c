#include "companion_ota.h"

#include <string.h>

#define OTA_START 41u
#define OTA_BLOCK 42u
#define OTA_CONFIRM 43u
#define OTA_COMPLETE 44u
#define OTA_CANCEL 45u

#define OTA_OK 0u
#define OTA_INVALID 1u
#define OTA_FAILED 2u
#define OTA_UNKNOWN 3u
#define OTA_BUSY 4u

#define OTA_BLOCK_HEADER_BYTES 35u
#define OTA_BLOCK_MIN_BYTES 36u
#define OTA_BLOCK_MAX_BYTES (OTA_BLOCK_HEADER_BYTES + ISLET_OTA_BLOCK_SIZE)
#define OTA_MAX_PACKAGE_BYTES (65536u * ISLET_OTA_BLOCK_SIZE)

static uint16_t read_le16(const uint8_t *p)
{
    return (uint16_t)((uint16_t)p[0] | (uint16_t)((uint16_t)p[1] << 8));
}

static uint32_t read_le32(const uint8_t *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) |
           ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static void write_le32(uint8_t *p, uint32_t value)
{
    p[0] = (uint8_t)(value & 0xffu);
    p[1] = (uint8_t)((value >> 8) & 0xffu);
    p[2] = (uint8_t)((value >> 16) & 0xffu);
    p[3] = (uint8_t)((value >> 24) & 0xffu);
}

static size_t reply_error(uint8_t *reply, size_t capacity, uint8_t result, uint8_t request)
{
    if (!reply || capacity < 2u) return 0u;
    reply[0] = result;
    reply[1] = request;
    return 2u;
}

static size_t reply_state(uint8_t *reply, size_t capacity, uint8_t result, uint8_t request,
                          islet_ota_state_t state, uint32_t confirmed)
{
    if (!reply || capacity < 7u) return 0u;
    reply[0] = result;
    reply[1] = request;
    reply[2] = (uint8_t)state;
    write_le32(reply + 3, confirmed);
    return 7u;
}

static size_t reply_confirmed(uint8_t *reply, size_t capacity, uint8_t result, uint8_t request,
                              uint32_t confirmed)
{
    if (!reply || capacity < 6u) return 0u;
    reply[0] = result;
    reply[1] = request;
    write_le32(reply + 2, confirmed);
    return 6u;
}

/* Board builds keep Flash writes, verification and activation disabled. */
static bool default_clear(void *ctx)
{
    (void)ctx;
    return true;
}

static const islet_ota_ops_t DEFAULT_OPS = {
    .clear_checkpoint = default_clear,
};

static const islet_ota_ops_t *ota_ops(const islet_ota_t *ota)
{
    return ota->ops ? ota->ops : &DEFAULT_OPS;
}

static void reset_transfer(islet_ota_t *ota, islet_ota_state_t state)
{
    ota->state = state;
    ota->has_header = false;
    memset(&ota->header, 0, sizeof(ota->header));
    ota->confirmed = 0u;
    ota->next_block = 0u;
    ota->since_checkpoint = 0u;
}

static void clear_checkpoint(const islet_ota_ops_t *ops)
{
    if (ops->clear_checkpoint) (void)ops->clear_checkpoint(ops->ctx);
}

static void fail_transfer(islet_ota_t *ota, const islet_ota_ops_t *ops)
{
    clear_checkpoint(ops);
    reset_transfer(ota, ISLET_OTA_FAILED);
}

static islet_ota_header_t parse_header(const uint8_t *data)
{
    islet_ota_header_t header;
    memset(&header, 0, sizeof(header));
    header.schema = data[0];
    header.reserved = data[1];
    header.version_code = read_le32(data + 2);
    header.package_size = read_le32(data + 6);
    memcpy(header.board_model, data + 10, ISLET_OTA_BOARD_BYTES);
    memcpy(header.layout, data + 26, ISLET_OTA_LAYOUT_BYTES);
    memcpy(header.version, data + 42, ISLET_OTA_VERSION_BYTES);
    memcpy(header.package_digest, data + 74, sizeof(header.package_digest));
    return header;
}

void islet_ota_init(islet_ota_t *ota, const islet_ota_ops_t *ops)
{
    if (!ota) return;
    memset(ota, 0, sizeof(*ota));
    ota->state = ISLET_OTA_IDLE;
    ota->ops = ops ? ops : &DEFAULT_OPS;
}

size_t islet_ota_receive(islet_ota_t *ota, uint8_t type, const uint8_t *data,
                         size_t size, uint8_t *reply, size_t capacity)
{
    if (!ota || !reply || capacity < 2u) return 0u;
    if (!data && size > 0u) return reply_error(reply, capacity, (uint8_t)OTA_UNKNOWN, 0u);

    const uint8_t request = (type == OTA_START || size == 0u) ? 0u : data[0];
    const islet_ota_ops_t *ops = ota_ops(ota);

    switch (type) {
    case ISLET_OTA_QUERY:
        if (size != 1u) return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        return reply_state(reply, capacity, (uint8_t)OTA_OK, request, ota->state, ota->confirmed);

    case OTA_START: {
        if (size != ISLET_OTA_HEADER_BYTES)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, 0u);
        if (capacity < 7u) return 0u;
        if (ota->state == ISLET_OTA_RECEIVING || ota->state == ISLET_OTA_READY ||
            ota->state == ISLET_OTA_ACTIVATING || ota->state == ISLET_OTA_DONE) {
            return reply_error(reply, capacity, (uint8_t)OTA_BUSY, 0u);
        }
        const islet_ota_header_t header = parse_header(data);
        const bool accepted = header.schema == 1u && header.reserved == 0u &&
                              header.version_code > 0u && header.package_size > 0u &&
                              header.package_size <= OTA_MAX_PACKAGE_BYTES &&
                              ops->accept_header && ops->accept_header(ops->ctx, &header);
        if (ota->state == ISLET_OTA_PAUSED) {
            uint8_t checkpoint_digest[32] = {0};
            uint32_t checkpoint_confirmed = 0u;
            const bool loaded = ops->load_checkpoint &&
                                ops->load_checkpoint(ops->ctx, checkpoint_digest, &checkpoint_confirmed);
            const bool valid = accepted && loaded &&
                               memcmp(checkpoint_digest, header.package_digest, sizeof(checkpoint_digest)) == 0 &&
                               checkpoint_confirmed == ota->confirmed &&
                               checkpoint_confirmed <= header.package_size &&
                               (checkpoint_confirmed % ISLET_OTA_CHECKPOINT_BYTES == 0u ||
                                checkpoint_confirmed == header.package_size) &&
                               header.version_code == ota->header.version_code &&
                               header.package_size == ota->header.package_size &&
                               memcmp(header.board_model, ota->header.board_model, sizeof(header.board_model)) == 0 &&
                               memcmp(header.layout, ota->header.layout, sizeof(header.layout)) == 0 &&
                               memcmp(header.version, ota->header.version, sizeof(header.version)) == 0 &&
                               ops->verify_prefix &&
                               ops->verify_prefix(ops->ctx, checkpoint_confirmed);
            if (!valid) {
                clear_checkpoint(ops);
                reset_transfer(ota, ISLET_OTA_IDLE);
                return reply_error(reply, capacity, (uint8_t)OTA_INVALID, 0u);
            }
            ota->header = header;
            ota->has_header = true;
            ota->state = ISLET_OTA_RECEIVING;
            ota->confirmed = checkpoint_confirmed;
            const uint32_t next = checkpoint_confirmed / ISLET_OTA_BLOCK_SIZE;
            ota->next_block = (uint16_t)(next > 65535u ? 65535u : next);
            ota->since_checkpoint = 0u;
            return reply_state(reply, capacity, (uint8_t)OTA_OK, 0u, ota->state, ota->confirmed);
        }
        if (ota->state == ISLET_OTA_IDLE || ota->state == ISLET_OTA_FAILED ||
            ota->state == ISLET_OTA_CANCELLED) {
            if (!accepted) {
                reset_transfer(ota, ISLET_OTA_FAILED);
                return reply_error(reply, capacity, (uint8_t)OTA_INVALID, 0u);
            }
            if (!ops->clear_checkpoint || !ops->clear_checkpoint(ops->ctx)) {
                reset_transfer(ota, ISLET_OTA_FAILED);
                return reply_error(reply, capacity, (uint8_t)OTA_FAILED, 0u);
            }
            ota->header = header;
            ota->has_header = true;
            ota->state = ISLET_OTA_RECEIVING;
            ota->confirmed = 0u;
            ota->next_block = 0u;
            ota->since_checkpoint = 0u;
            return reply_state(reply, capacity, (uint8_t)OTA_OK, 0u, ota->state, 0u);
        }
        return reply_error(reply, capacity, (uint8_t)OTA_INVALID, 0u);
    }

    case OTA_BLOCK: {
        if (size < OTA_BLOCK_MIN_BYTES || size > OTA_BLOCK_MAX_BYTES)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        if (ota->state != ISLET_OTA_RECEIVING || !ota->has_header)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        const uint16_t block_index = read_le16(data + 1);
        const uint8_t *block_digest = data + 3;
        const uint8_t *payload = data + OTA_BLOCK_HEADER_BYTES;
        const size_t payload_len = size - OTA_BLOCK_HEADER_BYTES;
        if (block_index != ota->next_block)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        if (ota->confirmed >= ota->header.package_size)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        const uint32_t remaining = ota->header.package_size - ota->confirmed;
        if (payload_len != (remaining < ISLET_OTA_BLOCK_SIZE ? remaining : ISLET_OTA_BLOCK_SIZE))
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        if (capacity < 6u) return 0u;
        uint8_t actual[32] = {0};
        if (!ops->sha256 || !ops->sha256(ops->ctx, payload, payload_len, actual)) {
            fail_transfer(ota, ops);
            return reply_error(reply, capacity, (uint8_t)OTA_FAILED, request);
        }
        if (memcmp(actual, block_digest, sizeof(actual)) != 0)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        if (!ops->write_block || !ops->write_block(ops->ctx, block_index, payload, payload_len)) {
            fail_transfer(ota, ops);
            return reply_error(reply, capacity, (uint8_t)OTA_FAILED, request);
        }
        ota->confirmed += (uint32_t)payload_len;
        ota->since_checkpoint += (uint32_t)payload_len;
        if (ota->confirmed < ota->header.package_size)
            ota->next_block = (uint16_t)(ota->next_block + 1u);
        if (ota->since_checkpoint >= ISLET_OTA_CHECKPOINT_BYTES ||
            ota->confirmed == ota->header.package_size) {
            if (!ops->save_checkpoint ||
                !ops->save_checkpoint(ops->ctx, ota->header.package_digest, ota->confirmed)) {
                fail_transfer(ota, ops);
                return reply_error(reply, capacity, (uint8_t)OTA_FAILED, request);
            }
            ota->since_checkpoint = 0u;
        }
        return reply_confirmed(reply, capacity, (uint8_t)OTA_OK, request, ota->confirmed);
    }

    case OTA_CONFIRM: {
        if (size != 5u) return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        if (ota->state != ISLET_OTA_RECEIVING || !ota->has_header)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        const uint32_t expected = read_le32(data + 1);
        if (expected > ota->header.package_size || expected > ota->confirmed ||
            !(expected % ISLET_OTA_BLOCK_SIZE == 0u || expected == ota->header.package_size))
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        return reply_confirmed(reply, capacity, (uint8_t)OTA_OK, request, ota->confirmed);
    }

    case OTA_COMPLETE: {
        if (size != 33u) return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        if (ota->state != ISLET_OTA_RECEIVING || !ota->has_header)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        const uint8_t *digest = data + 1;
        if (ota->confirmed != ota->header.package_size)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        if (memcmp(digest, ota->header.package_digest, sizeof(ota->header.package_digest)) != 0)
            return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        if (capacity < 3u) return 0u;
        if (!ops->verify_prefix || !ops->verify_prefix(ops->ctx, ota->header.package_size) ||
            !ops->verify_package || !ops->verify_package(ops->ctx, ota->header.package_size, digest)) {
            fail_transfer(ota, ops);
            return reply_error(reply, capacity, (uint8_t)OTA_FAILED, request);
        }
        ota->state = ISLET_OTA_READY;
        reply[0] = (uint8_t)OTA_OK;
        reply[1] = request;
        reply[2] = (uint8_t)ota->state;
        return 3u;
    }

    case OTA_CANCEL:
        if (size != 1u) return reply_error(reply, capacity, (uint8_t)OTA_INVALID, request);
        if (ota->state == ISLET_OTA_ACTIVATING || ota->state == ISLET_OTA_DONE)
            return reply_error(reply, capacity, (uint8_t)OTA_BUSY, request);
        if (!ops->clear_checkpoint || !ops->clear_checkpoint(ops->ctx)) {
            reset_transfer(ota, ISLET_OTA_FAILED);
            return reply_error(reply, capacity, (uint8_t)OTA_FAILED, request);
        }
        reset_transfer(ota, ISLET_OTA_CANCELLED);
        reply[0] = (uint8_t)OTA_OK;
        reply[1] = request;
        return 2u;

    default:
        return reply_error(reply, capacity, (uint8_t)OTA_UNKNOWN, request);
    }
}

void islet_ota_disconnect(islet_ota_t *ota)
{
    if (!ota) return;
    if (ota->state != ISLET_OTA_RECEIVING && ota->state != ISLET_OTA_READY) return;
    ota->confirmed -= ota->since_checkpoint;
    ota->since_checkpoint = 0u;
    if (ota->confirmed == 0u) {
        reset_transfer(ota, ISLET_OTA_IDLE);
        return;
    }
    ota->state = ISLET_OTA_PAUSED;
}

islet_ota_poll_result_t islet_ota_poll(islet_ota_t *ota, uint32_t *blockers)
{
    islet_ota_poll_result_t result = {0u, 0u, (uint8_t)ISLET_OTA_IDLE};
    if (blockers) *blockers = 0u;
    if (!ota) {
        result.result = (uint8_t)OTA_UNKNOWN;
        return result;
    }
    const islet_ota_ops_t *ops = ota_ops(ota);
    if (ota->state == ISLET_OTA_ACTIVATING) {
        result.result = (uint8_t)OTA_BUSY;
        result.confirmed = ota->confirmed;
        result.state = (uint8_t)ISLET_OTA_ACTIVATING;
        return result;
    }
    if (ota->state != ISLET_OTA_READY) {
        result.confirmed = ota->confirmed;
        result.state = (uint8_t)ota->state;
        return result;
    }
    if (!ota->has_header) {
        result.result = (uint8_t)OTA_INVALID;
        result.confirmed = ota->confirmed;
        result.state = (uint8_t)ISLET_OTA_READY;
        return result;
    }
    const uint32_t pending = ops->activation_blockers ? ops->activation_blockers(ops->ctx) : 0u;
    if (blockers) *blockers = pending;
    if (pending != 0u) {
        result.confirmed = ota->confirmed;
        result.state = (uint8_t)ISLET_OTA_READY;
        return result;
    }
    ota->state = ISLET_OTA_ACTIVATING;
    if (ops->activate && ops->activate(ops->ctx)) {
        clear_checkpoint(ops);
        ota->state = ISLET_OTA_DONE;
        result.result = (uint8_t)OTA_OK;
        result.confirmed = ota->confirmed;
        result.state = (uint8_t)ISLET_OTA_DONE;
        return result;
    }
    clear_checkpoint(ops);
    ota->state = ISLET_OTA_FAILED;
    result.result = (uint8_t)OTA_FAILED;
    result.confirmed = ota->confirmed;
    result.state = (uint8_t)ISLET_OTA_FAILED;
    return result;
}
