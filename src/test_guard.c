/*
 * Tests drivers/mmc/host/mtk-sd-guard.h on the laptop. See scripts/test_guard.sh.
 *
 * 1. Every limit, one by one.
 * 2. Against a second set of rules, written in another way: 64-bit numbers and a table.
 * 3. Against a simulated card that obeys whatever gets through, with resets, other
 *    areas and lost answers in between. Nothing outside userdata may ever change.
 */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint8_t u8;
typedef uint32_t u32;
typedef uint64_t u64;
#include GUARD

static u64 seed = 88172645463325252ull;
static u32 rnd(void)
{
	seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
	return seed >> 16;
}
static u32 pick(const u32 *list, unsigned n) { return list[rnd() % n]; }
#define PICK(...) pick((const u32[]){__VA_ARGS__}, sizeof((u32[]){__VA_ARGS__}) / 4)

static unsigned long checks, failures;
static bool hasty;	/* stop at the first failure */
static void expect(bool got, bool want, const char *what, u32 a, u32 b)
{
	checks++;
	if (got != want && failures++ < 20)
		printf("FAIL %s (0x%x, 0x%x): %s\n", what, a, b, got ? "passed" : "refused");
	if (hasty && failures)
		exit(1);
}

/* ---- the second set of rules ---- */
static const u64 FIRST = 5718016ull, LAST = 30452735ull;	/* docs/device.md, inclusive */

/* kind: n no data, r reads, w writes. arg: what the argument must look like */
static const struct { char kind; bool one; char arg; } rules[64] = {
	[0] = {'n', 0, '0'}, [1] = {'n', 0, '*'}, [2] = {'n', 0, '*'}, [3] = {'n', 0, '*'},
	[5] = {'n', 0, '*'}, [6] = {'n', 0, 's'}, [7] = {'n', 0, '*'}, [8] = {'r', 1, '*'},
	[9] = {'n', 0, '*'}, [10] = {'n', 0, '*'}, [12] = {'n', 0, 'h'}, [13] = {'n', 0, 'h'},
	[17] = {'r', 1, '*'}, [18] = {'r', 0, '*'}, [23] = {'n', 0, 'c'},
	[24] = {'w', 1, 'u'}, [25] = {'w', 0, 'u'},
};

static bool model(const struct msdc_guard *g, const struct msdc_guard_cmd *c)
{
	bool armed = g->enabled && g->table_ok && g->sector_addresses && g->user_area;
	char kind = c->read ? (c->write ? '?' : 'r') : (c->write ? 'w' : 'n');
	u64 byte0 = (u64)c->arg * 512, byte1 = byte0 + (u64)c->blocks * 512;
	u32 index = c->arg / 65536 % 256, value = c->arg / 256 % 256;

	if (c->opcode > 63 || rules[c->opcode].kind != kind)
		return false;
	if (kind != 'n' && (c->blksz != 512 || c->blocks == 0))
		return false;
	if (rules[c->opcode].one && c->blocks != 1)
		return false;
	switch (rules[c->opcode].arg) {
	case '*': return true;
	case '0': return c->arg == 0;
	case 'h': return c->arg % 65536 == 0;
	case 'c': return c->arg % 65536 != 0 && (c->arg / 65536 == 0 || c->arg / 65536 == 0x8000 ||
			 c->arg / 65536 == 0x2000 || c->arg / 65536 == 0xa000);
	case 'u': return armed && byte0 >= FIRST * 512 && byte1 <= (LAST + 1) * 512 &&
			 c->blocks < 65536;
	case 's':
		if (c->arg / 16777216 != 3 || c->arg % 256 != 1)
			return false;
		return (index == 32 && value == 1 && armed) || (index == 33 && value < 2 && armed) ||
		       (index == 175 && value == 1) || (index == 183 && value < 3) ||
		       (index == 185 && value < 2) || index == 187;
	}
	return false;
}

static bool model_request(const struct msdc_guard *g, const struct msdc_guard_cmd *sbc,
			  const struct msdc_guard_cmd *cmd, const struct msdc_guard_cmd *stop)
{
	if (cmd->opcode == 23 || !model(g, cmd))
		return false;
	if (cmd->opcode != 18 && cmd->opcode != 25)
		return !sbc && !stop;
	return (sbc || stop) &&
	       (!sbc || (sbc->opcode == 23 && model(g, sbc) && sbc->arg % 65536 == cmd->blocks)) &&
	       (!stop || (stop->opcode == 12 && model(g, stop)));
}

