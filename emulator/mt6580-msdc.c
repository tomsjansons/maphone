/*
 * The MT6580's first storage controller for QEMU, as far as Linux's mtk-sd.c uses it,
 * with an eMMC on it. Only for testing our kernel: scripts/test_storage_emulator.py.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 *
 * It writes down every command the card gets, but for questions about its
 * state, in the file MSDC_TRACE. That doesn't depend on anything the kernel says.
 * MSDC_FAULTS=N breaks about one of N commands in a random way, after the first 100.
 */
#include "qemu/osdep.h"
#include "qemu/bswap.h"
#include "hw/irq.h"
#include "hw/sd/sd.h"
#include "hw/sysbus.h"
#include "system/dma.h"
#include "exec/address-spaces.h"

#define TYPE_MT6580_MSDC "mt6580-msdc"
OBJECT_DECLARE_SIMPLE_TYPE(MsdcState, MT6580_MSDC)

enum {
    CFG = 0x00, PS = 0x08, INT = 0x0c, INTEN = 0x10, FIFOCS = 0x14, CMD = 0x34,
    ARG = 0x38, STS = 0x3c, RESP0 = 0x40, BLK_NUM = 0x50, ACMD_RESP = 0x80,
    DMA_SA = 0x90, DMA_CTRL = 0x98, DMA_CFG = 0x9c,
};
enum {
    ACMDRDY = 1 << 3, ACMDTMO = 1 << 4, ACMDCRCERR = 1 << 5, CMDRDY = 1 << 8, CMDTMO = 1 << 9,
    RSPCRCERR = 1 << 10, XFER_COMPL = 1 << 12, DATTMO = 1 << 14, DATCRCERR = 1 << 15,
};

struct MsdcState {
    SysBusDevice parent_obj;
    MemoryRegion iomem;
    SDBus bus;
    qemu_irq irq;
    uint32_t regs[0x300 / 4];
    FILE *trace;
    unsigned faults, commands;
    uint32_t seed;
};

static uint32_t msdc_random(MsdcState *s)
{
    s->seed = s->seed * 1664525 + 1013904223;
    return s->seed >> 8;
}

/* 0: no fault. Otherwise a number from 1 to 255 */
static unsigned msdc_fault(MsdcState *s)
{
    return s->faults && s->commands > 100 && msdc_random(s) % s->faults == 0 ? 1 + msdc_random(s) % 255 : 0;
}

static void msdc_update_irq(MsdcState *s)
{
    qemu_set_irq(s->irq, !!(s->regs[INT / 4] & s->regs[INTEN / 4]));
}

static void msdc_raise(MsdcState *s, uint32_t events)
{
    s->regs[INT / 4] |= events;
    msdc_update_irq(s);
}

static size_t msdc_send(MsdcState *s, uint8_t opcode, uint32_t arg, uint32_t raw, uint8_t *resp)
{
    SDRequest req = { .cmd = opcode, .arg = arg };
    unsigned type = (raw >> 11) & 3;

    if (s->trace && opcode != 13) {
        fprintf(s->trace, "%u 0x%08x %u %u\n", opcode, arg,
                type == 2 ? s->regs[BLK_NUM / 4] : type, (raw >> 16) & 0xfff);
        fflush(s->trace);
    }
    return sdbus_do_command(&s->bus, &req, resp);
}

static void msdc_command(MsdcState *s, uint32_t raw)
{
    uint8_t resp[16] = { 0 };
    uint32_t events = 0;
    unsigned fault = msdc_fault(s);
    size_t len;

    s->commands++;
    if (fault && fault < 64) {              /* lost on the way: the card never saw it */
        if (s->trace) {
            fprintf(s->trace, "# lost %u\n", raw & 0x3f);
        }
        msdc_raise(s, CMDTMO);
        return;
    }
    if (raw & (1u << 29)) {                 /* automatic CMD23 */
        len = msdc_send(s, 23, s->regs[BLK_NUM / 4], 0, resp);
        s->regs[ACMD_RESP / 4] = ldl_be_p(resp);
        if (!len || (fault >= 64 && fault < 96)) {
            msdc_raise(s, len ? ACMDCRCERR : ACMDTMO);
            return;
        }
        events |= ACMDRDY;
    }
    len = msdc_send(s, raw & 0x3f, s->regs[ARG / 4], raw, resp);
    if (len == 16) {
        for (int i = 0; i < 4; i++) {
            s->regs[RESP0 / 4 + i] = ldl_be_p(resp + 12 - 4 * i);
        }
    } else {
        s->regs[RESP0 / 4] = ldl_be_p(resp);
    }
    if (!len && ((raw >> 7) & 7)) {
        events |= CMDTMO;
    } else if (fault >= 96 && fault < 128) { /* the card obeyed, the answer got damaged */
        events |= RSPCRCERR;
    } else {
        events |= CMDRDY;
    }
    msdc_raise(s, events);
}

