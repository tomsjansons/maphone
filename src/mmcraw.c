/*
 * Send one raw command to an eMMC, to test what the kernel lets through.
 *
 *   mmcraw DEVICE OPCODE ARGUMENT [r|w BLOCKS [SBC]]
 *   mmcraw DEVICE about            what the chip says about itself (CMD8). Only reads
 *
 * SBC is the argument of a CMD23 before it. What is written is all 0x5a.
 * A kernel with "mediatek,write-userdata" at "on" takes none of it; all others judge each
 * command with the guard. DANGEROUS on a phone if the guard has a fault: aim only where
 * nothing is lost. Never send "0 0" there: it resets the chip behind the kernel's back.
 */
#include <errno.h>
#include <fcntl.h>
#include <linux/mmc/ioctl.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>

enum { R1 = 0x15, R1B = 0x1d, WITH_DATA = 0x20 };

/* The bytes of CMD8's answer that matter for writing. None of them identifies the phone. */
static void about(const unsigned char *d)
{
	static const struct { short at, size; const char *name; } fields[] = {
		{15, 1, "CMDQ_MODE_EN"}, {33, 1, "CACHE_CTRL, 1 is on"},
		{155, 1, "PARTITION_SETTING_COMPLETED"}, {156, 1, "PARTITIONS_ATTRIBUTE"},
		{162, 1, "RST_N_FUNCTION"}, {166, 1, "WR_REL_PARAM, bit 2: reliable write"},
		{167, 1, "WR_REL_SET, bit 0: main area safe in a power cut"},
		{171, 1, "USER_WP"}, {173, 1, "BOOT_WP"}, {174, 1, "BOOT_WP_STATUS"},
		{175, 1, "ERASE_GROUP_DEF"}, {179, 1, "PARTITION_CONFIG, bits 2-0: selected area"},
		{192, 1, "EXT_CSD_REV, 7 is eMMC 5.0"}, {212, 4, "SEC_COUNT"},
		{221, 1, "HC_WP_GRP_SIZE"}, {222, 1, "REL_WR_SEC_C"}, {224, 1, "HC_ERASE_GRP_SIZE"},
		{231, 1, "SEC_FEATURE_SUPPORT"}, {246, 1, "BKOPS_STATUS"}, {249, 4, "CACHE_SIZE, kilobits"},
		{267, 1, "PRE_EOL_INFO, 1 is normal"},
		{268, 1, "LIFE_TIME_EST_A, in tenths, 0: not said"}, {269, 1, "LIFE_TIME_EST_B, the same"},
	};

	for (unsigned i = 0; i < sizeof(fields) / sizeof(*fields); i++) {
		unsigned value = 0;

		for (int n = fields[i].size; n--;)
			value = value << 8 | d[fields[i].at + n];
		printf("[%d] 0x%x (%u) %s\n", fields[i].at, value, value, fields[i].name);
	}
	for (int i = 0; i < 512; i++)
		printf("%s%02x%s", i % 32 ? "" : "  ", d[i], i % 32 == 31 ? "\n" : "");
}

int main(int argc, char **argv)
{
	struct mmc_ioc_multi_cmd *all = calloc(1, sizeof(*all) + 2 * sizeof(struct mmc_ioc_cmd));
	struct mmc_ioc_cmd cmd = { .flags = R1B };
	char *data = NULL;
	char *ask[] = {argv[0], argv[1], "8", "0", "r", "1", NULL};
	int fd, result;
	bool tell = argc == 3 && !strcmp(argv[2], "about");

	if (tell) {
		argc = 6;
		argv = ask;
	}
	if (argc != 4 && argc != 6 && argc != 7) {
		fprintf(stderr, "usage: mmcraw DEVICE OPCODE ARGUMENT [r|w BLOCKS [SBC]] | about\n");
		return 2;
	}
	cmd.opcode = strtoul(argv[2], NULL, 0);
	cmd.arg = strtoul(argv[3], NULL, 0);
	if (argc > 4) {
		unsigned blocks = strtoul(argv[5], NULL, 0);

		data = malloc(blocks * 512 + 1);
		if (!data)
			return 2;
		memset(data, 0x5a, blocks * 512);
		cmd.write_flag = argv[4][0] == 'w';
		cmd.flags = R1 | WITH_DATA;
		cmd.blksz = 512;
		cmd.blocks = blocks;
		mmc_ioc_cmd_set_data(cmd, data);
	}
	fd = open(argv[1], O_RDWR);
	if (fd < 0)
		fd = open(argv[1], O_RDONLY);
	if (fd < 0) {
		perror(argv[1]);
		return 2;
	}
	if (argc == 7 && all) {
		all->num_of_cmds = 2;
		all->cmds[0] = (struct mmc_ioc_cmd){ .opcode = 23, .flags = R1, .arg = strtoul(argv[6], NULL, 0) };
		all->cmds[1] = cmd;
		result = ioctl(fd, MMC_IOC_MULTI_CMD, all);
		cmd = all->cmds[1];
	} else {
		result = ioctl(fd, MMC_IOC_CMD, &cmd);
	}
	if (result) {
		printf("CMD%u 0x%x: %s\n", cmd.opcode, cmd.arg, strerror(errno));
		return 1;
	}
	if (tell)
		about((unsigned char *)data);
	printf("CMD%u 0x%x: done, answer 0x%08x\n", cmd.opcode, cmd.arg, cmd.response[0]);
	return 0;
}