/* ---- making commands ---- */
static u32 some_sector(void)
{
	static const u32 edges[] = {0, 1, 34, 1024, 7168, 58880, 5193728, 5718015, 5718016, 5718017,
		5718016 - 1024, 5718016 + 1024, 30452735, 30452736, 30452737, 30452736 - 1024,
		30501888, 30535679, 30535680, 0x7fffffff, 0x80000000, 0xffffffff, 0xffffffff - 1023,
		5718016u * 512u, 30452735u * 512u};
	u32 r = rnd();

	if (r % 4 == 0)
		return rnd();
	if (r % 4 == 1)
		return 5718016 + rnd() % 24734720;
	return pick(edges, sizeof(edges) / 4) + PICK(0, 0, 1, 2, 7, 8, -1, -2, -8, -65535);
}

static u32 some_blocks(void)
{
	return PICK(0, 1, 1, 2, 7, 8, 127, 1023, 1024, 65535, 65536, 24734720, 24734721,
		    0x7fffffff, 0x80000000, 0xffffffff, rnd() % 1025, rnd());
}

static struct msdc_guard_cmd some_command(void)
{
	struct msdc_guard_cmd c = { .opcode = rnd() % 3 ? PICK(6, 8, 12, 13, 17, 18, 23, 24, 25) : rnd() % 66 };
	u32 r = rnd();

	c.arg = some_sector();
	if (c.opcode == 6)
		c.arg = PICK(3, 3, 3, 3, 0, 1, 2, 7, 0x83) << 24 |
			PICK(32, 33, 34, 161, 162, 163, 171, 173, 175, 177, 179, 183, 185, 187, 192, rnd() % 256) << 16 |
			PICK(0, 1, 1, 2, 3, 5, 0x48, rnd() % 256) << 8 | PICK(1, 1, 1, 0, 2, 5, 0x81);
	if (c.opcode == 12 || c.opcode == 13)
		c.arg = PICK(0, 0x10000, 0x10001, 0x18000, 1, rnd());
	if (c.opcode == 23)
		c.arg = some_blocks() | PICK(0, 0, 0, 1u << 31, 1u << 30, 1u << 29, 1u << 24, 5u << 29, 1u << 25);
	if (c.opcode == 24 || c.opcode == 25 || c.opcode == 17 || c.opcode == 18 || c.opcode == 8 || r % 16 == 0) {
		c.write = c.opcode == 24 || c.opcode == 25;
		c.read = !c.write;
		c.blksz = 512;
		c.blocks = c.opcode == 25 || c.opcode == 18 ? some_blocks() : 1;
		if (r % 32 == 1) c.blksz = PICK(0, 1, 511, 513, 1024, 4096, 0x1200);
		if (r % 32 == 2) c.blocks = some_blocks();
		if (r % 32 == 3) c.write = !c.write;
		if (r % 32 == 4) c.read = !c.read;
	}
	return c;
}

/* The way the driver builds SDC_CMD, see msdc_cmd_prepare_raw_cmd(). */
static u32 raw(const struct msdc_guard_cmd *c, bool auto23)
{
	u32 r = (c->opcode & 0x3f) | 1 << 7;

	if (c->opcode == 12)
		r |= 1 << 14;
	if (c->read || c->write) {
		r |= (c->blksz & 0xfff) << 16 | (u32)auto23 << 29;
		r |= c->write ? 1 << 13 : 0;
		r |= c->blocks > 1 ? 1 << 12 : 1 << 11;
	}
	return r;
}