static void msdc_transfer(MsdcState *s)
{
    uint32_t raw = s->regs[CMD / 4], gpd[4], bd[4];
    bool write = raw & (1 << 13);
    uint32_t left = ((raw >> 11) & 3) == 2 ? s->regs[BLK_NUM / 4] : 1;
    unsigned fault = msdc_fault(s);
    hwaddr at;

    left *= (raw >> 16) & 0xfff;
    if (((raw >> 16) & 0xfff) == 0) {
        left = 0;
    }
    if (fault && fault < 128) {             /* stop somewhere in between */
        left = msdc_random(s) % (left / 512 + 1) * 512;
    }
    dma_memory_read(&address_space_memory, s->regs[DMA_SA / 4], gpd, 16, MEMTXATTRS_UNSPECIFIED);
    at = le32_to_cpu(gpd[2]);
    while (left) {
        g_autofree uint8_t *buf = NULL;
        uint32_t len;

        dma_memory_read(&address_space_memory, at, bd, 16, MEMTXATTRS_UNSPECIFIED);
        len = MIN(le32_to_cpu(bd[3]) & 0xffff, left);
        buf = g_malloc(len + 1);
        if (write) {
            dma_memory_read(&address_space_memory, le32_to_cpu(bd[2]), buf, len, MEMTXATTRS_UNSPECIFIED);
            sdbus_write_data(&s->bus, buf, len);
        } else {
            sdbus_read_data(&s->bus, buf, len);
            dma_memory_write(&address_space_memory, le32_to_cpu(bd[2]), buf, len, MEMTXATTRS_UNSPECIFIED);
        }
        left -= len;
        if (le32_to_cpu(bd[0]) & 1) {
            break;
        }
        at = le32_to_cpu(bd[1]);
    }
    if (left) {
        fprintf(stderr, "msdc: the descriptors end %u bytes early\n", left);
    }
    msdc_raise(s, !fault ? XFER_COMPL : fault & 1 ? DATTMO : DATCRCERR);
}

static uint64_t msdc_read(void *opaque, hwaddr addr, unsigned size)
{
    MsdcState *s = opaque;

    switch (addr) {
    case CFG:
        return s->regs[CFG / 4] | 1 << 7;   /* clock is stable */
    case PS:
        return s->regs[PS / 4] | 0x01ff0000; /* nobody pulls a line low */
    case FIFOCS: case STS: case DMA_CFG:
        return addr == DMA_CFG ? s->regs[addr / 4] & ~1 : 0;
    }
    return s->regs[addr / 4];
}

static void msdc_write(void *opaque, hwaddr addr, uint64_t value, unsigned size)
{
    MsdcState *s = opaque;

    switch (addr) {
    case INT:
        s->regs[INT / 4] &= ~value;
        msdc_update_irq(s);
        return;
    case CFG:
        value &= ~(1 << 2);                 /* reset is done at once */
        break;
    case CMD:
        s->regs[CMD / 4] = value;
        msdc_command(s, value);
        return;
    case DMA_CTRL:
        s->regs[DMA_CTRL / 4] = value & ~7;
        if (value & 1) {
            msdc_transfer(s);
        }
        return;
    }
    s->regs[addr / 4] = value;
    if (addr == INTEN) {
        msdc_update_irq(s);
    }
}

static const MemoryRegionOps msdc_ops = {
    .read = msdc_read,
    .write = msdc_write,
    .endianness = DEVICE_LITTLE_ENDIAN,
    .impl = { .min_access_size = 4, .max_access_size = 4 },
    .valid = { .min_access_size = 1, .max_access_size = 4 },
};

static void msdc_reset(DeviceState *dev)
{
    MsdcState *s = MT6580_MSDC(dev);

    memset(s->regs, 0, sizeof(s->regs));
    if (s->trace) {
        fprintf(s->trace, "# reset\n");
    }
}

static void msdc_init(Object *obj)
{
    MsdcState *s = MT6580_MSDC(obj);
    const char *trace = getenv("MSDC_TRACE"), *faults = getenv("MSDC_FAULTS"), *seed = getenv("MSDC_SEED");

    memory_region_init_io(&s->iomem, obj, &msdc_ops, s, "msdc", sizeof(s->regs));
    sysbus_init_mmio(SYS_BUS_DEVICE(obj), &s->iomem);
    sysbus_init_irq(SYS_BUS_DEVICE(obj), &s->irq);
    qbus_init(&s->bus, sizeof(s->bus), TYPE_SD_BUS, DEVICE(obj), "sd-bus");
    s->trace = trace ? fopen(trace, "a") : NULL;
    s->faults = faults ? atoi(faults) : 0;
    s->seed = seed ? atoi(seed) : 1;
}

static void msdc_class_init(ObjectClass *klass, void *data)
{
    device_class_set_legacy_reset(DEVICE_CLASS(klass), msdc_reset);
}

static const TypeInfo msdc_info[] = {
    {
        .name = TYPE_MT6580_MSDC,
        .parent = TYPE_SYS_BUS_DEVICE,
        .instance_size = sizeof(MsdcState),
        .instance_init = msdc_init,
        .class_init = msdc_class_init,
    },
};
DEFINE_TYPES(msdc_info)