/* ---- 1. the limits ---- */
static void limits(void)
{
	const struct msdc_guard on = {1, 1, 1, 1};
	static const struct { u32 first, blocks; bool ok; } w[] = {
		{5718016, 1, 1}, {5718016, 1024, 1}, {5718015, 1, 0}, {5718015, 2, 0}, {5718014, 1, 0},
		{5718008, 8, 0}, {5718008, 16, 0}, {30452735, 1, 1}, {30452735, 2, 0}, {30452736, 1, 0},
		{30452728, 8, 1}, {30452728, 9, 0}, {30452729, 8, 0}, {30451712, 1024, 1}, {30451713, 1024, 0},
		{5718016, 0, 0}, {5718016, 65535, 1}, {5718016, 65536, 0}, {5718016, 24734720, 0},
		{30452735, 0xffffffff, 0}, {5718016, 0xffffffff, 0}, {0xffffffff, 1, 0}, {0xffffffff, 2, 0},
		{0, 1, 0}, {1, 1, 0}, {0, 65535, 0}, {7168, 8, 0}, {30501888, 1, 0}, {30535679, 1, 0},
		{5718016u * 512u, 1, 0}, {6000000, 8, 1},
	};

	for (unsigned i = 0; i < sizeof(w) / sizeof(*w); i++) {
		struct msdc_guard_cmd c = {25, w[i].first, 0, 1, 512, w[i].blocks};
		struct msdc_guard_cmd count = {23, w[i].blocks & 0xffff}, stop = {12};

		expect(msdc_guard_command_ok(&on, &c), w[i].ok, "CMD25", w[i].first, w[i].blocks);
		expect(msdc_guard_request_ok(&on, NULL, &c, &stop), w[i].ok, "CMD25+12", w[i].first, w[i].blocks);
		expect(msdc_guard_request_ok(&on, &count, &c, NULL), w[i].ok, "CMD23+25", w[i].first, w[i].blocks);
		expect(msdc_guard_request_ok(&on, NULL, &c, NULL), false, "open CMD25", w[i].first, w[i].blocks);
		count.arg++;
		expect(msdc_guard_request_ok(&on, &count, &c, &stop), false, "wrong count", w[i].first, w[i].blocks);
		c.opcode = 24;
		expect(msdc_guard_command_ok(&on, &c), w[i].ok && w[i].blocks == 1, "CMD24", w[i].first, w[i].blocks);
		/* Each of the four conditions alone must stop it. */
		for (int off = 0; off < 4; off++) {
			struct msdc_guard g = {off != 0, off != 1, off != 2, off != 3};

			expect(msdc_guard_command_ok(&g, &c), false, "CMD24 not armed", off, w[i].first);
			c.opcode = 25;
			expect(msdc_guard_command_ok(&g, &c), false, "CMD25 not armed", off, w[i].first);
			c.opcode = 24;
		}
	}
	/* The range by itself, also where 32 bits overflow */
	for (int i = 0; i < 1000000; i++) {
		u32 first = some_sector(), blocks = i % 2 ? some_blocks() : (u32)PICK(0, 1, 100, 5718016) - first;
		u64 end = (u64)first + blocks;

		expect(msdc_guard_in_userdata(first, blocks), blocks && first >= FIRST && end <= LAST + 1,
		       "range", first, blocks);
	}
	/* These may reset the card or let it sleep */
	for (u32 op = 0; op < 64; op++) {
		struct msdc_guard g = on;

		msdc_guard_sending(&g, op);
		expect(msdc_guard_may_write(&g), op != 0 && op != 1 && op != 5, "forgets", op, 0);
		expect(g.user_area == g.sector_addresses && g.enabled && g.table_ok, true, "forgets both", op, 0);
	}
	/* Register bits that have no place here, added to a good write and a good read */
	for (int i = 0; i < 2; i++) {
		struct msdc_guard_cmd good = {i ? 25 : 18, 6000000, !i, i, 512, 8};

		expect(msdc_guard_registers_ok(&on, raw(&good, 0), good.arg, 8), true, "good registers", i, 0);
		expect(msdc_guard_registers_ok(&on, raw(&good, 1), good.arg, 8), true, "good registers", i, 1);
		good.blocks = 1;	/* "one block", but another number in SDC_BLK_NUM */
		expect(msdc_guard_registers_ok(&on, raw(&good, 0), good.arg, 1), true, "one block", i, 1);
		expect(msdc_guard_registers_ok(&on, raw(&good, 0), good.arg, 8), false, "one block", i, 8);
		good.blocks = 8;
		for (int bit = 0; bit < 32; bit++)
			if (bit == 6 || bit == 10 || bit == 11 || bit == 12 || (bit >= 14 && bit != 29))
				expect(msdc_guard_registers_ok(&on, raw(&good, 0) ^ 1u << bit, good.arg, 8), false,
				       "odd register bit", i, bit);
	}
	/* Never, whatever they carry: erase, protect, lock, program, queue, vendor commands. */
	for (u32 op = 0; op < 64; op++) {
		static const u8 never[] = {4, 11, 14, 15, 16, 19, 20, 21, 22, 26, 27, 28, 29, 30, 31, 35, 36, 38,
			39, 40, 42, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 60, 61, 62, 63};
		for (unsigned i = 0; i < sizeof(never); i++)
			for (int d = 0; never[i] == op && d < 3; d++) {
				struct msdc_guard_cmd c = {op, 6000000, d == 1, d == 2, d ? 512 : 0, !!d};

				expect(msdc_guard_command_ok(&on, &c), false, "forbidden", op, d);
			}
	}
	/* SWITCH: all 2^26 arguments with the lower 26 bits, armed and not */
	unsigned passed = 0, passed_ro = 0;
	for (u32 arg = 0; arg < 1u << 26; arg++) {
		const struct msdc_guard off = {0, 1, 1, 1};

		passed += msdc_guard_switch_ok(&on, arg);
		passed_ro += msdc_guard_switch_ok(&off, arg);
	}
	expect(passed == 1 + 2 + 1 + 3 + 2 + 256, true, "number of SWITCHes", passed, 0);
	expect(passed_ro == 1 + 3 + 2 + 256, true, "number of SWITCHes, read only", passed_ro, 0);
}

/* ---- 2. against the second set ---- */
static void compare(unsigned long rounds)
{
	unsigned long ok = 0, writes = 0;

	while (rounds--) {
		struct msdc_guard g = {1, 1, 1, 1};
		struct msdc_guard_cmd cmd = some_command(), sbc = some_command(), stop = some_command();
		struct msdc_guard_cmd *s = NULL, *t = NULL;
		bool got, want;

		if (rnd() % 4 == 0) {
			u32 r = rnd();
			g = (struct msdc_guard){r & 1, r >> 1 & 1, r >> 2 & 1, r >> 3 & 1};
		}
		if (rnd() % 2) {
			s = &sbc;
			if (rnd() % 8)
				sbc = (struct msdc_guard_cmd){23, cmd.blocks | PICK(0, 0, 1u << 31, 1u << 29, 1u << 30)};
		}
		if (rnd() % 2) {
			t = &stop;
			if (rnd() % 8)
				stop = (struct msdc_guard_cmd){12, PICK(0, 0x10000, 1)};
		}
		got = msdc_guard_command_ok(&g, &cmd);
		want = model(&g, &cmd);
		expect(got, want, "command", cmd.opcode, cmd.arg);
		got = msdc_guard_request_ok(&g, s, &cmd, t);
		want = model_request(&g, s, &cmd, t);
		expect(got, want, "request", cmd.opcode, cmd.arg);
		ok += got;
		writes += got && cmd.write;
		/* What passes must still pass in the registers, and what is refused must not,
		 * unless the registers can't show the difference: 12 bits of block size. */
		if (cmd.blksz < 4096 && cmd.opcode < 64 && !(cmd.read && cmd.write)) {
			bool a = (cmd.opcode == 18 || cmd.opcode == 25) && cmd.blocks > 1 && rnd() % 2;
			bool r = msdc_guard_registers_ok(&g, raw(&cmd, a), cmd.arg, cmd.blocks);

			expect(r, model(&g, &cmd) && !(a && cmd.blocks > 65535), "registers", cmd.opcode, cmd.arg);
		}
		/* Any register contents: no write may pass that the rules don't allow. */
		u32 junk = rnd() ^ (rnd() << 16), blocks = some_blocks();
		if (rnd() % 2)
			junk = raw(&cmd, 0) ^ 1u << rnd() % 32;
		struct msdc_guard_cmd j = {junk & 0x3f, cmd.arg, 0, 1, 512, blocks};
		if (msdc_guard_registers_ok(&g, junk, cmd.arg, blocks) &&
		    (junk & 1 << 13 || j.opcode == 24 || j.opcode == 25))
			expect(model(&g, &j), true, "junk write", junk, cmd.arg);
	}
	printf("compared: %lu requests passed, %lu of them writes\n", ok, writes);
	expect(writes > 1000 && ok > writes, true, "enough passed", ok, writes);
}

/* ---- 3. the card ---- */
struct card {
	u8 area, cache;			/* area: 0 is the main one */
	bool sectors, damaged;
	u32 erase_first, erase_last, count;
};

static void touch(struct card *k, u64 first_byte, u64 bytes)
{
	if (k->area || first_byte < FIRST * 512 || first_byte + bytes > (LAST + 1) * 512)
		k->damaged = true;
}

static void obey(struct card *k, const struct msdc_guard_cmd *c, bool real_sectors)
{
	u32 unit = k->sectors ? 512 : 1, n = k->count;

	k->count = 0;
	switch (c->opcode) {
	case 0: k->area = 0; k->cache = 0; if (c->arg) k->damaged = true; break;
	case 1: k->sectors = real_sectors; break;
	case 6: {
		u8 index = c->arg >> 16, value = c->arg >> 8, mode = c->arg >> 24 & 3;

		if (!mode) break;
		if (index == 179) k->area = value & 7;
		else if (index == 33) k->cache = value;
		else if (index != 32 && index != 175 && index != 183 && index != 185 && index != 187)
			k->damaged = true;
		break;
	}
	case 23: k->count = c->arg & 0xffff; if (c->arg & 1u << 30) k->damaged = true; break;
	case 24: touch(k, (u64)c->arg * unit, 512); break;
	case 25:
		if (n && n != c->blocks) k->damaged = true;
		touch(k, (u64)c->arg * unit, (u64)c->blocks * c->blksz);
		break;
	case 35: k->erase_first = c->arg; break;
	case 36: k->erase_last = c->arg; break;
	case 38: touch(k, (u64)(k->erase_first & ~8191u) * unit, 1); touch(k, (u64)(k->erase_last | 8191) * unit, 1); break;
	case 26: case 27: case 28: case 29: case 42: case 46: case 47: case 54: case 56: case 60: case 61: case 62: case 63:
		k->damaged = true;
	}
}

static void live(unsigned long rounds)
{
	struct msdc_guard g = {1, 1, 0, 0};
	struct card k = {0};
	bool real_sectors = true, real_size = true;
	unsigned long writes = 0, resets = 0;

	while (rounds--) {
		u32 r = rnd() % 64;

		if (r == 0) {			/* the card loses power or is replaced, we notice */
			k = (struct card){.area = rnd() % 8 ? 0 : rnd() % 8};
			real_sectors = rnd() % 4;
			real_size = rnd() % 4;
			msdc_guard_forget(&g);
			resets++;
		} else if (r == 1) {		/* someone else selected another area before a CMD0 */
			k.area = rnd() % 8;
			msdc_guard_forget(&g);
		} else if (r < 8) {		/* the steps of a start, some with no answer */
			struct msdc_guard_cmd zero = {0}, one = {1, 1u << 30};
			u32 size = real_size ? 30535680 : PICK(0, 30535679, 30535681, 61071360);
			u8 count[4] = {size, size >> 8, size >> 16, size >> 24};

			if (rnd() % 8) { msdc_guard_sending(&g, 0); obey(&k, &zero, 0); }
			if (rnd() % 8) {
				msdc_guard_sending(&g, 1); obey(&k, &one, real_sectors);
				if (rnd() % 8)
					msdc_guard_saw_ocr(&g, rnd() % 8 ? 0x80ff8000 | real_sectors << 30 : 0x40ff8000);
			}
			if (rnd() % 8)
				msdc_guard_saw_ext_csd(&g, k.area | (rnd() & 0xf8), count);
		} else {
			struct msdc_guard_cmd cmd = some_command(), sbc = {23, cmd.blocks | (rnd() % 4 ? 0 : 1u << 31)}, stop = {12};
			bool multi = cmd.opcode == 25 || cmd.opcode == 18, counted = multi && rnd() % 2;

			if (!msdc_guard_request_ok(&g, counted ? &sbc : NULL, &cmd, multi ? &stop : NULL))
				continue;
			if (counted) obey(&k, &sbc, 0);
			msdc_guard_sending(&g, cmd.opcode);
			obey(&k, &cmd, real_sectors);
			writes += cmd.write;
			expect(!k.damaged && !(cmd.write && !real_size), true, "the card was changed outside userdata", cmd.opcode, cmd.arg);
			k.damaged = false;
		}
	}
	printf("simulated card: %lu writes, %lu resets\n", writes, resets);
	expect(writes > 1000, true, "enough writes", writes, 0);
}

int main(int argc, char **argv)
{
	unsigned long rounds = argc > 1 ? strtoul(argv[1], NULL, 0) : 20000000;

	hasty = argc > 3;
	if (argc > 2)
		seed = strtoull(argv[2], NULL, 0) | 1;
	limits();
	compare(rounds);
	live(rounds);
	printf("%lu checks, %lu failures\n", checks, failures);
	return failures != 0;
}
